//! Budgeted Greedy State Selection (Ф-I3, I3.3).
//!
//! Clean-room port of the `context-mode` resume-state renderer (ELv2) into the
//! compression layer. When history maintenance drops older turns, the agent
//! still needs the *facts* those turns carried — a pending request, an open
//! tool error, an edited file, an indexed source. This module:
//!
//! 1. collects those facts from the live history as [`StateCandidate`]s, one
//!    per section ([`StateSection`]);
//! 2. scores each by section weight and recency (an exponential decay with a
//!    [`DECAY_HALF_LIFE_TURNS`]-turn half-life);
//! 3. greedily packs the best value-per-byte subset into a fixed
//!    [`STATE_BUDGET_BYTES`] block;
//! 4. pointer-falls-back — **no LLM** — for any candidate too large to inline:
//!    the full text is offloaded to the CCR store and the line becomes a
//!    recoverable `ccr_retrieve("<hash>")` pointer.

use crate::ccr_store::{CcrStore, DEFAULT_LOG_CHUNK_SIZE, content_hash};
use omnesagent_api::model_provider::ChatMessage;

/// Total byte budget for the rendered resume-state block.
pub const STATE_BUDGET_BYTES: usize = 2048;
/// A candidate whose text exceeds this is replaced by a CCR pointer.
pub const POINTER_MIN_BYTES: usize = 640;
/// Recency decay half-life, in conversation turns.
pub const DECAY_HALF_LIFE_TURNS: u32 = 4;

/// Upper bound on the age used by the decay table (matches the reference's
/// 128-entry table).
const MAX_DECAY_AGE: u32 = 127;
/// Fixed-point scale for the decay factor and the score.
const DECAY_SCALE: u64 = 1000;
/// Worst-case room reserved for the trailing `more:` line.
const MORE_RESERVE: usize = 40;

const HEADER: &str = "[resume_state]";
const FOOTER: &str = "[/resume_state]";

/// The section a resume-state candidate belongs to. The weight is the base
/// priority before recency decay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateSection {
    /// Open tool error the model must not forget.
    ToolErr,
    /// The user's standing request / goal.
    Prompt,
    /// A file the agent edited.
    Edit,
    /// A source the agent indexed or searched.
    Index,
}

impl StateSection {
    /// Base weight, higher = kept more eagerly.
    #[must_use]
    pub fn weight(self) -> u64 {
        match self {
            Self::ToolErr => 900,
            Self::Prompt => 500,
            Self::Edit => 400,
            Self::Index => 200,
        }
    }

    /// Stable short tag used in the rendered line.
    #[must_use]
    fn tag(self) -> &'static str {
        match self {
            Self::ToolErr => "toolerr",
            Self::Prompt => "prompt",
            Self::Edit => "edit",
            Self::Index => "index",
        }
    }
}

/// One fact that competes for a slot in the resume-state block.
#[derive(Debug, Clone)]
pub struct StateCandidate {
    pub section: StateSection,
    /// Monotonic source order; also the tie-breaker (higher seq wins).
    pub seq: u64,
    /// Turns elapsed since the fact was produced (0 = newest turn).
    pub age_turns: u32,
    /// Full text; inlined when small, pointer-fallback'd to CCR when large.
    pub text: String,
}

/// Exponential recency decay in per-mille units: `1000 * 0.5^(age/half_life)`.
#[must_use]
fn decay_milli(age_turns: u32) -> u64 {
    let age = age_turns.min(MAX_DECAY_AGE);
    let factor = 0.5_f64.powf(f64::from(age) / f64::from(DECAY_HALF_LIFE_TURNS));
    (DECAY_SCALE as f64 * factor).round() as u64
}

/// Section weight decayed by recency.
#[must_use]
fn score(candidate: &StateCandidate) -> u64 {
    candidate.section.weight() * decay_milli(candidate.age_turns) / DECAY_SCALE
}

