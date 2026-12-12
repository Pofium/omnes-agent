//! Pre-iteration history maintenance: orphaned tool-message removal,
//! system-message normalization, and Hybrid Backward Scanned FIFO masking of
//! old tool output. No preemptive token-budget trimming runs here; context
//! trimming is reactive and turn-bounded (see `trim_to_recent_turns`).

use crate::agent::history::normalize_system_messages;
use omnesagent_compression::{CcrStore, mask_prunable_tool_outputs};
use omnesagent_providers::ChatMessage;

pub(crate) fn preflight_history_maintenance(history: &mut Vec<ChatMessage>, ccr: &CcrStore) {
    // Remove orphaned tool-role messages whose assistant (tool_calls)
    // counterpart was dropped by turn-boundary trimming or session history
    // reloading.  Without this, model_providers like MiniMax reject the
    // request with "tool result's tool id not found" (bug
    let pruned_in_loop = crate::agent::history_pruner::remove_orphaned_tool_messages(history);
    if !pruned_in_loop.is_empty() {
        ::omnesagent_log::record!(
            WARN,
            ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Delete)
                .with_category(::omnesagent_log::EventCategory::Agent)
                .with_outcome(::omnesagent_log::EventOutcome::Unknown)
                .with_attrs(::serde_json::json!({
                    "removed": pruned_in_loop.removed,
                    "orphan_tool_call_ids": pruned_in_loop.orphan_tool_call_ids,
                })),
            "remove_orphaned_tool_messages fired inside run_tool_call_loop: \
             assistant tool_use blocks and/or tool_results were stripped from \
             the live history. If this fires mid-conversation the model loses \
             the in-flight tool work and acts like it just woke up."
        );
    }
    normalize_system_messages(history);

    // I3.2: Hybrid Backward Scanned FIFO — the newest tool outputs stay intact
    // inside the protection window; older ones are retroactively offloaded to
    // the CCR store with a short preview + marker, so the bytes remain
    // recoverable on demand through `ccr_search` / `ccr_retrieve` instead of
    // being silently dropped.
    let outcome = mask_prunable_tool_outputs(history, ccr);
    if outcome.masked > 0 {
        ::omnesagent_log::record!(
            INFO,
            ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Note)
                .with_category(::omnesagent_log::EventCategory::Agent)
                .with_outcome(::omnesagent_log::EventOutcome::Success)
                .with_attrs(::serde_json::json!({
                    "masked": outcome.masked,
                    "tokens_saved": outcome.tokens_saved,
                })),
            "hybrid_backward_fifo_masked_old_tool_outputs"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `role="assistant"` dispatch message carrying one `tool_calls` entry,
    /// shaped exactly like the JSON `append_tool_round_to_history` writes.
    fn assistant_dispatch(id: &str) -> ChatMessage {
        ChatMessage::assistant(
            serde_json::json!({
                "content": serde_json::Value::Null,
                "tool_calls": [{ "id": id, "name": "shell", "arguments": "{}" }],
            })
            .to_string(),
        )
    }

    /// A `role="tool"` result message whose payload is `bytes` bytes of filler,
    /// paired with `id` so the orphan pruner keeps it.
    fn tool_result(id: &str, bytes: usize) -> ChatMessage {
        ChatMessage::tool(
            serde_json::json!({
                "tool_call_id": id,
                "content": "x".repeat(bytes),
            })
            .to_string(),
        )
    }

    #[test]
    fn preflight_masks_old_tool_output_and_keeps_the_newest() {
        let ccr = CcrStore::new();
        // Four ~40k-token outputs, each in a realistic assistant+tool pair:
        // the newest two fill the 50k protection window, the older two are
        // prunable past the 30k batch trigger.
        let mut history = vec![ChatMessage::system("system"), ChatMessage::user("go")];
        for i in 0..4 {
            history.push(assistant_dispatch(&format!("t{i}")));
            history.push(tool_result(&format!("t{i}"), 160_000));
        }
        preflight_history_maintenance(&mut history, &ccr);

        // Layout: 0 sys, 1 user, 2 A(t0), 3 T(t0), 4 A(t1), 5 T(t1),
        // 6 A(t2), 7 T(t2), 8 A(t3), 9 T(t3).
        // Oldest tool output (T t0) is masked to a recoverable preview; the
        // newest (T t3) is untouched.
        assert!(history[3].content.contains("<<ccr:"));
        assert!(!history[9].content.contains("<<ccr:"));
        let content = &history[3].content;
        let start = content.find("<<ccr:").expect("marker") + "<<ccr:".len();
        assert!(ccr.contains(&content[start..start + 16]));
    }

    #[test]
    fn preflight_leaves_a_small_history_untouched() {
        let ccr = CcrStore::new();
        let mut history = vec![
            ChatMessage::system("system"),
            ChatMessage::user("hi"),
            assistant_dispatch("t0"),
            tool_result("t0", 8_000),
        ];
        preflight_history_maintenance(&mut history, &ccr);
        assert!(!history[3].content.contains("<<ccr:"));
    }
}
