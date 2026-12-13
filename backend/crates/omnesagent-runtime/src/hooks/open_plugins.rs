//! Open Plugins declarative `hooks.json` loader and bounded `StopHook` guard
//! (Goose Ф-I10.2, Apache-2.0).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

/// Default cap on how many times a `StopHook` may block turn completion before
/// releasing control so the agent cannot be trapped in an infinite loop.
pub const DEFAULT_STOP_HOOK_BLOCK_CAP: usize = 3;

/// Top-level schema for an Open Plugins `hooks.json` manifest.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OpenPluginsHooksConfig {
    /// Map of event name (`PreToolUse`, `PostToolUse`, `Stop`, ...) to rule entries.
    #[serde(default)]
    pub hooks: HashMap<String, Vec<OpenPluginHookRule>>,
    /// Maximum consecutive `Stop` blocks permitted per turn.
    #[serde(default = "default_stop_hook_block_cap")]
    pub stop_hook_block_cap: usize,
}

fn default_stop_hook_block_cap() -> usize {
    DEFAULT_STOP_HOOK_BLOCK_CAP
}

/// One matcher rule inside `hooks.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenPluginHookRule {
    /// Optional tool-name substring or `*` wildcard matcher.
    #[serde(default)]
    pub matcher: Option<String>,
    /// Hook actions to execute when the matcher matches.
    #[serde(default)]
    pub hooks: Vec<OpenPluginHookAction>,
}

/// Executable hook action declaration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenPluginHookAction {
    #[serde(rename = "type")]
    pub kind: String,
    pub command: String,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
}

impl OpenPluginsHooksConfig {
    /// Load and parse a `hooks.json` file; returns `Ok(None)` if the file does
    /// not exist.
    pub fn load_optional(path: &Path) -> anyhow::Result<Option<Self>> {
        if !path.exists() {
            return Ok(None);
        }
        let raw = std::fs::read_to_string(path)?;
        let parsed: Self = serde_json::from_str(&raw)?;
        Ok(Some(parsed))
    }

    /// Return all hook actions matching `event` and optional `tool_name`.
    pub fn matching_actions(&self, event: &str, tool_name: Option<&str>) -> Vec<&OpenPluginHookAction> {
        let Some(rules) = self.hooks.get(event) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for rule in rules {
            let matched = match (&rule.matcher, tool_name) {
                (None, _) => true,
                (Some(m), _) if m == "*" || m.is_empty() => true,
                (Some(m), Some(tool)) => tool.contains(m.as_str()),
                (Some(_), None) => false,
            };
            if matched {
                out.extend(rule.hooks.iter());
            }
        }
        out
    }
}

/// Decision returned by [`StopHookGuard::try_block`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopBlockDecision {
    /// Turn completion is blocked; feed `reason` back to the model.
    Block { blocks_used: usize, reason: String },
    /// `stop_hook_block_cap` reached; allow the turn to finish.
    CapReached,
}

/// Bounded per-turn guard ensuring `StopHook` cannot block completion forever.
#[derive(Debug, Clone)]
pub struct StopHookGuard {
    block_cap: usize,
    blocks_used: usize,
}

impl StopHookGuard {
    pub fn new(block_cap: usize) -> Self {
        Self {
            block_cap,
            blocks_used: 0,
        }
    }

    pub fn try_block(&mut self, reason: impl Into<String>) -> StopBlockDecision {
        if self.blocks_used >= self.block_cap {
            return StopBlockDecision::CapReached;
        }
        self.blocks_used += 1;
        StopBlockDecision::Block {
            blocks_used: self.blocks_used,
            reason: reason.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_open_plugins_hooks_json_and_filters_by_matcher() {
        let raw = r#"{
            "stop_hook_block_cap": 2,
            "hooks": {
                "PreToolUse": [
                    {
                        "matcher": "shell",
                        "hooks": [{ "type": "command", "command": "echo check", "timeout_secs": 2 }]
                    }
                ],
                "Stop": [
                    {
                        "hooks": [{ "type": "command", "command": "echo verify" }]
                    }
                ]
            }
        }"#;
        let cfg: OpenPluginsHooksConfig = serde_json::from_str(raw).expect("valid hooks.json");
        assert_eq!(cfg.stop_hook_block_cap, 2);
        assert_eq!(cfg.matching_actions("PreToolUse", Some("shell")).len(), 1);
        assert_eq!(cfg.matching_actions("PreToolUse", Some("file_read")).len(), 0);
        assert_eq!(cfg.matching_actions("Stop", None).len(), 1);
    }

    #[test]
    fn stop_hook_guard_enforces_block_cap() {
        let mut guard = StopHookGuard::new(2);
        assert!(matches!(
            guard.try_block("run tests first"),
            StopBlockDecision::Block { blocks_used: 1, .. }
        ));
        assert!(matches!(
            guard.try_block("still failing"),
            StopBlockDecision::Block { blocks_used: 2, .. }
        ));
        assert_eq!(guard.try_block("third attempt"), StopBlockDecision::CapReached);
    }
}