/// Value-per-byte ratio used by the greedy packer (fixed-point ×1000).
#[must_use]
fn ratio(candidate: &StateCandidate) -> u64 {
    let bytes = candidate.text.len().max(1) as u64;
    score(candidate) * DECAY_SCALE / bytes
}

/// Collapses a candidate's text to a single line for the inline form.
#[must_use]
fn single_line(text: &str) -> String {
    text.chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect()
}

/// A candidate prepared for rendering: its final line and the CCR payload it
/// would offload if (and only if) it is packed.
struct Prepared<'a> {
    candidate: &'a StateCandidate,
    line: String,
    /// `Some((hash, text))` for a pointer line that must be offloaded when
    /// chosen.
    offload: Option<(String, &'a str)>,
}

fn prepare(candidate: &StateCandidate) -> Prepared<'_> {
    let bytes = candidate.text.len();
    if bytes > POINTER_MIN_BYTES {
        let hash = content_hash(&candidate.text);
        Prepared {
            candidate,
            line: format!(
                "[{}] #{} ({} B) -> ccr_retrieve(\"{hash}\")",
                candidate.section.tag(),
                candidate.seq,
                bytes
            ),
            offload: Some((hash, &candidate.text)),
        }
    } else {
        Prepared {
            candidate,
            line: format!(
                "[{}] #{} ({} B) {}",
                candidate.section.tag(),
                candidate.seq,
                bytes,
                single_line(&candidate.text)
            ),
            offload: None,
        }
    }
}

/// Ranks `candidates`, greedily packs the best value-per-byte subset into
/// [`STATE_BUDGET_BYTES`], and renders the resume-state block. Oversized
/// survivors are offloaded to `ccr` and referenced by pointer.
///
/// Returns an empty string when nothing is worth keeping.
#[must_use]
pub fn render_resume_state(candidates: &[StateCandidate], ccr: &CcrStore) -> String {
    let mut prepared: Vec<Prepared<'_>> = candidates
        .iter()
        .filter(|candidate| !candidate.text.trim().is_empty())
        .map(prepare)
        .collect();

    // Greedy order: highest value-per-byte first; ties go to the newest seq.
    prepared.sort_by(|a, b| {
        ratio(b.candidate)
            .cmp(&ratio(a.candidate))
            .then_with(|| b.candidate.seq.cmp(&a.candidate.seq))
    });

    let reserve = HEADER.len() + FOOTER.len() + 2 + MORE_RESERVE;
    let budget = STATE_BUDGET_BYTES.saturating_sub(reserve);
    let mut used = 0usize;
    let mut chosen: Vec<&Prepared<'_>> = Vec::new();
    for entry in &prepared {
        let cost = entry.line.len() + 1; // + newline
        if used + cost > budget {
            continue;
        }
        used += cost;
        chosen.push(entry);
    }

    if chosen.is_empty() {
        return String::new();
    }

    let omitted = prepared.len() - chosen.len();
    let mut out = String::with_capacity(STATE_BUDGET_BYTES);
    out.push_str(HEADER);
    out.push('\n');
    for entry in &chosen {
        if let Some((hash, text)) = &entry.offload {
            let lines: Vec<String> = text.lines().map(str::to_string).collect();
            ccr.store_log(hash.clone(), lines, DEFAULT_LOG_CHUNK_SIZE);
        }
        out.push_str(&entry.line);
        out.push('\n');
    }
    if omitted > 0 {
        out.push_str(&format!("more: {omitted} item(s) omitted\n"));
    }
    out.push_str(FOOTER);
    out
}

/// True for a user message that is not a fresh request but a synthetic
/// tool-results or resume-state envelope.
#[must_use]
fn is_synthetic_user(content: &str) -> bool {
    content.starts_with("[Tool results]") || content.starts_with(HEADER)
}

/// True for a tool output that looks like a failure the model must remember.
#[must_use]
fn looks_like_tool_error(content: &str) -> bool {
    let lowered = content.to_ascii_lowercase();
    ["\"error\"", "error:", "failed", "panic", "exception", "traceback"]
        .iter()
        .any(|needle| lowered.contains(needle))
}

