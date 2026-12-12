//! Hybrid Backward Scanned FIFO tool-output masking (Ф-I3, I3.2).
//!
//! Clean-room port of the `gemini-cli` `ToolOutputMaskingService` algorithm
//! (Apache-2.0) into the compression layer:
//!
//! 1. **Protection window** — the newest [`PROTECTION_THRESHOLD_TOKENS`] tokens
//!    of tool output are never touched, so the model always sees the freshest
//!    results in full.
//! 2. **Global aggregation** — scanning backwards past that window collects the
//!    remaining `role="tool"` outputs that have not been masked yet.
//! 3. **Batch trigger** — masking fires only once the collected prunable tokens
//!    exceed [`MIN_PRUNABLE_THRESHOLD_TOKENS`] (so small outputs are preserved
//!    until they collectively justify the offload overhead).
//!
//! Masking offloads the full output to the CCR store and replaces it with a
//! short head/tail preview plus the `<<ccr:{hash} ...>>` marker, so the bytes
//! stay recoverable on demand through `ccr_search` / `ccr_retrieve` (ADR-I1).

use crate::ccr_store::{CcrStore, DEFAULT_LOG_CHUNK_SIZE, content_hash};
use omnesagent_api::model_provider::ChatMessage;

/// Newest tool-output tokens kept untouched: masking only starts past this.
pub const PROTECTION_THRESHOLD_TOKENS: usize = 50_000;
/// Minimum prunable tokens before masking pays for the offload overhead.
pub const MIN_PRUNABLE_THRESHOLD_TOKENS: usize = 30_000;
/// Head/tail characters kept in the preview of a masked tool output.
const PREVIEW_CHARS: usize = 250;
/// The marker that identifies a tool output the compression layer already
/// offloaded (present in both this masker's output and `SmartCrusher`'s).
const CCR_MARKER: &str = "<<ccr:";

/// Outcome of one masking pass.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MaskOutcome {
    /// Number of tool outputs replaced by a preview + marker.
    pub masked: usize,
    /// Estimated tokens removed from the prompt.
    pub tokens_saved: usize,
}

/// Estimates tokens for one message content with the shared ~4 chars/token
/// heuristic plus framing, matching `agent::history::estimate_history_tokens`.
fn estimate_tokens(content: &str) -> usize {
    content.len().div_ceil(4) + 4
}

/// Head+tail preview of a masked output (the general-tool form of the port).
fn preview(content: &str) -> String {
    let chars: Vec<char> = content.chars().collect();
    if chars.len() <= PREVIEW_CHARS * 2 + 2 {
        return content.to_string();
    }
    let head: String = chars[..PREVIEW_CHARS].iter().collect();
    let tail: String = chars[chars.len() - PREVIEW_CHARS..].iter().collect();
    format!("{head}\n... [TRUNCATED] ...\n{tail}")
}

