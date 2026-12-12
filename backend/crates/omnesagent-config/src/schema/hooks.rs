//! Lifecycle hooks configuration: the `[hooks]` section - the top-level
//! enable switch plus the builtin hooks (command logger, webhook audit).
//!
//! Extracted from the `schema` module; re-exported with `pub use` so every
//! `crate::schema::<HooksType>` path is unchanged.

use super::*;

// ── Hooks ────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, Configurable)]
#[cfg_attr(feature = "schema-export", derive(schemars::JsonSchema))]
#[prefix = "hooks"]
pub struct HooksConfig {
    /// Enable lifecycle hook execution.
    ///
    /// Hooks run in-process with the same privileges as the main runtime.
    /// Keep enabled hook handlers narrowly scoped and auditable.
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    #[nested]
    pub builtin: BuiltinHooksConfig,
}

impl Default for HooksConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            builtin: BuiltinHooksConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, Configurable)]
#[cfg_attr(feature = "schema-export", derive(schemars::JsonSchema))]
#[prefix = "hooks.builtin"]
pub struct BuiltinHooksConfig {
    /// Enable the command-logger hook (logs tool calls for auditing).
    #[serde(default)]
    pub command_logger: bool,
    /// Configuration for the webhook-audit hook.
    ///
    /// When enabled, POSTs a JSON payload to `url` for every tool invocation
    /// that matches one of `tool_patterns`.
    #[serde(default)]
    #[nested]
    pub webhook_audit: WebhookAuditConfig,
    /// Advisory "graph-first" guard: nudges the model to consult the knowledge
    /// graph before it mutates files. Opt-in (disabled by default), so it never
    /// changes tool behavior unless explicitly enabled.
    #[serde(default)]
    #[nested]
    pub graph_first_guard: GraphFirstGuardConfig,
    /// Snapshot-on-mutation guard: copies a file's current content to a shadow
    /// directory before an approved write rewrites it. Opt-in (disabled by
    /// default).
    #[serde(default)]
    #[nested]
    pub shadow_checkpoint: ShadowCheckpointConfig,
}

/// Configuration for the webhook-audit builtin hook.
///
/// Sends an HTTP POST with a JSON body to an external endpoint each time
/// a tool call matches one of the configured patterns. Useful for
/// centralised audit logging, SIEM ingestion, or compliance pipelines.
#[derive(Debug, Clone, Serialize, Deserialize, Configurable)]
#[cfg_attr(feature = "schema-export", derive(schemars::JsonSchema))]
#[prefix = "hooks.builtin.webhook_audit"]
pub struct WebhookAuditConfig {
    /// Enable the webhook-audit hook. Default: `false`.
    #[serde(default)]
    pub enabled: bool,
    /// Target URL that will receive the audit POST requests.
    #[serde(default)]
    pub url: String,
    /// Glob patterns for tool names to audit (e.g. `["Bash", "Write"]`).
    /// An empty list means **no** tools are audited.
    #[serde(default)]
    pub tool_patterns: Vec<String>,
    /// Include tool call arguments in the audit payload. Default: `false`.
    ///
    /// Arguments are scrubbed for common credentials and recognised inline
    /// image markers before export, but may still contain unrecognised secrets
    /// or personal data.
    /// The destination controls retention of exported payloads.
    #[serde(default)]
    pub include_args: bool,
    /// Maximum size (in bytes) of serialised arguments included in a single
    /// audit payload. Arguments exceeding this limit are truncated.
    /// Default: `4096`.
    #[serde(default = "default_max_args_bytes")]
    pub max_args_bytes: u64,
}

fn default_max_args_bytes() -> u64 {
    4096
}

impl Default for WebhookAuditConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            url: String::new(),
            tool_patterns: Vec::new(),
            include_args: false,
            max_args_bytes: default_max_args_bytes(),
        }
    }
}

