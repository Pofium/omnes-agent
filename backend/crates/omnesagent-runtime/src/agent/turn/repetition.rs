//! Consecutive identical tool-call repetition guard (Goose `RepetitionInspector`,
//! Apache-2.0).
//!
//! Tracks consecutive identical `(tool_name, canonical_args)` invocations across
//! iterations of a single turn and interrupts when the streak reaches
//! `max_repetitions` (default: 3), returning an actionable explanation so the
//! model changes strategy instead of looping.

use omnesagent_tool_call_parser::canonicalize_json_for_tool_signature;

/// Default consecutive identical call threshold before interrupting the loop.
pub const DEFAULT_MAX_REPETITIONS: usize = 3;

/// Outcome of checking one tool call against the repetition guard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepetitionVerdict {
    /// Call is allowed to proceed.
    Allow,
    /// Consecutive identical call limit reached; block execution and feed the
    /// explanation back to the model as a failed tool result.
    Interrupt {
        consecutive_count: usize,
        explanation: String,
    },
}

/// Stateful per-turn inspector detecting consecutive identical tool invocations.
#[derive(Debug, Clone)]
pub struct RepetitionInspector {
    max_repetitions: usize,
    last_signature: Option<(String, String)>,
    consecutive_count: usize,
}

impl Default for RepetitionInspector {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_REPETITIONS)
    }
}

impl RepetitionInspector {
    /// Create a repetition inspector. `max_repetitions == 0` disables blocking.
    pub fn new(max_repetitions: usize) -> Self {
        Self {
            max_repetitions,
            last_signature: None,
            consecutive_count: 0,
        }
    }

    /// Build a canonical `(normalized_tool_name, canonical_json_args)` signature.
    pub fn signature(tool_name: &str, tool_args: &serde_json::Value) -> (String, String) {
        let canonical = canonicalize_json_for_tool_signature(tool_args);
        let args_json = serde_json::to_string(&canonical).unwrap_or_else(|_| "{}".to_string());
        (tool_name.trim().to_ascii_lowercase(), args_json)
    }

    /// Record a tool call and decide whether it should be allowed or interrupted.
    pub fn inspect(
        &mut self,
        tool_name: &str,
        tool_args: &serde_json::Value,
    ) -> RepetitionVerdict {
        if self.max_repetitions == 0 {
            return RepetitionVerdict::Allow;
        }

        let sig = Self::signature(tool_name, tool_args);
        if self.last_signature.as_ref() == Some(&sig) {
            self.consecutive_count += 1;
        } else {
            self.last_signature = Some(sig);
            self.consecutive_count = 1;
        }

        if self.consecutive_count >= self.max_repetitions {
            let count = self.consecutive_count;
            RepetitionVerdict::Interrupt {
                consecutive_count: count,
                explanation: format!(
                    "Interrupted repetitive tool call '{tool_name}': identical arguments were \
                     invoked {count} consecutive times (limit: {}). Change your approach, inspect \
                     the previous output, or ask the user for clarification instead of repeating \
                     the same call.",
                    self.max_repetitions
                ),
            }
        } else {
            RepetitionVerdict::Allow
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn interrupts_on_third_consecutive_identical_call() {
        let mut inspector = RepetitionInspector::default();
        let args = json!({"command": "git status"});

        assert_eq!(inspector.inspect("shell", &args), RepetitionVerdict::Allow);
        assert_eq!(inspector.inspect("shell", &args), RepetitionVerdict::Allow);
        let third = inspector.inspect("shell", &args);
        assert!(matches!(
            third,
            RepetitionVerdict::Interrupt {
                consecutive_count: 3,
                ..
            }
        ));
    }

    #[test]
    fn canonicalizes_json_key_order_and_tool_case() {
        let mut inspector = RepetitionInspector::new(3);
        assert_eq!(
            inspector.inspect("File_Read", &json!({"a": 1, "b": 2})),
            RepetitionVerdict::Allow
        );
        assert_eq!(
            inspector.inspect("file_read", &json!({"b": 2, "a": 1})),
            RepetitionVerdict::Allow
        );
        assert!(matches!(
            inspector.inspect("FILE_READ", &json!({"a": 1, "b": 2})),
            RepetitionVerdict::Interrupt {
                consecutive_count: 3,
                ..
            }
        ));
    }

    #[test]
    fn resets_streak_when_call_changes() {
        let mut inspector = RepetitionInspector::new(3);
        let args_a = json!({"path": "a.rs"});
        let args_b = json!({"path": "b.rs"});

        assert_eq!(inspector.inspect("file_read", &args_a), RepetitionVerdict::Allow);
        assert_eq!(inspector.inspect("file_read", &args_a), RepetitionVerdict::Allow);
        assert_eq!(inspector.inspect("file_read", &args_b), RepetitionVerdict::Allow);
        assert_eq!(inspector.inspect("file_read", &args_a), RepetitionVerdict::Allow);
    }
}
