//! Results collection: build per-tool outputs (with receipts and truncation),
//! feed the pattern-based loop detector, and run the time-gated
//! identical-output abort.
//!
//! Tool output is squeezed by the process-global compressor before it reaches
//! history. When that compression offloads oversized content it leaves a
//! `<<ccr:{hash} ...>>` marker in place of the payload and stores the payload
//! in [`global_ccr_store`], which the read-only `ccr_search` / `ccr_retrieve`
//! tools expose back to the model.

use crate::agent::history::{
    append_or_merge_system_message, canonicalize_tool_result_media_markers_for,
    truncate_tool_result,
};
use crate::agent::loop_detector::LoopDetector;
use crate::agent::tool_execution::ToolExecutionOutcome;
use anyhow::Result;
use omnesagent_compression::LostBetTracker;
use std::collections::HashSet;
use std::fmt::Write;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use omnesagent_config::schema::PacingConfig;
use omnesagent_providers::ChatMessage;
use omnesagent_tool_call_parser::ParsedToolCall;

static GLOBAL_COMPRESSOR: std::sync::LazyLock<omnesagent_compression::TokenCompressor> =
    std::sync::LazyLock::new(omnesagent_compression::TokenCompressor::default);

/// Process-global lost-bet memory (Ф-I3, I3.1).
///
/// A *bet* is placed whenever compression offloads a tool output to a
/// `<<ccr:{hash} ...>>` marker; it is *lost* when the model pays to recover
/// that hash (`ccr_search` / `ccr_retrieve`) within a couple of rounds. A lost
/// bet raises that tool's own compression limits for the rest of the session,
/// so its next output survives intact instead of being offloaded again. Like
/// the CCR store it reads back from, this lives for the process — the desktop
/// session boundary — not per turn loop.
static LOST_BETS: std::sync::LazyLock<Mutex<LostBetTracker>> =
    std::sync::LazyLock::new(|| Mutex::new(LostBetTracker::new()));

