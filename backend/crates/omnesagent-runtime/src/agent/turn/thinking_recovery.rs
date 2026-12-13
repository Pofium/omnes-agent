//! Auto-continuation recovery for thinking-only or truncated responses without
//! tool calls (Goose `ThinkingRecoveryOperation`, Apache-2.0).

/// Maximum number of thinking-recovery continuation attempts per turn.
pub const MAX_THINKING_RECOVERY_ATTEMPTS: usize = 2;

/// Classification of whether a tool-free model response needs thinking recovery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThinkingRecoveryDecision {
    /// Normal visible answer — no recovery needed.
    NotNeeded,
    /// Response produced only reasoning/thinking without visible output — issue
    /// an auto-continuation prompt and retry within the same turn.
    Recover {
        attempt: usize,
        continuation_prompt: String,
    },
    /// Thinking-only output persisted beyond `MAX_THINKING_RECOVERY_ATTEMPTS`.
    Exhausted,
}

/// Stateful per-turn tracker for thinking-only response recovery.
#[derive(Debug, Default)]
pub struct ThinkingRecovery {
    attempts: usize,
    max_attempts: usize,
}

impl ThinkingRecovery {
    /// Create a recovery tracker bounded by `MAX_THINKING_RECOVERY_ATTEMPTS`.
    pub fn new() -> Self {
        Self {
            attempts: 0,
            max_attempts: MAX_THINKING_RECOVERY_ATTEMPTS,
        }
    }

    /// Number of recovery attempts already consumed in this turn.
    #[cfg(test)]
    pub fn attempts(&self) -> usize {
        self.attempts
    }

    /// Evaluate a tool-free response. Returns `Recover` when visible text is
    /// empty even though the model emitted thinking/reasoning content (either
    /// structured `reasoning_content` or inline `<think>` blocks).
    pub fn evaluate(
        &mut self,
        raw_response_text: &str,
        visible_display_text: &str,
        has_reasoning_content: bool,
    ) -> ThinkingRecoveryDecision {
        let has_inline_think =
            raw_response_text.contains("<think>") || raw_response_text.contains("<thinking>");
        let is_thinking_only =
            visible_display_text.trim().is_empty() && (has_reasoning_content || has_inline_think);

        if !is_thinking_only {
            return ThinkingRecoveryDecision::NotNeeded;
        }

        if self.attempts >= self.max_attempts {
            return ThinkingRecoveryDecision::Exhausted;
        }

        self.attempts += 1;
        ThinkingRecoveryDecision::Recover {
            attempt: self.attempts,
            continuation_prompt: "[Thinking recovery]\n\
                Your previous response contained only internal reasoning with no visible answer \
                or tool call. Continue directly from your reasoning and provide either the next \
                required tool call or the final user-facing response."
                .to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovers_thinking_only_inline_response_up_to_max_attempts() {
        let mut recovery = ThinkingRecovery::new();
        let raw = "<think>planning the answer carefully</think>";

        let first = recovery.evaluate(raw, "", false);
        assert!(matches!(
            first,
            ThinkingRecoveryDecision::Recover { attempt: 1, .. }
        ));

        let second = recovery.evaluate(raw, "   ", false);
        assert!(matches!(
            second,
            ThinkingRecoveryDecision::Recover { attempt: 2, .. }
        ));

        let third = recovery.evaluate(raw, "", false);
        assert_eq!(third, ThinkingRecoveryDecision::Exhausted);
        assert_eq!(recovery.attempts(), MAX_THINKING_RECOVERY_ATTEMPTS);
    }

    #[test]
    fn recovers_structured_reasoning_only_response() {
        let mut recovery = ThinkingRecovery::new();
        let decision = recovery.evaluate("", "", true);
        assert!(matches!(
            decision,
            ThinkingRecoveryDecision::Recover { attempt: 1, .. }
        ));
    }

    #[test]
    fn skips_recovery_when_visible_text_present() {
        let mut recovery = ThinkingRecovery::new();
        let decision = recovery.evaluate("<think>ok</think>Here is the answer.", "Here is the answer.", true);
        assert_eq!(decision, ThinkingRecoveryDecision::NotNeeded);
        assert_eq!(recovery.attempts(), 0);
    }
}
