//! OmnesAgent Compression: Native in-process token compression layer.
//!
//! Provides zero-dependency, out-of-the-box token reduction across:
//! - MCP Tool Schemas (Atlassian Labs algorithm: -70% to -90%)
//! - Cross-turn file and output deduplication (sqz algorithm: ~92% on repeats)
//! - Structural JSON array & log crushing (Headroom SmartCrusher algorithm)
//! - AST-based function body collapsing for context files
//! - Model-family adaptive routing (DeepSeek, GLM, Claude, OpenAI, Qwen)

pub mod ccr_fts;
pub mod ccr_store;
pub mod code_ast;
pub mod compression_gate;
pub mod history_mask;
pub mod lost_bet;
pub mod mcp_schema;
pub mod model_router;
pub mod smart_crusher;
pub mod sqz_dedup;
pub mod state_selection;

pub use ccr_fts::{CcrFtsStore, CcrSearchHit, RRF_K};
pub use ccr_store::{CcrEntry, CcrPayload, CcrStore, DEFAULT_LOG_CHUNK_SIZE, content_hash};
pub use code_ast::AstCodeCompressor;
pub use compression_gate::{
    GATE_COMPRESS_LEVEL, GATE_LEVELS, GATE_MAX_BYTES, GATE_MIN_BYTES, GATE_QUESTION_ID, gate_prompt,
    in_gate_band, verdict_from_level,
};
pub use history_mask::{
    MIN_PRUNABLE_THRESHOLD_TOKENS, MaskOutcome, PROTECTION_THRESHOLD_TOKENS,
    mask_prunable_tool_outputs,
};
pub use lost_bet::{
    DEFAULT_JSON_ROWS, DEFAULT_LOG_LINES, LOST_BET_WINDOW_TURNS, LostBetTracker, MAX_JSON_ROWS,
    MAX_LOG_LINES,
};
pub use mcp_schema::{McpSchemaCompressor, SchemaTransformMode};
pub use model_router::{CompressionPolicy, ModelFamily};
pub use smart_crusher::SmartCrusher;
pub use sqz_dedup::{BlockEntry, DedupRefFormat, SqzDedupEngine};
pub use state_selection::{
    DECAY_HALF_LIFE_TURNS, POINTER_MIN_BYTES, STATE_BUDGET_BYTES, StateCandidate, StateSection,
    collect_state_candidates, render_resume_state,
};

/// Unified in-process token compressor for agent sessions.
#[derive(Clone)]
pub struct TokenCompressor {
    pub dedup: SqzDedupEngine,
    pub ccr: CcrStore,
}

impl Default for TokenCompressor {
    fn default() -> Self {
        Self::new()
    }
}

impl TokenCompressor {
    /// Creates a new token compressor instance with fresh in-memory stores.
    #[must_use]
    pub fn new() -> Self {
        let ccr = CcrStore::new();
        let dedup = SqzDedupEngine::default();
        Self { dedup, ccr }
    }

    /// Compresses a tool output string using SmartCrusher and DedupEngine according to policy.
    ///
    /// When [`SmartCrusher`] offloads oversized content — an over-cap JSON
    /// array, or the omitted middle of a long log — it replaces it with a
    /// `<<ccr:{hash} ...; use ccr_search("{hash}", query)>>` marker and stores
    /// the payload in [`TokenCompressor::ccr`] (ADR-I1). The offloaded content
    /// is not lost: the model recovers it on demand through the internal
    /// `ccr_search` / `ccr_retrieve` tools (`omnesagent_tools::ccr_tool`).
    ///
    /// `last_user_prompt` (when known) drives relevance-aware log compaction:
    /// the omitted-middle chunks that best match it are kept in the output.
    pub fn compress_tool_output(
        &self,
        output: &str,
        policy: &CompressionPolicy,
        last_user_prompt: Option<&str>,
    ) -> String {
        self.compress_tool_output_with_limits(
            output,
            policy,
            last_user_prompt,
            smart_crusher::DEFAULT_MAX_JSON_ROWS,
            smart_crusher::DEFAULT_MAX_LOG_LINES,
        )
    }

    /// Compresses a tool output like [`Self::compress_tool_output`], but with
    /// caller-supplied JSON-array row and log-line caps instead of the defaults.
    ///
    /// The turn loop raises these for a tool whose offload the model had to
    /// recover (see [`lost_bet::LostBetTracker`]), so the adaptive limits flow
    /// into the same [`SmartCrusher`] path as the family policy.
    pub fn compress_tool_output_with_limits(
        &self,
        output: &str,
        policy: &CompressionPolicy,
        last_user_prompt: Option<&str>,
        max_json_rows: usize,
        max_log_lines: usize,
    ) -> String {
        let mut text = output.to_string();

        // 1. Structural crushing if enabled
        if policy.enable_smart_crusher {
            let crusher = SmartCrusher::new(self.ccr.clone())
                .with_row_limits(max_json_rows, max_log_lines);
            text = crusher.crush_output(&text, last_user_prompt);
        }

        // 2. Cross-turn deduplication
        if policy.enable_dedup {
            text = self.dedup.process_text(&text, policy.dedup_ref_format);
        }

        text
    }

    /// Compresses file content for background context using AST collapsing and deduplication.
    pub fn compress_file_content(&self, content: &str, policy: &CompressionPolicy) -> String {
        let mut text = content.to_string();

        if policy.enable_ast_code_collapse {
            text = AstCodeCompressor::collapse_function_bodies(&text, 4);
        }

        if policy.enable_dedup {
            text = self.dedup.process_text(&text, policy.dedup_ref_format);
        }

        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_token_compressor_pipeline() {
        let compressor = TokenCompressor::new();
        let policy = CompressionPolicy::for_family(ModelFamily::DeepSeek);

        let repeated_json = serde_json::json!([
            {"id": 1, "status": "active", "data": "very long data string repeated across turns to exceed byte limit"},
            {"id": 2, "status": "active", "data": "another long data string repeated across turns to exceed byte limit"},
            {"id": 3, "status": "active", "data": "third long data string repeated across turns to exceed byte limit"}
        ]).to_string();

        // First pass
        let out1 = compressor.compress_tool_output(&repeated_json, &policy, None);
        assert!(!out1.starts_with("§ref:"));

        // Second pass: deduplicated!
        let out2 = compressor.compress_tool_output(&repeated_json, &policy, None);
        assert!(out2.starts_with("§ref:"));
    }
}