/// Locks the process-global lost-bet tracker, recovering from a poisoned lock
/// (a panicking tool call must not disable the adaptation for the session).
fn lock_lost_bets() -> std::sync::MutexGuard<'static, LostBetTracker> {
    LOST_BETS.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Re-baselines the in-flight bets at the start of a new turn loop (the raised
/// limits earned earlier this session persist — see [`LostBetTracker::reset_pending`]).
pub(crate) fn reset_lost_bet_pending() {
    lock_lost_bets().reset_pending();
}

/// The tools whose execution means the model recovered offloaded content.
fn is_ccr_retrieval_tool(name: &str) -> bool {
    name == "ccr_search" || name == "ccr_retrieve"
}

/// Handle to the process-global CCR store.
///
/// The compression layer offloads oversized tool output into this store and
/// leaves a `<<ccr:{hash} ...>>` marker in the prompt; the internal
/// `ccr_search`/`ccr_retrieve` tools read it back on demand. `CcrStore` clones
/// are cheap and share the same underlying entries.
pub(crate) fn global_ccr_store() -> omnesagent_compression::CcrStore {
    GLOBAL_COMPRESSOR.ccr.clone()
}

/// One round's collected tool results.
pub(crate) struct CollectedResults {
    /// Per-call `(tool_call_id, output)` so native-mode history can emit one
    /// `role=tool` message per call with the correct ID.
    pub(crate) individual_results: Vec<(Option<String>, String)>,
    /// XML `<tool_result>` blocks for prompt-mode history.
    pub(crate) tool_results: String,
    /// Concatenated non-ignored outputs feeding the identical-output hash.
    pub(crate) detection_relevant_output: String,
}

/// Collect this round's tool results (upstream loop body, results-collection
/// section): feed the loop detector (Warning/Block append system messages;
/// Break bails), canonicalize media markers, truncate, append receipts, and
/// build the per-call and XML result forms.
#[allow(clippy::too_many_arguments)]
pub(crate) fn collect_tool_results(
    ordered_results: Vec<Option<(String, Option<String>, ToolExecutionOutcome)>>,
    tool_calls: &[ParsedToolCall],
    history: &mut Vec<ChatMessage>,
    loop_detector: &mut LoopDetector,
    loop_ignore_tools: &HashSet<&str>,
    max_tool_result_chars: usize,
    collected_receipts: Option<&Mutex<Vec<String>>>,
    model: &str,
    iteration: usize,
    turn_id: &str,
    compression_policy: &omnesagent_compression::CompressionPolicy,
    gate_decisions: &[Option<bool>],
) -> Result<CollectedResults> {
    let mut tool_results = String::new();
    let mut individual_results: Vec<(Option<String>, String)> = Vec::new();
    let mut detection_relevant_output = String::new();
    // The most recent user instruction drives relevance-aware compaction, so
    // prompt-relevant lines survive truncation of large tool output.
    let last_user_prompt = history
        .iter()
        .rev()
        .find(|message| message.role == "user" && !message.is_pruned_context_separator())
        .map(|message| message.content.clone());

    // I3.1: settle any CCR retrieval *before* this round's compressions, so a
    // hash the model fetched is matched against earlier bets — not against the
    // bets we are about to place this very round.
    let round = u64::try_from(iteration).unwrap_or(u64::MAX);
    let saw_ccr_retrieval = ordered_results
        .iter()
        .any(|entry| entry.as_ref().is_some_and(|(name, _, _)| is_ccr_retrieval_tool(name)));
    if saw_ccr_retrieval {
        let lost = lock_lost_bets().observe_retrieval(round);
        if !lost.is_empty() {
            ::omnesagent_log::record!(
                DEBUG,
                ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Note)
                    .with_category(::omnesagent_log::EventCategory::Tool)
                    .with_outcome(::omnesagent_log::EventOutcome::Unknown)
                    .with_attrs(::serde_json::json!({
                        "lost_bets": lost,
                        "round": round,
                        "trace_id": turn_id,
                    })),
                "compression lost bet: the model recovered offloaded output, raising that \
                 tool's compression limits for the rest of the session"
            );
        }
    }

    // Use enumerate *before* filter_map so result_index stays aligned with
    // tool_calls even when some ordered_results entries are None.
    for (result_index, (tool_name, tool_call_id, outcome)) in ordered_results
        .into_iter()
        .enumerate()
        .filter_map(|(i, opt)| opt.map(|v| (i, v)))
    {
        if !loop_ignore_tools.contains(tool_name.as_str()) {
            if outcome.success {
                detection_relevant_output.push_str(&outcome.output);
            }

            let args = tool_calls
                .get(result_index)
                .map(|c| &c.arguments)
                .unwrap_or(&serde_json::Value::Null);
            let det_result = if outcome.success {
                loop_detector.record(&tool_name, args, &outcome.output)
            } else {
                crate::agent::loop_detector::LoopDetectionResult::Ok
            };
            match det_result {
                crate::agent::loop_detector::LoopDetectionResult::Ok => {}
                crate::agent::loop_detector::LoopDetectionResult::Warning(ref msg) => {
                    ::omnesagent_log::record!(
                        WARN,
                        ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Note)
                            .with_category(::omnesagent_log::EventCategory::Tool)
                            .with_outcome(::omnesagent_log::EventOutcome::Unknown)
                            .with_attrs(
                                ::serde_json::json!({"tool": tool_name, "msg": msg.to_string()})
                            ),
                        "loop detector warning"
                    );
                    append_or_merge_system_message(history, format!("[Loop Detection] {msg}"));
                }
                crate::agent::loop_detector::LoopDetectionResult::Block(ref msg) => {
                    ::omnesagent_log::record!(
                        WARN,
                        ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Reject)
                            .with_category(::omnesagent_log::EventCategory::Tool)
                            .with_outcome(::omnesagent_log::EventOutcome::Failure)
                            .with_attrs(
                                ::serde_json::json!({"tool": tool_name, "msg": msg.to_string()})
                            ),
                        "loop detector blocked tool call"
                    );
                    // Replace the tool output with the block message.
                    // We still continue the loop so the LLM sees the block feedback.
                    append_or_merge_system_message(
                        history,
                        format!("[Loop Detection — BLOCKED] {msg}"),
                    );
                }
                crate::agent::loop_detector::LoopDetectionResult::Break(msg) => {
                    ::omnesagent_log::record!(
                        WARN,
                        ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Fail)
                            .with_category(::omnesagent_log::EventCategory::Tool)
                            .with_outcome(::omnesagent_log::EventOutcome::Failure)
                            .with_attrs(::serde_json::json!({
                                "model": model,
                                "iteration": iteration + 1,
                                "tool": tool_name,
                                "message": msg,
                                "trace_id": turn_id,
                            })),
                        "loop_detector_circuit_breaker"
                    );
                    anyhow::bail!("Agent loop aborted by loop detector: {msg}");
                }
            }
        }
        let canonical_output =
            canonicalize_tool_result_media_markers_for(&tool_name, &outcome.output);

        // Native in-process token compression (SmartCrusher + Deduplication +
        // family tuning), narrowed by the turn's classified intent — the
        // policy is resolved once per turn in `run_tool_call_loop`. Offloaded
        // content stays recoverable via the `<<ccr:{hash}>>` marker + the
        // `ccr_search` / `ccr_retrieve` tools.
        //
        // I3.1: the tool's own limits adapt to its lost-bet history, so a tool
        // whose offload the model had to recover is compressed less aggressively
        // for the rest of the session.
        //
        // I3.4: the optional System One gate may have ruled this mid-sized
        // output worth keeping whole. Only a `Some(false)` verdict skips
        // compression; anything else (no gate, outside the 4-32 KiB band, S1
        // unavailable) compresses exactly as before.
        let keep_whole = matches!(gate_decisions.get(result_index), Some(Some(false)));
        let compressed = if keep_whole {
            canonical_output
        } else {
            let (max_json_rows, max_log_lines) = {
                let bets = lock_lost_bets();
                (bets.json_rows_for(&tool_name), bets.log_lines_for(&tool_name))
            };
            GLOBAL_COMPRESSOR.compress_tool_output_with_limits(
                &canonical_output,
                compression_policy,
                last_user_prompt.as_deref(),
                max_json_rows,
                max_log_lines,
            )
        };
        // A `<<ccr:..>>` marker means the bytes were offloaded: that is the bet.
        if compressed.contains("<<ccr:") {
            lock_lost_bets().note_bet(&tool_name, round);
        }

        let mut result_output = truncate_tool_result(&compressed, max_tool_result_chars);
        // Append HMAC receipt to tool result when receipts are enabled
        if let Some(ref receipt) = outcome.receipt {
            ::omnesagent_log::record!(
                DEBUG,
                ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Note)
                    .with_category(::omnesagent_log::EventCategory::Tool)
                    .with_attrs(::serde_json::json!({"tool": tool_name, "receipt": receipt})),
                "Tool receipt generated"
            );
            result_output = format!("{result_output}\n\n[receipt: {receipt}]");
            if let Some(store) = collected_receipts
                && let Ok(mut v) = store.lock()
            {
                v.push(format!("{tool_name}: {receipt}"));
            }
        }
        individual_results.push((tool_call_id, result_output.clone()));
        let _ = writeln!(
            tool_results,
            "<tool_result name=\"{}\">\n{}\n</tool_result>",
            tool_name, result_output
        );
    }

    Ok(CollectedResults {
        individual_results,
        tool_results,
        detection_relevant_output,
    })
}

