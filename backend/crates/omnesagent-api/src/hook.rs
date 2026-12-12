use async_trait::async_trait;
use serde_json::Value;
use std::time::Duration;

use crate::channel::ChannelMessage;
use crate::model_provider::{ChatMessage, ChatResponse};
use crate::tool::ToolResult;

/// Result of a modifying hook — continue with (possibly modified) data, or cancel.
#[derive(Debug, Clone)]
pub enum HookResult<T> {
    Continue(T),
    Cancel(String),
}

impl<T> HookResult<T> {
    pub fn is_cancel(&self) -> bool {
        matches!(self, HookResult::Cancel(_))
    }
}

/// Why a session (re)started. `Startup` is a fresh session; `Compact` is a
/// restart that follows context compaction, where per-session advisory state
/// (e.g. a soft-nudge budget) must be reset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SessionStartReason {
    #[default]
    Startup,
    Compact,
}

/// Outcome of the post-tool modifying hook [`HookHandler::after_tool_call_output`].
///
/// This is additive on top of [`HookResult`]: a hook keeps the produced tool
/// output unchanged ([`HookAction::Keep`]) or replaces it before it enters
/// conversation history ([`HookAction::ReplaceOutput`]) — for example with a
/// compressed summary plus a content-cache pointer. The default is
/// [`HookAction::Keep`], so existing implementors are unaffected.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum HookAction {
    #[default]
    Keep,
    ReplaceOutput(String),
}

/// Trait for hook handlers. All methods have default no-op implementations.
/// Implement only the events you care about.
#[async_trait]
pub trait HookHandler: Send + Sync {
    fn name(&self) -> &str;
    fn priority(&self) -> i32 {
        0
    }

    // --- Void hooks (parallel, fire-and-forget) ---
    async fn on_gateway_start(&self, _host: &str, _port: u16) {}
    async fn on_gateway_stop(&self) {}
    async fn on_session_start(&self, _session_id: &str, _channel: &str) {}
    async fn on_session_end(&self, _session_id: &str, _channel: &str) {}
    async fn on_llm_input(&self, _messages: &[ChatMessage], _model: &str) {}
    async fn on_llm_output(&self, _response: &ChatResponse) {}
    async fn on_after_tool_call(&self, _tool: &str, _result: &ToolResult, _duration: Duration) {}
    async fn on_message_sent(&self, _channel: &str, _recipient: &str, _content: &str) {}
    async fn on_heartbeat_tick(&self) {}

    /// Void hook: session start carrying the reason it (re)started. The default
    /// implementation delegates to [`HookHandler::on_session_start`] so every
    /// existing implementor keeps working unchanged; new hooks that need to
    /// distinguish `Startup` from `Compact` override this instead.
    async fn on_session_start_with_reason(
        &self,
        session_id: &str,
        channel: &str,
        _reason: SessionStartReason,
    ) {
        self.on_session_start(session_id, channel).await;
    }

    // --- Modifying hooks (sequential by priority, can cancel) ---
    async fn before_model_resolve(
        &self,
        model_provider: String,
        model: String,
    ) -> HookResult<(String, String)> {
        HookResult::Continue((model_provider, model))
    }

    /// Modifying hook: narrow the tool set presented to the model before it
    /// selects a call. Receives the incoming allowlist and returns a possibly
    /// narrowed one; the default returns it unchanged.
    async fn before_tool_selection(&self, available: Vec<String>) -> HookResult<Vec<String>> {
        HookResult::Continue(available)
    }

    async fn before_prompt_build(&self, prompt: String) -> HookResult<String> {
        HookResult::Continue(prompt)
    }

    async fn before_llm_call(
        &self,
        _messages: &mut Vec<ChatMessage>,
        _model: &mut String,
    ) -> HookResult<()> {
        HookResult::Continue(())
    }

    async fn before_tool_call(&self, name: String, args: Value) -> HookResult<(String, Value)> {
        HookResult::Continue((name, args))
    }