/// Backward-scans `history` and masks the older `role="tool"` outputs that sit
/// past the protection window, offloading each into `ccr`.
///
/// Returns [`MaskOutcome::default`] (no change) when the prunable set does not
/// reach [`MIN_PRUNABLE_THRESHOLD_TOKENS`], so a small history is never touched.
#[must_use]
pub fn mask_prunable_tool_outputs(history: &mut [ChatMessage], ccr: &CcrStore) -> MaskOutcome {
    if history.is_empty() {
        return MaskOutcome::default();
    }

    let mut cumulative = 0usize;
    let mut boundary_reached = false;
    let mut prunable: Vec<usize> = Vec::new();
    let mut total_prunable = 0usize;

    // Backward scan: the newest tool outputs accumulate into the protection
    // window; everything beyond it is a pruning candidate.
    for index in (0..history.len()).rev() {
        let message = &history[index];
        if message.role != "tool" || message.content.contains(CCR_MARKER) {
            continue;
        }
        let tokens = estimate_tokens(&message.content);
        if !boundary_reached {
            cumulative += tokens;
            if cumulative > PROTECTION_THRESHOLD_TOKENS {
                boundary_reached = true;
                total_prunable += tokens;
                prunable.push(index);
            }
        } else {
            total_prunable += tokens;
            prunable.push(index);
        }
    }

    if total_prunable < MIN_PRUNABLE_THRESHOLD_TOKENS {
        return MaskOutcome::default();
    }

    let mut outcome = MaskOutcome::default();
    for index in prunable {
        let original = std::mem::take(&mut history[index].content);
        let before = estimate_tokens(&original);
        let hash = content_hash(&original);
        let lines: Vec<String> = original.lines().map(str::to_string).collect();
        ccr.store_log(hash.clone(), lines, DEFAULT_LOG_CHUNK_SIZE);
        let masked = format!(
            "<tool_output_masked>\n{}\n\nOutput too large. Full output available via \
             ccr_search(\"{hash}\", query) — <<ccr:{hash} output_masked>>.\n</tool_output_masked>",
            preview(&original)
        );
        let after = estimate_tokens(&masked);
        history[index].content = masked;
        outcome.masked += 1;
        outcome.tokens_saved = outcome
            .tokens_saved
            .saturating_add(before.saturating_sub(after));
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tool message whose content is `bytes` bytes of filler.
    fn big_tool(bytes: usize) -> ChatMessage {
        ChatMessage::tool("x".repeat(bytes))
    }

    #[test]
    fn small_history_is_left_untouched() {
        let ccr = CcrStore::new();
        let mut history = vec![
            ChatMessage::system("system"),
            ChatMessage::user("hi"),
            big_tool(40_000), // ~10k tokens, below the 80k watermark
        ];
        let before = history.clone();
        let outcome = mask_prunable_tool_outputs(&mut history, &ccr);
        assert_eq!(outcome, MaskOutcome::default());
        assert_eq!(history.len(), before.len());
        assert!(!history[2].content.contains(CCR_MARKER));
    }

    #[test]
    fn oldest_outputs_are_masked_and_newest_is_protected() {
        let ccr = CcrStore::new();
        // Four 160 KB tool outputs: ~40k tokens each. The newest two (~80k)
        // fill the protection window; the older two are prunable.
        let mut history = vec![ChatMessage::system("system")];
        for _ in 0..4 {
            history.push(big_tool(160_000));
        }
        let outcome = mask_prunable_tool_outputs(&mut history, &ccr);

        assert!(outcome.masked >= 1, "prunnable set must trigger masking");
        // The newest tool output stays intact (inside the protection window).
        assert!(!history[4].content.contains(CCR_MARKER));
        // The oldest is masked with a preview + recoverable marker.
        assert!(history[1].content.contains(CCR_MARKER));
        assert!(history[1].content.contains("<tool_output_masked>"));
        assert!(
            history[1].content.len() < 5_000,
            "masked output must be a short preview"
        );
        assert!(outcome.tokens_saved > 0);
    }

    #[test]
    fn masked_output_is_recoverable_through_the_ccr_store() {
        let ccr = CcrStore::new();
        let mut history = vec![ChatMessage::system("system")];
        for _ in 0..4 {
            history.push(big_tool(160_000));
        }
        let _ = mask_prunable_tool_outputs(&mut history, &ccr);

        // Pull the hash out of the oldest marker and confirm the CCR store
        // still holds the offloaded payload for on-demand recovery.
        let content = &history[1].content;
        let start = content.find("<<ccr:").expect("marker") + "<<ccr:".len();
        let hash = &content[start..start + 16];
        assert!(ccr.contains(hash));
        assert!(ccr.search(hash, "xxxx", 1).is_empty() || ccr.retrieve(hash, 0, Some(1)).is_some());
    }

    #[test]
    fn already_masked_outputs_are_skipped() {
        let ccr = CcrStore::new();
        let mut history = vec![ChatMessage::system("system")];
        let mut already = big_tool(160_000);
        already.content = format!("preview ... <<ccr:deadbeefdeadbeef output_masked>>");
        history.push(already);
        for _ in 0..4 {
            history.push(big_tool(160_000));
        }
        let _ = mask_prunable_tool_outputs(&mut history, &ccr);
        // The pre-masked message keeps its original marker untouched.
        assert!(history[1].content.starts_with("preview ..."));
    }

    #[test]
    fn preview_keeps_head_and_tail() {
        let content: String = (0..2000).map(|i| char::from(b'a' + (i % 26) as u8)).collect();
        let preview = preview(&content);
        assert!(preview.contains("[TRUNCATED]"));
        assert!(preview.len() < content.len());
    }
}