/// Time-gated identical-output abort (upstream loop body): when
/// `pacing.loop_detection_min_elapsed_secs` has elapsed, hash the
/// detection-relevant output and bail after 3+ consecutive identical rounds.
#[allow(clippy::too_many_arguments)]
pub(crate) fn check_identical_output_abort(
    detection_relevant_output: &str,
    loop_started_at: Instant,
    pacing: &PacingConfig,
    consecutive_identical_outputs: &mut usize,
    last_tool_output_hash: &mut Option<u64>,
    model: &str,
    iteration: usize,
    turn_id: &str,
) -> Result<()> {
    let loop_detection_active = match pacing.loop_detection_min_elapsed_secs {
        Some(min_secs) => loop_started_at.elapsed() >= Duration::from_secs(min_secs),
        None => false, // disabled when not configured (backwards compatible)
    };

    if loop_detection_active && !detection_relevant_output.is_empty() {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        detection_relevant_output.hash(&mut hasher);
        let current_hash = hasher.finish();

        if *last_tool_output_hash == Some(current_hash) {
            *consecutive_identical_outputs += 1;
        } else {
            *consecutive_identical_outputs = 0;
            *last_tool_output_hash = Some(current_hash);
        }

        // Bail if we see 3+ consecutive identical tool outputs (clear runaway).
        if *consecutive_identical_outputs >= 3 {
            ::omnesagent_log::record!(
                WARN,
                ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Fail)
                    .with_category(::omnesagent_log::EventCategory::Tool)
                    .with_outcome(::omnesagent_log::EventOutcome::Failure)
                    .with_attrs(::serde_json::json!({
                        "model": model,
                        "iteration": iteration + 1,
                        "consecutive_identical": *consecutive_identical_outputs,
                        "trace_id": turn_id,
                    })),
                "tool_loop_identical_output_abort"
            );
            anyhow::bail!(
                "Agent loop aborted: identical tool output detected {} consecutive times",
                *consecutive_identical_outputs
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::loop_detector::{LoopDetector, LoopDetectorConfig};
    use crate::agent::tool_execution::ToolExecutionOutcome;
    use omnesagent_tool_call_parser::ParsedToolCall;

    const RATE_LIMIT_ERR: &str = "Rate limit exceeded: too many actions in the last hour";

    fn outcome(output: &str, success: bool) -> ToolExecutionOutcome {
        ToolExecutionOutcome {
            output: output.to_string(),
            success,
            error_reason: if success {
                None
            } else {
                Some(output.to_string())
            },
            duration: Duration::from_millis(1),
            receipt: None,
            output_data: None,
        }
    }

    /// Run one results-collection pass over `n` `file_read` calls that each use
    /// different args but return an identical `output` string, with the given
    /// `success` flag.
    fn run(n: usize, output: &str, success: bool) -> Result<CollectedResults> {
        let mut detector = LoopDetector::new(LoopDetectorConfig::default());
        let ignore: HashSet<&str> = HashSet::new();
        let mut history: Vec<ChatMessage> = Vec::new();
        let mut tool_calls: Vec<ParsedToolCall> = Vec::new();
        let mut ordered: Vec<Option<(String, Option<String>, ToolExecutionOutcome)>> = Vec::new();
        for i in 0..n {
            tool_calls.push(ParsedToolCall {
                name: "file_read".to_string(),
                arguments: serde_json::json!({ "path": format!("file_{i}.rs") }),
                tool_call_id: None,
            });
            ordered.push(Some((
                "file_read".to_string(),
                None,
                outcome(output, success),
            )));
        }
        collect_tool_results(
            ordered,
            &tool_calls,
            &mut history,
            &mut detector,
            &ignore,
            10_000,
            None,
            "test-model",
            0,
            "turn-test",
            &omnesagent_compression::CompressionPolicy::default(),
            &[],
        )
    }

    #[test]
    fn failed_tool_results_do_not_trip_no_progress_breaker() {
        // Many failed reads (different paths, identical rate-limit error) must
        // NOT abort the turn: a recoverable rate-limit/budget error is not a
        // "no progress" exploration loop. Regression for the circuit breaker
        // firing on `file_read` "called N times ... identical results".
        assert!(run(8, RATE_LIMIT_ERR, false).is_ok());
    }

    #[test]
    fn successful_identical_results_still_trip_no_progress_breaker() {
        // Identical *successful* output across different args is the genuine
        // stuck-loop signaland must still hard-abort the turn.
        let err = match run(8, "byte-identical successful output", true) {
            Ok(_) => panic!("expected the no-progress circuit breaker to abort the turn"),
            Err(e) => e.to_string(),
        };
        assert!(err.contains("loop detector"), "got: {err}");
    }

    fn run_hash_path(n: usize, output: &str, success: bool) -> Result<()> {
        // `Some(0)` => loop detection active immediately (`elapsed() >= 0s`).
        let pacing = PacingConfig {
            loop_detection_min_elapsed_secs: Some(0),
            ..PacingConfig::default()
        };
        let loop_started_at = Instant::now();
        let mut consecutive_identical_outputs = 0usize;
        let mut last_tool_output_hash: Option<u64> = None;
        let mut detector = LoopDetector::new(LoopDetectorConfig::default());
        let ignore: HashSet<&str> = HashSet::new();
        for iteration in 0..n {
            let mut history: Vec<ChatMessage> = Vec::new();
            let tool_calls = vec![ParsedToolCall {
                name: "file_read".to_string(),
                arguments: serde_json::json!({ "path": format!("file_{iteration}.rs") }),
                tool_call_id: None,
            }];
            let ordered = vec![Some((
                "file_read".to_string(),
                None,
                outcome(output, success),
            ))];
            let collected = collect_tool_results(
                ordered,
                &tool_calls,
                &mut history,
                &mut detector,
                &ignore,
                10_000,
                None,
                "test-model",
                iteration,
                "turn-test",
                &omnesagent_compression::CompressionPolicy::default(),
                &[],
            )?;
            check_identical_output_abort(
                &collected.detection_relevant_output,
                loop_started_at,
                &pacing,
                &mut consecutive_identical_outputs,
                &mut last_tool_output_hash,
                "test-model",
                iteration,
                "turn-test",
            )?;
        }
        Ok(())
    }

    #[test]
    fn failed_identical_outputs_do_not_trip_hash_based_abort() {
        assert!(run_hash_path(8, RATE_LIMIT_ERR, false).is_ok());
    }
}
