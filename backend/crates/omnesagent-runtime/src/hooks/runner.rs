use std::time::Duration;

use futures_util::{FutureExt, future::join_all};
use serde_json::Value;
use std::panic::AssertUnwindSafe;

use omnesagent_api::channel::ChannelMessage;
use omnesagent_api::model_provider::{ChatMessage, ChatResponse};
use omnesagent_api::tool::ToolResult;

use super::traits::{HookAction, HookHandler, HookResult, SessionStartReason};

/// Per-hook advisory timeout. A modifying hook that exceeds this budget is
/// skipped (fail-open, the previous value is preserved), matching the panic
/// recovery semantics below. [`HookResult::Cancel`] remains fail-closed.
const HOOK_TIMEOUT: Duration = Duration::from_secs(2);

/// Run a hook future under a panic guard and [`HOOK_TIMEOUT`]. Returns `None`
/// when the hook panicked or overran its budget so the caller keeps the
/// previous value; otherwise the hook's own output is returned verbatim.
async fn guarded<T, F>(hook_name: &str, event: &str, fut: F) -> Option<T>
where
    F: std::future::Future<Output = T>,
{
    match tokio::time::timeout(HOOK_TIMEOUT, AssertUnwindSafe(fut).catch_unwind()).await {
        Ok(Ok(value)) => Some(value),
        Ok(Err(_)) => {
            ::omnesagent_log::record!(
                ERROR,
                ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Fail)
                    .with_outcome(::omnesagent_log::EventOutcome::Failure)
                    .with_attrs(::serde_json::json!({"hook": hook_name, "event": event})),
                "hook panicked; continuing with previous value"
            );
            None
        }
        Err(_) => {
            ::omnesagent_log::record!(
                WARN,
                ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Fail)
                    .with_outcome(::omnesagent_log::EventOutcome::Failure)
                    .with_attrs(
                        ::serde_json::json!({"hook": hook_name, "event": event, "timeout": true})
                    ),
                "hook exceeded its timeout; continuing with previous value"
            );
            None
        }
    }
}

pub struct HookRunner {
    handlers: Vec<Box<dyn HookHandler>>,
}

impl Default for HookRunner {
    fn default() -> Self {
        Self::new()
    }
}

impl HookRunner {
    /// Create an empty runner with no handlers.
    pub fn new() -> Self {
        Self {
            handlers: Vec::new(),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.handlers.is_empty()
    }

    pub fn from_config(hooks: &omnesagent_config::schema::HooksConfig) -> Self {
        let mut runner = Self::new();
        if hooks.builtin.command_logger {
            runner.register(Box::new(super::builtin::CommandLoggerHook::new()));
        }
        if hooks.builtin.webhook_audit.enabled {
            match super::builtin::WebhookAuditHook::new(hooks.builtin.webhook_audit.clone()) {
                Ok(hook) => runner.register(Box::new(hook)),
                Err(error) => {
                    ::omnesagent_log::record!(
                        ERROR,
                        ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Fail)
                            .with_outcome(::omnesagent_log::EventOutcome::Failure)
                            .with_attrs(::serde_json::json!({
                                "hook": "webhook-audit",
                                "error": error,
                            })),
                        "webhook-audit hook configuration is invalid; hook disabled"
                    );
                }
            }
        }
        if hooks.builtin.graph_first_guard.enabled {
            runner.register(Box::new(super::builtin::GraphFirstGuardHook::new(
                hooks.builtin.graph_first_guard.clone(),
            )));
        }
        if hooks.builtin.shadow_checkpoint.enabled {
            runner.register(Box::new(super::builtin::ShadowCheckpointHook::new(
                hooks.builtin.shadow_checkpoint.clone(),
            )));
        }
        runner
    }

    /// Register a handler and re-sort by descending priority.
    pub fn register(&mut self, handler: Box<dyn HookHandler>) {
        self.handlers.push(handler);
        self.handlers
            .sort_by_key(|h| std::cmp::Reverse(h.priority()));
    }

    // ---------------------------------------------------------------
    // Void dispatchers (parallel, fire-and-forget)
    // ---------------------------------------------------------------

    pub async fn fire_gateway_start(&self, host: &str, port: u16) {
        let futs: Vec<_> = self
            .handlers
            .iter()
            .map(|h| h.on_gateway_start(host, port))
            .collect();
        join_all(futs).await;
    }

    pub async fn fire_gateway_stop(&self) {
        let futs: Vec<_> = self.handlers.iter().map(|h| h.on_gateway_stop()).collect();
        join_all(futs).await;
    }