    /// Modifying hook: runs after a tool produced output but before that output
    /// enters conversation history. A hook may replace the output (e.g. with a
    /// compressed form plus a content-cache pointer). The default keeps it
    /// unchanged, so existing implementors are unaffected.
    async fn after_tool_call_output(&self, _tool: &str, _output: &str) -> HookAction {
        HookAction::Keep
    }

    async fn on_message_received(&self, message: ChannelMessage) -> HookResult<ChannelMessage> {
        HookResult::Continue(message)
    }

    async fn on_message_sending(
        &self,
        channel: String,
        recipient: String,
        content: String,
    ) -> HookResult<(String, String, String)> {
        HookResult::Continue((channel, recipient, content))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestHook {
        name: String,
        priority: i32,
    }

    impl TestHook {
        fn new(name: &str, priority: i32) -> Self {
            Self {
                name: name.to_string(),
                priority,
            }
        }
    }

    #[async_trait]
    impl HookHandler for TestHook {
        fn name(&self) -> &str {
            &self.name
        }
        fn priority(&self) -> i32 {
            self.priority
        }
    }

    #[test]
    fn hook_result_is_cancel() {
        let ok: HookResult<String> = HookResult::Continue("hi".into());
        assert!(!ok.is_cancel());
        let cancel: HookResult<String> = HookResult::Cancel("blocked".into());
        assert!(cancel.is_cancel());
    }

    #[test]
    fn default_priority_is_zero() {
        struct MinimalHook;
        #[async_trait]
        impl HookHandler for MinimalHook {
            fn name(&self) -> &str {
                "minimal"
            }
        }
        assert_eq!(MinimalHook.priority(), 0);
    }

    #[tokio::test]
    async fn default_modifying_hooks_pass_through() {
        let hook = TestHook::new("test", 0);
        match hook
            .before_tool_call("shell".into(), serde_json::json!({"cmd": "ls"}))
            .await
        {
            HookResult::Continue((name, _args)) => assert_eq!(name, "shell"),
            HookResult::Cancel(_) => panic!("should not cancel"),
        }
    }

    #[tokio::test]
    async fn after_tool_call_output_defaults_to_keep() {
        let hook = TestHook::new("test", 0);
        assert_eq!(
            hook.after_tool_call_output("shell", "raw output").await,
            HookAction::Keep,
            "default post-tool modifier must not alter the output"
        );
    }

    #[tokio::test]
    async fn before_tool_selection_defaults_to_pass_through() {
        let hook = TestHook::new("test", 0);
        let tools = vec!["file_read".to_string(), "shell".to_string()];
        match hook.before_tool_selection(tools.clone()).await {
            HookResult::Continue(returned) => assert_eq!(returned, tools),
            HookResult::Cancel(_) => panic!("default must not cancel tool selection"),
        }
    }

    /// A hook that only implements the original `on_session_start` must still be
    /// invoked when the runner fires the reason-carrying variant. This pins the
    /// backward-compatibility contract of the extended hook surface.
    #[tokio::test]
    async fn session_start_with_reason_delegates_to_legacy_handler() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicU32, Ordering};

        struct LegacySessionHook {
            start_count: Arc<AtomicU32>,
        }

        #[async_trait]
        impl HookHandler for LegacySessionHook {
            fn name(&self) -> &str {
                "legacy"
            }
            async fn on_session_start(&self, _session_id: &str, _channel: &str) {
                self.start_count.fetch_add(1, Ordering::SeqCst);
            }
        }

        let count = Arc::new(AtomicU32::new(0));
        let hook = LegacySessionHook {
            start_count: Arc::clone(&count),
        };
        // Fired with a Compact reason, the default impl still reaches the
        // legacy `on_session_start` override.
        hook.on_session_start_with_reason("sess-1", "rpc", SessionStartReason::Compact)
            .await;
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }
}