/// Configuration for the opt-in "graph-first" advisory guard.
///
/// Until the model has consulted one of `research_tools` this session, the
/// guard nudges it — cancelling the tool call with guidance — before the first
/// `mutation_tools` calls, up to `max_nudges` times. This is advisory only: the
/// model can re-issue the same call and it will proceed once the cap is spent.
#[derive(Debug, Clone, Serialize, Deserialize, Configurable)]
#[cfg_attr(feature = "schema-export", derive(schemars::JsonSchema))]
#[prefix = "hooks.builtin.graph_first_guard"]
pub struct GraphFirstGuardConfig {
    /// Enable the guard. Default: `false` (opt-in).
    #[serde(default)]
    pub enabled: bool,
    /// Maximum advisory nudges per session. `0` removes the cap (nudge every
    /// qualifying call until research happens). Default: `5`.
    #[serde(default = "default_graph_first_max_nudges")]
    pub max_nudges: u32,
    /// Tool names whose prior use satisfies the guard (graph / research
    /// lookups). Matching is case-insensitive on the tool name.
    #[serde(default = "default_graph_first_research_tools")]
    pub research_tools: Vec<String>,
    /// Tool names that trigger a nudge until research has happened.
    #[serde(default = "default_graph_first_mutation_tools")]
    pub mutation_tools: Vec<String>,
    /// Fail-closed mode: once `max_nudges` advisories are spent the guard keeps
    /// cancelling the mutation instead of letting it through. Default: `false`
    /// (advisory — the call proceeds after the cap is spent).
    #[serde(default)]
    pub strict: bool,
}

fn default_graph_first_max_nudges() -> u32 {
    5
}

fn default_graph_first_research_tools() -> Vec<String> {
    ["ob2h_graph_search", "ob2h_project_impact", "ob2h_graph_reason"]
        .iter()
        .map(|name| (*name).to_string())
        .collect()
}

fn default_graph_first_mutation_tools() -> Vec<String> {
    ["file_write", "file_edit", "apply_patch", "str_replace", "shell"]
        .iter()
        .map(|name| (*name).to_string())
        .collect()
}

impl Default for GraphFirstGuardConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            max_nudges: default_graph_first_max_nudges(),
            research_tools: default_graph_first_research_tools(),
            mutation_tools: default_graph_first_mutation_tools(),
            strict: false,
        }
    }
}

/// Configuration for the opt-in shadow-checkpoint guard.
///
/// Before a matching tool rewrites a file, the guard copies the file's current
/// content into `dir` so it can be recovered if the write is regretted. It is
/// advisory: failures are logged and never block the call, and it never changes
/// what the tool does.
#[derive(Debug, Clone, Serialize, Deserialize, Configurable)]
#[cfg_attr(feature = "schema-export", derive(schemars::JsonSchema))]
#[prefix = "hooks.builtin.shadow_checkpoint"]
pub struct ShadowCheckpointConfig {
    /// Enable the guard. Default: `false` (opt-in).
    #[serde(default)]
    pub enabled: bool,
    /// Directory that receives snapshots, resolved against the process working
    /// directory. Default: `.omnesagent/shadow`.
    #[serde(default = "default_shadow_checkpoint_dir")]
    pub dir: String,
    /// Tool names whose `path` argument is snapshotted before execution.
    /// `shell` is intentionally excluded: a shell command's target files cannot
    /// be determined reliably.
    #[serde(default = "default_shadow_checkpoint_tools")]
    pub tool_patterns: Vec<String>,
}

fn default_shadow_checkpoint_dir() -> String {
    ".omnesagent/shadow".to_string()
}

fn default_shadow_checkpoint_tools() -> Vec<String> {
    ["file_write", "file_edit", "apply_patch", "str_replace"]
        .iter()
        .map(|name| (*name).to_string())
        .collect()
}

impl Default for ShadowCheckpointConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            dir: default_shadow_checkpoint_dir(),
            tool_patterns: default_shadow_checkpoint_tools(),
        }
    }
}