    pub async fn fire_session_start(&self, session_id: &str, channel: &str) {
        self.fire_session_start_with_reason(session_id, channel, SessionStartReason::Startup)
            .await;
    }

    /// Session start carrying the reason it (re)started, so per-session
    /// advisory state (e.g. a nudge budget) can be reset on `Compact`.
    pub async fn fire_session_start_with_reason(
        &self,
        session_id: &str,
        channel: &str,
        reason: SessionStartReason,
    ) {
        let futs: Vec<_> = self
            .handlers
            .iter()
            .map(|h| h.on_session_start_with_reason(session_id, channel, reason))
            .collect();
        join_all(futs).await;
    }

    pub async fn fire_session_end(&self, session_id: &str, channel: &str) {
        let futs: Vec<_> = self
            .handlers
            .iter()
            .map(|h| h.on_session_end(session_id, channel))
            .collect();
        join_all(futs).await;
    }

    pub async fn fire_llm_input(&self, messages: &[ChatMessage], model: &str) {
        let futs: Vec<_> = self
            .handlers
            .iter()
            .map(|h| h.on_llm_input(messages, model))
            .collect();
        join_all(futs).await;
    }

    pub async fn fire_llm_output(&self, response: &ChatResponse) {
        let futs: Vec<_> = self
            .handlers
            .iter()
            .map(|h| h.on_llm_output(response))
            .collect();
        join_all(futs).await;
    }

    pub async fn fire_after_tool_call(&self, tool: &str, result: &ToolResult, duration: Duration) {
        let futs: Vec<_> = self
            .handlers
            .iter()
            .map(|h| h.on_after_tool_call(tool, result, duration))
            .collect();
        join_all(futs).await;
    }

    pub async fn fire_message_sent(&self, channel: &str, recipient: &str, content: &str) {
        let futs: Vec<_> = self
            .handlers
            .iter()
            .map(|h| h.on_message_sent(channel, recipient, content))
            .collect();
        join_all(futs).await;
    }

    pub async fn fire_heartbeat_tick(&self) {
        let futs: Vec<_> = self
            .handlers
            .iter()
            .map(|h| h.on_heartbeat_tick())
            .collect();
        join_all(futs).await;
    }

    // ---------------------------------------------------------------
    // Modifying dispatchers (sequential by priority, short-circuit on Cancel)
    // ---------------------------------------------------------------

