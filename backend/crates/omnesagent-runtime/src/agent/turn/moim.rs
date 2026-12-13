//! Master Operation Injection Mechanism (MOIM) for turn-level ephemeral context.
//!
//! Adapted from Goose's MOIM pattern (Apache-2.0): injects an `agent_only`
//! `<turn-context>` (minute-rounded UTC timestamp for KV-cache prefix stability
//! and working directory) and, when remaining iterations drop to <= 20%, a
//! `<turn-budget>` warning. Skipped automatically on small context windows
//! (`context_limit < 32_000`) to avoid crowding constrained models.

use chrono::{DateTime, Timelike, Utc};
use omnesagent_providers::ChatMessage;
use std::path::Path;

/// Minimum model context window (in tokens) required before MOIM injects
/// ephemeral turn-context blocks.
pub const MOIM_MIN_CONTEXT_LIMIT: usize = 32_000;

/// Remaining-turn ratio threshold (20%) at or below which `<turn-budget>` is emitted.
const TURN_BUDGET_WARN_NUMERATOR: usize = 1;
const TURN_BUDGET_WARN_DENOMINATOR: usize = 5;

/// Inputs for building a single iteration's ephemeral MOIM block.
#[derive(Debug, Clone, Copy)]
pub struct MoimInput<'a> {
    /// Zero-based current iteration index (`0..max_iterations`).
    pub iteration: usize,
    /// Configured maximum iterations for this turn.
    pub max_iterations: usize,
    /// Active model's context window in tokens.
    pub context_limit: usize,
    /// Optional agent workspace / working directory.
    pub working_directory: Option<&'a Path>,
    /// Timezone-aware UTC timestamp (rounded down to the minute for KV-cache stability).
    pub now_utc: DateTime<Utc>,
}

/// Format a UTC timestamp truncated to minute precision (`YYYY-MM-DDTHH:MMZ`)
/// so repeated calls within the same minute keep identical prompt bytes.
pub fn format_minute_rounded_utc(now_utc: DateTime<Utc>) -> String {
    let rounded = now_utc
        .with_second(0)
        .and_then(|dt| dt.with_nanosecond(0))
        .unwrap_or(now_utc);
    rounded.format("%Y-%m-%dT%H:%MZ").to_string()
}

/// Return `true` when the remaining iteration budget is at or below 20% of
/// `max_iterations` (and `max_iterations > 0`).
pub fn is_turn_budget_low(iteration: usize, max_iterations: usize) -> bool {
    if max_iterations == 0 {
        return false;
    }
    let remaining = max_iterations.saturating_sub(iteration);
    remaining.saturating_mul(TURN_BUDGET_WARN_DENOMINATOR)
        <= max_iterations.saturating_mul(TURN_BUDGET_WARN_NUMERATOR)
}

/// Build the ephemeral `<turn-context>` (and optional `<turn-budget>`) payload,
/// or `None` when the active model's context window is below `MOIM_MIN_CONTEXT_LIMIT`.
pub fn build_moim_block(input: MoimInput<'_>) -> Option<String> {
    if input.context_limit < MOIM_MIN_CONTEXT_LIMIT {
        return None;
    }

    let current_time = format_minute_rounded_utc(input.now_utc);
    let mut out = String::with_capacity(256);
    out.push_str("<turn-context agent_only=\"true\">\n");
    out.push_str("current_time: ");
    out.push_str(&current_time);
    out.push('\n');
    if let Some(dir) = input.working_directory {
        out.push_str("working_directory: ");
        out.push_str(&dir.display().to_string());
        out.push('\n');
    }
    out.push_str("</turn-context>");

    if is_turn_budget_low(input.iteration, input.max_iterations) {
        let remaining = input.max_iterations.saturating_sub(input.iteration);
        out.push_str("\n<turn-budget agent_only=\"true\">\n");
        out.push_str(&format!(
            "Remaining tool iterations: {remaining} of {} (<=20% budget left). \
             Converge and deliver a complete final answer instead of starting exploratory branches.\n",
            input.max_iterations
        ));
        out.push_str("</turn-budget>");
    }

    Some(out)
}

/// Inject the ephemeral MOIM block into the outbound provider request messages
/// without mutating the cached system prompt prefix or persisted turn history.
///
/// Appends a trailing user-role message carrying `agent_only` XML tags so the
/// leading system prompt and earlier history remain byte-identical for KV cache.
pub fn inject_moim_message(messages: &mut Vec<ChatMessage>, input: MoimInput<'_>) -> bool {
    let Some(block) = build_moim_block(input) else {
        return false;
    };
    messages.push(ChatMessage::user(block));
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use std::path::PathBuf;

    #[test]
    fn skips_injection_when_context_limit_below_32k() {
        let now = Utc.with_ymd_and_hms(2026, 12, 13, 10, 45, 37).unwrap();
        let block = build_moim_block(MoimInput {
            iteration: 8,
            max_iterations: 10,
            context_limit: 16_384,
            working_directory: Some(Path::new("/workspace")),
            now_utc: now,
        });
        assert!(block.is_none());
    }

    #[test]
    fn rounds_timestamp_to_minute_for_kv_cache_stability() {
        let t1 = Utc.with_ymd_and_hms(2026, 12, 13, 10, 45, 5).unwrap();
        let t2 = Utc.with_ymd_and_hms(2026, 12, 13, 10, 45, 59).unwrap();
        assert_eq!(format_minute_rounded_utc(t1), "2026-12-13T10:45Z");
        assert_eq!(format_minute_rounded_utc(t1), format_minute_rounded_utc(t2));
    }

    #[test]
    fn emits_turn_budget_only_when_remaining_at_or_below_20_percent() {
        let now = Utc.with_ymd_and_hms(2026, 12, 13, 10, 45, 0).unwrap();
        let dir = PathBuf::from("/repo");

        // iteration 7 of 10 -> 3 remaining (30%) -> no budget warning
        let plenty = build_moim_block(MoimInput {
            iteration: 7,
            max_iterations: 10,
            context_limit: 64_000,
            working_directory: Some(&dir),
            now_utc: now,
        })
        .expect("block expected at 64k context");
        assert!(plenty.contains("<turn-context agent_only=\"true\">"));
        assert!(plenty.contains("current_time: 2026-12-13T10:45Z"));
        assert!(plenty.contains("working_directory: /repo"));
        assert!(!plenty.contains("<turn-budget"));

        // iteration 8 of 10 -> 2 remaining (20%) -> budget warning emitted
        let low = build_moim_block(MoimInput {
            iteration: 8,
            max_iterations: 10,
            context_limit: 64_000,
            working_directory: Some(&dir),
            now_utc: now,
        })
        .expect("block expected at 64k context");
        assert!(low.contains("<turn-budget agent_only=\"true\">"));
        assert!(low.contains("Remaining tool iterations: 2 of 10"));
    }

    #[test]
    fn inject_preserves_system_prompt_prefix() {
        let now = Utc.with_ymd_and_hms(2026, 12, 13, 10, 45, 0).unwrap();
        let mut msgs = vec![
            ChatMessage::system("stable system prompt".to_string()),
            ChatMessage::user("hello".to_string()),
        ];
        let injected = inject_moim_message(
            &mut msgs,
            MoimInput {
                iteration: 9,
                max_iterations: 10,
                context_limit: 128_000,
                working_directory: None,
                now_utc: now,
            },
        );
        assert!(injected);
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[0].content, "stable system prompt");
        assert!(msgs[2].content.contains("<turn-budget"));
    }
}
