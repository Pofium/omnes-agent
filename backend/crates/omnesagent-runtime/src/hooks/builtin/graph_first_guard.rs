//! `graph-first` advisory guard (opt-in builtin hook).
//!
//! Until the model has consulted one of `research_tools` this session, the
//! guard nudges it — cancelling the tool call with guidance — before the first
//! `mutation_tools` calls, up to `max_nudges` times. It is advisory: once the
//! budget is spent the call proceeds, unless `strict` is set (fail-closed).
//! Per-session state is reset on every session (re)start, including `Compact`.

use async_trait::async_trait;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use crate::hooks::traits::{HookHandler, HookResult, SessionStartReason};
use omnesagent_config::schema::GraphFirstGuardConfig;

/// Case-insensitive membership test over a configured tool-name list.
fn matches_tool(list: &[String], name: &str) -> bool {
    list.iter().any(|candidate| candidate.eq_ignore_ascii_case(name))
}

/// Advisory "consult the knowledge graph first" guard.
pub struct GraphFirstGuardHook {
    config: GraphFirstGuardConfig,
    research_seen: AtomicBool,
    nudges: AtomicU32,
}

impl GraphFirstGuardHook {
    pub fn new(config: GraphFirstGuardConfig) -> Self {
        Self {
            config,
            research_seen: AtomicBool::new(false),
            nudges: AtomicU32::new(0),
        }
    }

    fn is_research(&self, name: &str) -> bool {
        matches_tool(&self.config.research_tools, name)
    }

    fn is_mutation(&self, name: &str) -> bool {
        matches_tool(&self.config.mutation_tools, name)
    }

    fn nudge_message(&self, tool: &str) -> String {
        format!(
            "Graph-first guard: before mutating with `{tool}`, consult the knowledge graph first \
             (e.g. one of: {}). Re-issue the call once you have grounded the change.",
            self.config.research_tools.join(", ")
        )
    }
}

#[async_trait]
impl HookHandler for GraphFirstGuardHook {
    fn name(&self) -> &str {
        "graph-first-guard"
    }

    fn priority(&self) -> i32 {
        10
    }

    async fn on_session_start_with_reason(
        &self,
        _session_id: &str,
        _channel: &str,
        _reason: SessionStartReason,
    ) {
        // A fresh or post-compaction session starts with a clean nudge budget.
        self.research_seen.store(false, Ordering::SeqCst);
        self.nudges.store(0, Ordering::SeqCst);
    }

    async fn before_tool_call(&self, name: String, args: Value) -> HookResult<(String, Value)> {
        // Consulting the graph satisfies the guard for the rest of the session.
        if self.is_research(&name) {
            self.research_seen.store(true, Ordering::SeqCst);
            return HookResult::Continue((name, args));
        }
        if self.research_seen.load(Ordering::SeqCst) || !self.is_mutation(&name) {
            return HookResult::Continue((name, args));
        }

        let used = self
            .nudges
            .fetch_add(1, Ordering::SeqCst)
            .saturating_add(1);
        let uncapped = self.config.max_nudges == 0;
        if uncapped || used <= self.config.max_nudges {
            ::omnesagent_log::record!(
                INFO,
                ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Note)
                    .with_attrs(::serde_json::json!({
                        "hook": "graph-first-guard",
                        "tool": name,
                        "nudge": used,
                        "max_nudges": self.config.max_nudges,
                    })),
                "graph-first guard nudged a mutation before research"
            );
            return HookResult::Cancel(self.nudge_message(&name));
        }

        if self.config.strict {
            ::omnesagent_log::record!(
                WARN,
                ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Cancel)
                    .with_outcome(::omnesagent_log::EventOutcome::Failure)
                    .with_attrs(::serde_json::json!({
                        "hook": "graph-first-guard",
                        "tool": name,
                        "max_nudges": self.config.max_nudges,
                        "strict": true,
                    })),
                "graph-first guard blocked a mutation before research (strict)"
            );
            return HookResult::Cancel(self.nudge_message(&name));
        }

        HookResult::Continue((name, args))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hook(max_nudges: u32, strict: bool) -> GraphFirstGuardHook {
        GraphFirstGuardHook::new(GraphFirstGuardConfig {
            enabled: true,
            max_nudges,
            strict,
            ..Default::default()
        })
    }

    #[tokio::test]
    async fn mutation_before_research_is_nudged_with_guidance() {
        let hook = hook(5, false);
        match hook
            .before_tool_call("file_write".into(), Value::Null)
            .await
        {
            HookResult::Cancel(reason) => assert!(reason.contains("Graph-first guard")),
            HookResult::Continue(_) => panic!("mutation before research must be nudged"),
        }
    }

    #[tokio::test]
    async fn non_mutation_tools_pass_through() {
        let hook = hook(5, false);
        assert!(
            !hook
                .before_tool_call("file_read".into(), Value::Null)
                .await
                .is_cancel()
        );
    }

    #[tokio::test]
    async fn research_tool_satisfies_the_guard_for_later_calls() {
        let hook = hook(5, false);
        assert!(
            !hook
                .before_tool_call("ob2h_graph_search".into(), Value::Null)
                .await
                .is_cancel()
        );
        assert!(
            !hook
                .before_tool_call("file_write".into(), Value::Null)
                .await
                .is_cancel(),
            "after research the mutation must proceed"
        );
    }

    #[tokio::test]
    async fn advisory_cap_spends_and_then_allows_the_mutation() {
        let hook = hook(2, false);
        assert!(hook.before_tool_call("file_write".into(), Value::Null).await.is_cancel());
        assert!(hook.before_tool_call("file_write".into(), Value::Null).await.is_cancel());
        assert!(
            !hook
                .before_tool_call("file_write".into(), Value::Null)
                .await
                .is_cancel(),
            "after the cap is spent an advisory guard lets the call through"
        );
    }

    #[tokio::test]
    async fn strict_mode_keeps_blocking_after_the_cap() {
        let hook = hook(1, true);
        assert!(hook.before_tool_call("file_write".into(), Value::Null).await.is_cancel());
        assert!(
            hook.before_tool_call("file_write".into(), Value::Null)
                .await
                .is_cancel(),
            "strict mode is fail-closed once the cap is spent"
        );
    }

    #[tokio::test]
    async fn session_start_resets_the_nudge_budget() {
        let hook = hook(1, false);
        assert!(hook.before_tool_call("file_write".into(), Value::Null).await.is_cancel());
        hook.on_session_start_with_reason("s1", "rpc", SessionStartReason::Compact)
            .await;
        assert!(
            hook.before_tool_call("file_write".into(), Value::Null)
                .await
                .is_cancel(),
            "a compact restart resets the budget and nudges again"
        );
    }
}