    pub async fn run_before_model_resolve(
        &self,
        mut model_provider: String,
        mut model: String,
    ) -> HookResult<(String, String)> {
        for h in &self.handlers {
            let hook_name = h.name();
            match guarded(
                hook_name,
                "before_model_resolve",
                h.before_model_resolve(model_provider.clone(), model.clone()),
            )
            .await
            {
                Some(HookResult::Continue((p, m))) => {
                    model_provider = p;
                    model = m;
                }
                Some(HookResult::Cancel(reason)) => {
                    ::omnesagent_log::record!(INFO, ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Note).with_attrs(::serde_json::json!({"hook": hook_name, "reason": reason.to_string()})), "before_model_resolve cancelled by hook");
                    return HookResult::Cancel(reason);
                }
                None => {}
            }
        }
        HookResult::Continue((model_provider, model))
    }

    pub async fn run_before_prompt_build(&self, mut prompt: String) -> HookResult<String> {
        for h in &self.handlers {
            let hook_name = h.name();
            match guarded(hook_name, "before_prompt_build", h.before_prompt_build(prompt.clone()))
                .await
            {
                Some(HookResult::Continue(p)) => prompt = p,
                Some(HookResult::Cancel(reason)) => {
                    ::omnesagent_log::record!(INFO, ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Note).with_attrs(::serde_json::json!({"hook": hook_name, "reason": reason.to_string()})), "before_prompt_build cancelled by hook");
                    return HookResult::Cancel(reason);
                }
                None => {}
            }
        }
        HookResult::Continue(prompt)
    }

    /// Modifying dispatcher: narrow the tool set offered to the model. Returns
    /// the (possibly narrowed) allowlist, or `Cancel` to abort the turn.
    pub async fn run_before_tool_selection(
        &self,
        mut available: Vec<String>,
    ) -> HookResult<Vec<String>> {
        for h in &self.handlers {
            let hook_name = h.name();
            match guarded(
                hook_name,
                "before_tool_selection",
                h.before_tool_selection(available.clone()),
            )
            .await
            {
                Some(HookResult::Continue(a)) => available = a,
                Some(HookResult::Cancel(reason)) => {
                    ::omnesagent_log::record!(INFO, ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Note).with_attrs(::serde_json::json!({"hook": hook_name, "reason": reason.to_string()})), "before_tool_selection cancelled by hook");
                    return HookResult::Cancel(reason);
                }
                None => {}
            }
        }
        HookResult::Continue(available)
    }

    pub async fn run_before_llm_call(
        &self,
        messages: &mut Vec<ChatMessage>,
        model: &mut String,
    ) -> HookResult<()> {
        for h in &self.handlers {
            let hook_name = h.name();
            let mut candidate_messages = messages.clone();
            let mut candidate_model = model.clone();
            match guarded(
                hook_name,
                "before_llm_call",
                h.before_llm_call(&mut candidate_messages, &mut candidate_model),
            )
            .await
            {
                Some(HookResult::Continue(())) => {
                    *messages = candidate_messages;
                    *model = candidate_model;
                }
                Some(HookResult::Cancel(reason)) => {
                    ::omnesagent_log::record!(INFO, ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Note).with_attrs(::serde_json::json!({"hook": hook_name, "reason": reason.to_string()})), "before_llm_call cancelled by hook");
                    return HookResult::Cancel(reason);
                }
                None => {}
            }
        }
        HookResult::Continue(())
    }

    pub async fn run_before_tool_call(
        &self,
        mut name: String,
        mut args: Value,
    ) -> HookResult<(String, Value)> {
        for h in &self.handlers {
            let hook_name = h.name();
            match guarded(
                hook_name,
                "before_tool_call",
                h.before_tool_call(name.clone(), args.clone()),
            )
            .await
            {
                Some(HookResult::Continue((n, a))) => {
                    name = n;
                    args = a;
                }
                Some(HookResult::Cancel(reason)) => {
                    ::omnesagent_log::record!(INFO, ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Note).with_attrs(::serde_json::json!({"hook": hook_name, "reason": reason.to_string()})), "before_tool_call cancelled by hook");
                    return HookResult::Cancel(reason);
                }
                None => {}
            }
        }
        HookResult::Continue((name, args))
    }

    /// Modifying dispatcher: post-tool output replacement. Handlers run in
    /// priority order; each may keep the current output or replace it for the
    /// next handler and the caller. Panics and timeouts are advisory and
    /// skipped. Returns `Keep` when no handler changed the output.
    pub async fn run_after_tool_output(&self, tool: &str, output: &str) -> HookAction {
        let mut current = output.to_string();
        let mut replaced = false;
        for h in &self.handlers {
            let hook_name = h.name();
            match guarded(
                hook_name,
                "after_tool_call_output",
                h.after_tool_call_output(tool, &current),
            )
            .await
            {
                Some(HookAction::ReplaceOutput(next)) => {
                    current = next;
                    replaced = true;
                }
                Some(HookAction::Keep) | None => {}
            }
        }
        if replaced {
            HookAction::ReplaceOutput(current)
        } else {
            HookAction::Keep
        }
    }

    pub async fn run_on_message_received(
        &self,
        mut message: ChannelMessage,
    ) -> HookResult<ChannelMessage> {
        for h in &self.handlers {
            let hook_name = h.name();
            match guarded(
                hook_name,
                "on_message_received",
                h.on_message_received(message.clone()),
            )
            .await
            {
                Some(HookResult::Continue(m)) => message = m,
                Some(HookResult::Cancel(reason)) => {
                    ::omnesagent_log::record!(INFO, ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Note).with_attrs(::serde_json::json!({"hook": hook_name, "reason": reason.to_string()})), "on_message_received cancelled by hook");
                    return HookResult::Cancel(reason);
                }
                None => {}
            }
        }
        HookResult::Continue(message)
    }

    pub async fn run_on_message_sending(
        &self,
        mut channel: String,
        mut recipient: String,
        mut content: String,
    ) -> HookResult<(String, String, String)> {
        for h in &self.handlers {
            let hook_name = h.name();
            match guarded(
                hook_name,
                "on_message_sending",
                h.on_message_sending(channel.clone(), recipient.clone(), content.clone()),
            )
            .await
            {
                Some(HookResult::Continue((c, r, ct))) => {
                    channel = c;
                    recipient = r;
                    content = ct;
                }
                Some(HookResult::Cancel(reason)) => {
                    ::omnesagent_log::record!(INFO, ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Note).with_attrs(::serde_json::json!({"hook": hook_name, "reason": reason.to_string()})), "on_message_sending cancelled by hook");
                    return HookResult::Cancel(reason);
                }
                None => {}
            }
        }
        HookResult::Continue((channel, recipient, content))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A hook that records how many times void events fire.
    struct CountingHook {
        name: String,
        priority: i32,
        fire_count: Arc<AtomicU32>,
    }

    impl CountingHook {
        fn new(name: &str, priority: i32) -> (Self, Arc<AtomicU32>) {
            let count = Arc::new(AtomicU32::new(0));
            (
                Self {
                    name: name.to_string(),
                    priority,
                    fire_count: count.clone(),
                },
                count,
            )
        }
    }

    #[async_trait]
    impl HookHandler for CountingHook {
        fn name(&self) -> &str {
            &self.name
        }
        fn priority(&self) -> i32 {
            self.priority
        }
        async fn on_heartbeat_tick(&self) {
            self.fire_count.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// A modifying hook that uppercases the prompt.
    struct UppercasePromptHook {
        name: String,
        priority: i32,
    }

    #[async_trait]
    impl HookHandler for UppercasePromptHook {
        fn name(&self) -> &str {
            &self.name
        }
        fn priority(&self) -> i32 {
            self.priority
        }
        async fn before_prompt_build(&self, prompt: String) -> HookResult<String> {
            HookResult::Continue(prompt.to_uppercase())
        }
    }

    /// A modifying hook that cancels before_prompt_build.
    struct CancelPromptHook {
        name: String,
        priority: i32,
    }

    #[async_trait]
    impl HookHandler for CancelPromptHook {
        fn name(&self) -> &str {
            &self.name
        }
        fn priority(&self) -> i32 {
            self.priority
        }
        async fn before_prompt_build(&self, _prompt: String) -> HookResult<String> {
            HookResult::Cancel("blocked by policy".into())
        }
    }

    /// A modifying hook that appends a suffix to the prompt.
    struct SuffixPromptHook {
        name: String,
        priority: i32,
        suffix: String,
    }

    #[async_trait]
    impl HookHandler for SuffixPromptHook {
        fn name(&self) -> &str {
            &self.name
        }
        fn priority(&self) -> i32 {
            self.priority
        }
        async fn before_prompt_build(&self, prompt: String) -> HookResult<String> {
            HookResult::Continue(format!("{}{}", prompt, self.suffix))
        }
    }

    #[test]
    fn register_and_sort_by_priority() {
        let mut runner = HookRunner::new();
        let (low, _) = CountingHook::new("low", 1);
        let (high, _) = CountingHook::new("high", 10);
        let (mid, _) = CountingHook::new("mid", 5);

        runner.register(Box::new(low));
        runner.register(Box::new(high));
        runner.register(Box::new(mid));

        let names: Vec<&str> = runner.handlers.iter().map(|h| h.name()).collect();
        assert_eq!(names, vec!["high", "mid", "low"]);
    }

    #[tokio::test]
    async fn void_hooks_fire_all_handlers() {
        let mut runner = HookRunner::new();
        let (h1, c1) = CountingHook::new("hook_a", 0);
        let (h2, c2) = CountingHook::new("hook_b", 0);

        runner.register(Box::new(h1));
        runner.register(Box::new(h2));

        runner.fire_heartbeat_tick().await;

        assert_eq!(c1.load(Ordering::SeqCst), 1);
        assert_eq!(c2.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn modifying_hook_can_cancel() {
        let mut runner = HookRunner::new();
        runner.register(Box::new(CancelPromptHook {
            name: "blocker".into(),
            priority: 10,
        }));
        runner.register(Box::new(UppercasePromptHook {
            name: "upper".into(),
            priority: 0,
        }));

        let result = runner.run_before_prompt_build("hello".into()).await;
        assert!(result.is_cancel());
    }

    #[tokio::test]
    async fn modifying_hook_pipelines_data() {
        let mut runner = HookRunner::new();

        // Priority 10 runs first: uppercases
        runner.register(Box::new(UppercasePromptHook {
            name: "upper".into(),
            priority: 10,
        }));
        // Priority 0 runs second: appends suffix
        runner.register(Box::new(SuffixPromptHook {
            name: "suffix".into(),
            priority: 0,
            suffix: "_done".into(),
        }));

        match runner.run_before_prompt_build("hello".into()).await {
            HookResult::Continue(result) => assert_eq!(result, "HELLO_done"),
            HookResult::Cancel(_) => panic!("should not cancel"),
        }
    }

    /// A hook that panics on a configurable method. Records nothing; its
    /// only role is to exercise the `catch_unwind` branch in the runner.
    struct PanickingHook {
        name: String,
        priority: i32,
    }

    #[async_trait]
    impl HookHandler for PanickingHook {
        fn name(&self) -> &str {
            &self.name
        }
        fn priority(&self) -> i32 {
            self.priority
        }

        async fn before_model_resolve(
            &self,
            _model_provider: String,
            _model: String,
        ) -> HookResult<(String, String)> {
            panic!("simulated before_model_resolve panic");
        }

        async fn before_tool_call(
            &self,
            _name: String,
            _args: Value,
        ) -> HookResult<(String, Value)> {
            panic!("simulated before_tool_call panic");
        }

        async fn before_llm_call(
            &self,
            _messages: &mut Vec<ChatMessage>,
            _model: &mut String,
        ) -> HookResult<()> {
            panic!("simulated before_llm_call panic");
        }

        async fn on_message_received(
            &self,
            _message: ChannelMessage,
        ) -> HookResult<ChannelMessage> {
            panic!("simulated on_message_received panic");
        }
    }

    /// A hook that cancels the run on a configurable method.
    struct CancelNonPromptHook {
        name: String,
        priority: i32,
    }

    #[async_trait]
    impl HookHandler for CancelNonPromptHook {
        fn name(&self) -> &str {
            &self.name
        }
        fn priority(&self) -> i32 {
            self.priority
        }

        async fn before_llm_call(
            &self,
            _messages: &mut Vec<ChatMessage>,
            _model: &mut String,
        ) -> HookResult<()> {
            HookResult::Cancel("blocked by non-prompt cancel hook".into())
        }

        async fn on_message_received(
            &self,
            _message: ChannelMessage,
        ) -> HookResult<ChannelMessage> {
            HookResult::Cancel("blocked by non-prompt cancel hook".into())
        }
    }

    #[tokio::test]
    async fn panicking_before_model_resolve_does_not_break_subsequent_handler() {
        let mut runner = HookRunner::new();
        // Higher priority panics first; lower priority must still run.
        runner.register(Box::new(PanickingHook {
            name: "panicker".into(),
            priority: 10,
        }));
        runner.register(Box::new(UppercasePromptHook {
            name: "upper".into(),
            priority: 0,
        }));

        struct ModelConstHook {
            name: String,
            priority: i32,
        }
        #[async_trait]
        impl HookHandler for ModelConstHook {
            fn name(&self) -> &str {
                &self.name
            }
            fn priority(&self) -> i32 {
                self.priority
            }
            async fn before_model_resolve(
                &self,
                _provider: String,
                _model: String,
            ) -> HookResult<(String, String)> {
                HookResult::Continue(("const_provider".into(), "const_model".into()))
            }
        }

        runner.register(Box::new(ModelConstHook {
            name: "const".into(),
            priority: 0,
        }));

        let result = runner
            .run_before_model_resolve("openai".into(), "gpt-4o".into())
            .await;
        // The panicker panics (catch_unwind recovers), the const hook runs
        // and overrides the values. Final tuple is the const values.
        match result {
            HookResult::Continue((p, m)) => {
                assert_eq!(p, "const_provider");
                assert_eq!(m, "const_model");
            }
            HookResult::Cancel(_) => panic!("panicking hook must not cancel"),
        }
    }

    #[tokio::test]
    async fn panicking_before_tool_call_does_not_break_subsequent_handler() {
        let mut runner = HookRunner::new();
        runner.register(Box::new(PanickingHook {
            name: "panicker".into(),
            priority: 10,
        }));

        // A modifying hook that renames the tool call so we can verify it
        // ran after the panicker.
        struct RenameToolHook {
            name: String,
            priority: i32,
        }
        #[async_trait]
        impl HookHandler for RenameToolHook {
            fn name(&self) -> &str {
                &self.name
            }
            fn priority(&self) -> i32 {
                self.priority
            }
            async fn before_tool_call(
                &self,
                name: String,
                _args: Value,
            ) -> HookResult<(String, Value)> {
                HookResult::Continue((format!("{name}_renamed"), Value::Null))
            }
        }

        runner.register(Box::new(RenameToolHook {
            name: "renamer".into(),
            priority: 0,
        }));

        let result = runner
            .run_before_tool_call("shell".into(), Value::Null)
            .await;
        match result {
            HookResult::Continue((name, _)) => {
                assert_eq!(
                    name, "shell_renamed",
                    "hook after panicker must run and apply its modification"
                );
            }
            HookResult::Cancel(_) => panic!("panicking hook must not cancel"),
        }
    }

    #[tokio::test]
    async fn cancelling_before_llm_call_short_circuits_remaining_handlers() {
        let mut runner = HookRunner::new();
        // CancelNonPromptHook overrides before_llm_call to return Cancel.
        runner.register(Box::new(CancelNonPromptHook {
            name: "blocker".into(),
            priority: 10,
        }));

        // A second hook that overrides before_llm_call; we count its calls
        // to verify it did NOT run after the canceller.
        struct LlmCallCounterHook {
            name: String,
            priority: i32,
            count: Arc<AtomicU32>,
        }
        #[async_trait]
        impl HookHandler for LlmCallCounterHook {
            fn name(&self) -> &str {
                &self.name
            }
            fn priority(&self) -> i32 {
                self.priority
            }
            async fn before_llm_call(
                &self,
                _messages: &mut Vec<ChatMessage>,
                _model: &mut String,
            ) -> HookResult<()> {
                self.count.fetch_add(1, Ordering::SeqCst);
                HookResult::Continue(())
            }
        }

        let count = Arc::new(AtomicU32::new(0));
        runner.register(Box::new(LlmCallCounterHook {
            name: "counter".into(),
            priority: 0,
            count: Arc::clone(&count),
        }));

        let mut messages = vec![ChatMessage {
            role: "user".into(),
            content: "hi".into(),
        }];
        let mut model = "gpt-4o".into();
        let result = runner.run_before_llm_call(&mut messages, &mut model).await;

        assert!(
            result.is_cancel(),
            "canceller must short-circuit the run with HookResult::Cancel"
        );
        assert_eq!(
            count.load(Ordering::SeqCst),
            0,
            "hooks after the canceller must NOT run"
        );
    }

    #[tokio::test]
    async fn panicking_before_llm_call_discards_partial_mutations() {
        struct MutateThenPanicHook;

        #[async_trait]
        impl HookHandler for MutateThenPanicHook {
            fn name(&self) -> &str {
                "mutate-then-panic"
            }

            async fn before_llm_call(
                &self,
                messages: &mut Vec<ChatMessage>,
                model: &mut String,
            ) -> HookResult<()> {
                messages[0].content = "partial mutation".into();
                *model = "partial-model".into();
                panic!("hook panic after mutation");
            }
        }

        let mut runner = HookRunner::new();
        runner.register(Box::new(MutateThenPanicHook));
        let mut messages = vec![ChatMessage {
            role: "user".into(),
            content: "original request".into(),
        }];
        let mut model = "original-model".into();

        let result = runner.run_before_llm_call(&mut messages, &mut model).await;

        assert!(matches!(result, HookResult::Continue(())));
        assert_eq!(messages[0].content, "original request");
        assert_eq!(model, "original-model");
    }

    #[tokio::test]
    async fn cancelling_on_message_received_short_circuits_remaining_handlers() {
        // Same contract verified on a non-modifying-family hook to pin
        // consistent cancellation behavior across hook families.
        struct CancelMessageHook {
            name: String,
            priority: i32,
        }
        #[async_trait]
        impl HookHandler for CancelMessageHook {
            fn name(&self) -> &str {
                &self.name
            }
            fn priority(&self) -> i32 {
                self.priority
            }
            async fn on_message_received(
                &self,
                _message: ChannelMessage,
            ) -> HookResult<ChannelMessage> {
                HookResult::Cancel("blocked by on_message_received cancel".into())
            }
        }

        let mut runner = HookRunner::new();
        runner.register(Box::new(CancelMessageHook {
            name: "blocker".into(),
            priority: 10,
        }));

        // A no-op subsequent handler counted to confirm short-circuit.
        struct PassThroughMessageHook {
            name: String,
            priority: i32,
            count: Arc<AtomicU32>,
        }
        #[async_trait]
        impl HookHandler for PassThroughMessageHook {
            fn name(&self) -> &str {
                &self.name
            }
            fn priority(&self) -> i32 {
                self.priority
            }
            async fn on_message_received(
                &self,
                message: ChannelMessage,
            ) -> HookResult<ChannelMessage> {
                self.count.fetch_add(1, Ordering::SeqCst);
                HookResult::Continue(message)
            }
        }

        let count = Arc::new(AtomicU32::new(0));
        runner.register(Box::new(PassThroughMessageHook {
            name: "passthrough".into(),
            priority: 0,
            count: Arc::clone(&count),
        }));

        let result = runner
            .run_on_message_received(ChannelMessage::default())
            .await;

        assert!(
            result.is_cancel(),
            "on_message_received canceller must short-circuit"
        );
        assert_eq!(
            count.load(Ordering::SeqCst),
            0,
            "pass-through hook after the canceller must NOT run"
        );
    }

    // ── from_config and lifecycle tests ──────────────────────────

    struct SessionCountingHook {
        name: String,
        start_count: Arc<AtomicU32>,
        end_count: Arc<AtomicU32>,
    }

    impl SessionCountingHook {
        fn new(name: &str) -> (Self, Arc<AtomicU32>, Arc<AtomicU32>) {
            let start = Arc::new(AtomicU32::new(0));
            let end = Arc::new(AtomicU32::new(0));
            (
                Self {
                    name: name.to_string(),
                    start_count: start.clone(),
                    end_count: end.clone(),
                },
                start,
                end,
            )
        }
    }

    #[async_trait]
    impl HookHandler for SessionCountingHook {
        fn name(&self) -> &str {
            &self.name
        }
        fn priority(&self) -> i32 {
            0
        }
        async fn on_session_start(&self, _session_id: &str, _channel: &str) {
            self.start_count.fetch_add(1, Ordering::SeqCst);
        }
        async fn on_session_end(&self, _session_id: &str, _channel: &str) {
            self.end_count.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn from_config_disabled_builtins_produces_empty_runner() {
        let config = omnesagent_config::schema::HooksConfig {
            enabled: true,
            builtin: omnesagent_config::schema::BuiltinHooksConfig {
                command_logger: false,
                webhook_audit: omnesagent_config::schema::WebhookAuditConfig::default(),
                ..Default::default()
            },
        };
        let runner = HookRunner::from_config(&config);
        assert!(
            runner.handlers.is_empty(),
            "no builtins enabled → runner must be empty"
        );
    }

    #[test]
    fn from_config_registers_command_logger_when_enabled() {
        let config = omnesagent_config::schema::HooksConfig {
            enabled: true,
            builtin: omnesagent_config::schema::BuiltinHooksConfig {
                command_logger: true,
                webhook_audit: omnesagent_config::schema::WebhookAuditConfig::default(),
                ..Default::default()
            },
        };
        let runner = HookRunner::from_config(&config);
        let names: Vec<&str> = runner.handlers.iter().map(|h| h.name()).collect();
        assert!(
            names.contains(&"command-logger"),
            "command-logger enabled → must be registered; got {names:?}"
        );
    }

    #[test]
    fn from_config_skips_invalid_webhook_and_keeps_valid_builtins() {
        let config = omnesagent_config::schema::HooksConfig {
            enabled: true,
            builtin: omnesagent_config::schema::BuiltinHooksConfig {
                command_logger: true,
                webhook_audit: omnesagent_config::schema::WebhookAuditConfig {
                    enabled: true,
                    url: "http://example.com/audit".to_string(),
                    ..Default::default()
                },
                ..Default::default()
            },
        };

        let runner = HookRunner::from_config(&config);
        let names: Vec<&str> = runner.handlers.iter().map(|h| h.name()).collect();

        assert_eq!(names, vec!["command-logger"]);
    }

    #[tokio::test]
    async fn session_lifecycle_events_reach_registered_handler() {
        let mut runner = HookRunner::new();
        let (hook, start_count, end_count) = SessionCountingHook::new("session-watcher");
        runner.register(Box::new(hook));

        runner.fire_session_start("sess-1", "rpc").await;
        assert_eq!(start_count.load(Ordering::SeqCst), 1);

        runner.fire_session_end("sess-1", "rpc").await;
        assert_eq!(end_count.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn empty_runner_lifecycle_events_are_noops() {
        let runner = HookRunner::new();
        // Must not panic when no handlers are registered.
        runner.fire_session_start("sess-1", "rpc").await;
        runner.fire_session_end("sess-1", "rpc").await;
    }

    // ── Extended hook-contract tests (I4.1/I4.2) ──────────────────

    #[tokio::test]
    async fn fire_session_start_with_reason_reaches_legacy_handler() {
        // Backward-compat: a handler that only implements the original
        // `on_session_start` must still be invoked for a `Compact` restart.
        let mut runner = HookRunner::new();
        let (hook, start_count, _end) = SessionCountingHook::new("legacy");
        runner.register(Box::new(hook));

        runner
            .fire_session_start_with_reason("sess-1", "rpc", SessionStartReason::Compact)
            .await;

        assert_eq!(
            start_count.load(Ordering::SeqCst),
            1,
            "legacy on_session_start must fire through the default reason adapter"
        );
    }

    /// A modifying hook that stalls past the advisory timeout.
    struct StallingHook {
        name: String,
        priority: i32,
    }

    #[async_trait]
    impl HookHandler for StallingHook {
        fn name(&self) -> &str {
            &self.name
        }
        fn priority(&self) -> i32 {
            self.priority
        }
        async fn before_prompt_build(&self, prompt: String) -> HookResult<String> {
            tokio::time::sleep(HOOK_TIMEOUT + Duration::from_millis(200)).await;
            HookResult::Continue(format!("{prompt}_stalled"))
        }
    }

    #[tokio::test(start_paused = true)]
    async fn stalling_modifying_hook_times_out_and_is_skipped() {
        let mut runner = HookRunner::new();
        runner.register(Box::new(StallingHook {
            name: "staller".into(),
            priority: 10,
        }));
        runner.register(Box::new(SuffixPromptHook {
            name: "suffix".into(),
            priority: 0,
            suffix: "_done".into(),
        }));

        let result = runner.run_before_prompt_build("hello".into()).await;
        match result {
            HookResult::Continue(p) => assert_eq!(
                p, "hello_done",
                "a timed-out hook must be skipped so the next hook still applies"
            ),
            HookResult::Cancel(_) => panic!("a timeout is advisory and must not cancel"),
        }
    }

    struct UpperOutputHook {
        name: String,
        priority: i32,
    }

    #[async_trait]
    impl HookHandler for UpperOutputHook {
        fn name(&self) -> &str {
            &self.name
        }
        fn priority(&self) -> i32 {
            self.priority
        }
        async fn after_tool_call_output(&self, _tool: &str, output: &str) -> HookAction {
            HookAction::ReplaceOutput(output.to_uppercase())
        }
    }

    struct KeepOutputHook {
        name: String,
    }

    #[async_trait]
    impl HookHandler for KeepOutputHook {
        fn name(&self) -> &str {
            &self.name
        }
        async fn after_tool_call_output(&self, _tool: &str, _output: &str) -> HookAction {
            HookAction::Keep
        }
    }

    #[tokio::test]
    async fn after_tool_output_defaults_to_keep_and_pipelines_replacements() {
        let empty = HookRunner::new();
        assert_eq!(
            empty.run_after_tool_output("shell", "raw").await,
            HookAction::Keep,
            "no handlers means the output is untouched"
        );

        let mut runner = HookRunner::new();
        runner.register(Box::new(KeepOutputHook {
            name: "keep".into(),
        }));
        runner.register(Box::new(UpperOutputHook {
            name: "upper".into(),
            priority: 0,
        }));

        match runner.run_after_tool_output("shell", "raw").await {
            HookAction::ReplaceOutput(out) => assert_eq!(out, "RAW"),
            HookAction::Keep => panic!("a replacing hook must surface ReplaceOutput"),
        }
    }

    struct NarrowSelectionHook {
        name: String,
    }

    #[async_trait]
    impl HookHandler for NarrowSelectionHook {
        fn name(&self) -> &str {
            &self.name
        }
        async fn before_tool_selection(
            &self,
            available: Vec<String>,
        ) -> HookResult<Vec<String>> {
            HookResult::Continue(
                available
                    .into_iter()
                    .filter(|name| name != "dangerous_tool")
                    .collect(),
            )
        }
    }

    #[tokio::test]
    async fn before_tool_selection_can_narrow_and_cancel() {
        let mut runner = HookRunner::new();
        runner.register(Box::new(NarrowSelectionHook {
            name: "narrow".into(),
        }));

        let available = vec!["file_read".to_string(), "dangerous_tool".to_string()];
        match runner.run_before_tool_selection(available).await {
            HookResult::Continue(narrowed) => assert_eq!(narrowed, vec!["file_read".to_string()]),
            HookResult::Cancel(_) => panic!("narrowing must not cancel"),
        }

        /// A selection hook that blocks the turn outright.
        struct CancelSelectionHook;
        #[async_trait]
        impl HookHandler for CancelSelectionHook {
            fn name(&self) -> &str {
                "cancel-selection"
            }
            async fn before_tool_selection(
                &self,
                _available: Vec<String>,
            ) -> HookResult<Vec<String>> {
                HookResult::Cancel("no tools allowed".into())
            }
        }

        let mut blocking = HookRunner::new();
        blocking.register(Box::new(CancelSelectionHook));
        assert!(blocking.run_before_tool_selection(Vec::new()).await.is_cancel());
    }
}