/// Tool names whose dispatch counts as a file edit for the `Edit` section.
#[must_use]
fn is_edit_tool(name: &str) -> bool {
    let lowered = name.to_ascii_lowercase();
    ["edit", "write", "patch", "apply"]
        .iter()
        .any(|needle| lowered.contains(needle))
}

/// Tool names whose dispatch counts as indexing/searching for the `Index`
/// section.
#[must_use]
fn is_index_tool(name: &str) -> bool {
    let lowered = name.to_ascii_lowercase();
    ["index", "search", "grep", "glob"]
        .iter()
        .any(|needle| lowered.contains(needle))
}

/// Extracts the `tool_calls` array from an assistant message's JSON content.
#[must_use]
fn assistant_tool_calls(content: &str) -> Vec<(String, String)> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(content) else {
        return Vec::new();
    };
    let Some(calls) = value.get("tool_calls").and_then(serde_json::Value::as_array) else {
        return Vec::new();
    };
    calls
        .iter()
        .filter_map(|call| {
            let name = call.get("name").and_then(serde_json::Value::as_str)?;
            let args = call
                .get("arguments")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            Some((name.to_string(), args.to_string()))
        })
        .collect()
}

/// Extracts the payload of a `role="tool"` message (the `content` field of its
/// JSON envelope, or the raw content when it is not JSON).
#[must_use]
fn tool_payload(content: &str) -> String {
    serde_json::from_str::<serde_json::Value>(content)
        .ok()
        .and_then(|value| {
            value
                .get("content")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_else(|| content.to_string())
}

/// Collects resume-state candidates from a live history. Recency is measured
/// in user-turn boundaries: a fact in the newest turn has `age_turns == 0`.
#[must_use]
pub fn collect_state_candidates(history: &[ChatMessage]) -> Vec<StateCandidate> {
    let boundaries: Vec<usize> = history
        .iter()
        .enumerate()
        .filter(|(_, m)| m.role == "user" && !m.content.starts_with("[Tool results]"))
        .map(|(index, _)| index)
        .collect();

    let age_of = |index: usize| -> u32 {
        let after = boundaries.iter().filter(|&&b| b > index).count();
        u32::try_from(after).unwrap_or(u32::MAX)
    };

    let mut candidates = Vec::new();
    for (index, message) in history.iter().enumerate() {
        let seq = index as u64;
        let age = age_of(index);
        match message.role.as_str() {
            "user" => {
                if !is_synthetic_user(&message.content) {
                    candidates.push(StateCandidate {
                        section: StateSection::Prompt,
                        seq,
                        age_turns: age,
                        text: message.content.clone(),
                    });
                }
            }
            "assistant" => {
                for (name, args) in assistant_tool_calls(&message.content) {
                    if is_edit_tool(&name) {
                        candidates.push(StateCandidate {
                            section: StateSection::Edit,
                            seq,
                            age_turns: age,
                            text: format!("{name} {}", single_line(&args)),
                        });
                    } else if is_index_tool(&name) {
                        candidates.push(StateCandidate {
                            section: StateSection::Index,
                            seq,
                            age_turns: age,
                            text: format!("{name} {}", single_line(&args)),
                        });
                    }
                }
            }
            "tool" => {
                let payload = tool_payload(&message.content);
                if looks_like_tool_error(&payload) {
                    candidates.push(StateCandidate {
                        section: StateSection::ToolErr,
                        seq,
                        age_turns: age,
                        text: payload,
                    });
                }
            }
            _ => {}
        }
    }
    candidates
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(section: StateSection, seq: u64, age: u32, bytes: usize) -> StateCandidate {
        StateCandidate {
            section,
            seq,
            age_turns: age,
            text: "x".repeat(bytes),
        }
    }

    #[test]
    fn section_weights_match_the_plan() {
        assert_eq!(StateSection::ToolErr.weight(), 900);
        assert_eq!(StateSection::Prompt.weight(), 500);
        assert_eq!(StateSection::Edit.weight(), 400);
        assert_eq!(StateSection::Index.weight(), 200);
    }

    #[test]
    fn decay_halves_at_the_half_life() {
        let fresh = candidate(StateSection::Prompt, 0, 0, 100);
        let one_half_life = candidate(StateSection::Prompt, 0, DECAY_HALF_LIFE_TURNS, 100);
        assert_eq!(score(&fresh), 500);
        assert!(
            (score(&one_half_life) as i64 - 250).abs() <= 1,
            "one half-life must halve the score, got {}",
            score(&one_half_life)
        );
    }

    #[test]
    fn heavier_section_outranks_lighter_at_equal_age() {
        let candidates = vec![
            candidate(StateSection::Index, 3, 0, 100),
            candidate(StateSection::ToolErr, 2, 0, 100),
            candidate(StateSection::Edit, 1, 0, 100),
            candidate(StateSection::Prompt, 0, 0, 100),
        ];
        let ccr = CcrStore::new();
        let out = render_resume_state(&candidates, &ccr);
        let toolerr = out.find("[toolerr]").expect("toolerr line");
        let prompt = out.find("[prompt]").expect("prompt line");
        let edit = out.find("[edit]").expect("edit line");
        let index = out.find("[index]").expect("index line");
        assert!(toolerr < prompt && prompt < edit && edit < index);
    }

    #[test]
    fn greedy_packs_under_budget_and_reports_omitted() {
        // 20 * 200 bytes = ~4000 B, well over the 2048 B budget.
        let candidates: Vec<StateCandidate> = (0..20)
            .map(|i| candidate(StateSection::Prompt, i, 0, 200))
            .collect();
        let ccr = CcrStore::new();
        let out = render_resume_state(&candidates, &ccr);
        assert!(
            out.len() <= STATE_BUDGET_BYTES,
            "rendered block must respect the budget, got {} B",
            out.len()
        );
        assert!(out.contains("more:"), "an over-budget set must report omissions");
        assert!(out.starts_with(HEADER));
        assert!(out.ends_with(FOOTER));
    }

    #[test]
    fn higher_seq_wins_ties() {
        // Two identical-value candidates: the newer seq must be packed first.
        let candidates = vec![
            candidate(StateSection::Prompt, 7, 0, 100),
            candidate(StateSection::Prompt, 9, 0, 100),
        ];
        let ccr = CcrStore::new();
        let out = render_resume_state(&candidates, &ccr);
        assert!(out.find("#9").unwrap() < out.find("#7").unwrap());
    }

    #[test]
    fn pointer_fallback_offloads_large_candidate_and_stays_recoverable() {
        let big = StateCandidate {
            section: StateSection::ToolErr,
            seq: 1,
            age_turns: 0,
            text: "z".repeat(POINTER_MIN_BYTES + 100),
        };
        let ccr = CcrStore::new();
        let out = render_resume_state(&[big], &ccr);
        assert!(out.contains("ccr_retrieve(\""), "large text must become a pointer");
        let start = out.find("ccr_retrieve(\"").unwrap() + "ccr_retrieve(\"".len();
        let hash = &out[start..start + 16];
        assert!(ccr.contains(hash), "pointer target must be in the CCR store");
        let recovered = ccr.retrieve(hash, 0, None).expect("retrieve");
        assert_eq!(recovered.len(), 1);
        assert_eq!(recovered[0].as_str().unwrap().len(), POINTER_MIN_BYTES + 100);
    }

    #[test]
    fn small_candidate_is_inlined_not_pointed() {
        let small = candidate(StateSection::Prompt, 0, 0, 40);
        let ccr = CcrStore::new();
        let out = render_resume_state(&[small], &ccr);
        assert!(out.contains("[prompt] #0 (40 B) xxx"));
        assert!(!out.contains("ccr_retrieve"));
    }

    #[test]
    fn empty_candidates_render_empty() {
        let ccr = CcrStore::new();
        assert!(render_resume_state(&[], &ccr).is_empty());
    }
}
