//! Internal read-only tools exposing the CCR (Content Cache Retrieval) store.
//!
//! When the compression layer offloads oversized tool output — a large JSON
//! array or the omitted middle of a long log — it replaces the payload with a
//! `<<ccr:{hash} ...>>` truncation marker instead of dropping it. These tools
//! let the model recover that content on demand: `ccr_search` finds matching
//! chunks by meaning, `ccr_retrieve` returns them by position. Both are
//! read-only: they never mutate prompt state, only read the offload store.

use async_trait::async_trait;
use serde_json::{json, Value};
use omnesagent_api::tool::{Tool, ToolResult};
use omnesagent_compression::CcrStore;

/// Hits returned when the caller omits `limit`.
const DEFAULT_LIMIT: usize = 10;
/// Hard cap on hits/items per call, keeping responses bounded.
const MAX_LIMIT: usize = 100;

/// Parses a required, non-empty string argument.
fn required_str(args: &Value, key: &str) -> Option<String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// Reads the optional, bounded `limit` argument (defaults to [`DEFAULT_LIMIT`]).
#[allow(clippy::cast_possible_truncation)]
fn optional_limit(args: &Value) -> usize {
    args.get("limit")
        .and_then(Value::as_u64)
        .map(|value| value as usize)
        .unwrap_or(DEFAULT_LIMIT)
        .clamp(1, MAX_LIMIT)
}

/// Full-text search over prompt content offloaded by the compression layer.
pub struct CcrSearchTool {
    store: CcrStore,
}

impl CcrSearchTool {
    /// Creates the tool over the shared CCR store.
    #[must_use]
    pub fn new(store: CcrStore) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Tool for CcrSearchTool {
    fn name(&self) -> &str {
        "ccr_search"
    }

    fn description(&self) -> &str {
        "Search content the compression layer offloaded from the prompt. Pass the \
         hash from a `<<ccr:{hash} ...>>` truncation marker plus a query; matching \
         chunks are returned ranked by relevance. Use this instead of re-running a \
         command whose output was truncated. Read-only."
    }

    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "hash": {
                    "type": "string",
                    "description": "CCR hash taken from a `<<ccr:{hash} ...>>` truncation marker"
                },
                "query": {
                    "type": "string",
                    "description": "Text to find within the offloaded payload (words or an identifier)"
                },
                "limit": {
                    "type": "integer",
                    "minimum": 1,
                    "maximum": MAX_LIMIT,
                    "default": DEFAULT_LIMIT,
                    "description": "Maximum number of chunks to return"
                }
            },
            "required": ["hash", "query"]
        })
    }

    async fn execute(&self, args: Value) -> anyhow::Result<ToolResult> {
        let Some(hash) = required_str(&args, "hash") else {
            return Ok(ToolResult::err("Missing required 'hash' parameter."));
        };
        let Some(query) = required_str(&args, "query") else {
            return Ok(ToolResult::err("Missing required 'query' parameter."));
        };

        if !self.store.contains(&hash) {
            return Ok(ToolResult::err(format!(
                "Unknown CCR hash '{hash}': the offloaded payload may have expired or \
                 belongs to another session."
            )));
        }

        let hits = self.store.search(&hash, &query, optional_limit(&args));
        if hits.is_empty() {
            return Ok(ToolResult::ok(format!(
                "No chunks in ccr:{hash} match {query:?}."
            )));
        }

        let mut body = format!("{} chunk(s) in ccr:{hash} matching {query:?}:\n", hits.len());
        for hit in &hits {
            body.push_str(&format!(
                "\n[chunk {} | score {:.4}]\n{}\n",
                hit.chunk_index, hit.score, hit.text
            ));
        }
        Ok(ToolResult::ok(body))
    }
}

/// Positional retrieval of prompt content offloaded by the compression layer.
pub struct CcrRetrieveTool {
    store: CcrStore,
}

impl CcrRetrieveTool {
    /// Creates the tool over the shared CCR store.
    #[must_use]
    pub fn new(store: CcrStore) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Tool for CcrRetrieveTool {
    fn name(&self) -> &str {
        "ccr_retrieve"
    }

    fn description(&self) -> &str {
        "Retrieve content the compression layer offloaded from the prompt by position. \
         Pass the hash from a `<<ccr:{hash} ...>>` truncation marker, optionally with \
         `offset` and `limit`, to page through the stored items or log lines. Prefer \
         `ccr_search` when you know what you are looking for. Read-only."
    }

    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "hash": {
                    "type": "string",
                    "description": "CCR hash taken from a `<<ccr:{hash} ...>>` truncation marker"
                },
                "offset": {
                    "type": "integer",
                    "minimum": 0,
                    "default": 0,
                    "description": "Zero-based index of the first item to return"
                },
                "limit": {
                    "type": "integer",
                    "minimum": 1,
                    "maximum": MAX_LIMIT,
                    "description": "Maximum number of items to return (defaults to all remaining)"
                }
            },
            "required": ["hash"]
        })
    }

    async fn execute(&self, args: Value) -> anyhow::Result<ToolResult> {
        let Some(hash) = required_str(&args, "hash") else {
            return Ok(ToolResult::err("Missing required 'hash' parameter."));
        };

        #[allow(clippy::cast_possible_truncation)]
        let offset = args
            .get("offset")
            .and_then(Value::as_u64)
            .map(|value| value as usize)
            .unwrap_or(0);

        #[allow(clippy::cast_possible_truncation)]
        let limit = args
            .get("limit")
            .and_then(Value::as_u64)
            .map(|value| (value as usize).clamp(1, MAX_LIMIT));

        let Some(items) = self.store.retrieve(&hash, offset, limit) else {
            return Ok(ToolResult::err(format!(
                "Unknown CCR hash '{hash}': the offloaded payload may have expired or \
                 belongs to another session."
            )));
        };

        Ok(ToolResult::ok(json!({
            "hash": hash,
            "offset": offset,
            "count": items.len(),
            "items": items,
        })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use omnesagent_compression::DEFAULT_LOG_CHUNK_SIZE;

    fn log_store() -> (CcrStore, String) {
        let store = CcrStore::new();
        let lines: Vec<String> = (0..500)
            .map(|i| {
                if i == 250 {
                    "line 250: error[E0308]: mismatched types in policy.rs".to_string()
                } else {
                    format!("line {i}: compiler output")
                }
            })
            .collect();
        store.store_log("h1".to_string(), lines, DEFAULT_LOG_CHUNK_SIZE);
        (store, "h1".to_string())
    }

    #[tokio::test]
    async fn search_finds_offloaded_line_from_marker_hash() {
        let (store, hash) = log_store();
        let tool = CcrSearchTool::new(store);
        let result = tool
            .execute(json!({ "hash": hash, "query": "mismatched" }))
            .await
            .expect("execute");
        assert!(result.success);
        assert!(result.output.contains("policy.rs"));
    }

    #[tokio::test]
    async fn search_rejects_unknown_hash() {
        let store = CcrStore::new();
        let tool = CcrSearchTool::new(store);
        let result = tool
            .execute(json!({ "hash": "nope", "query": "x" }))
            .await
            .expect("execute");
        assert!(!result.success);
    }

    #[tokio::test]
    async fn retrieve_pages_offloaded_items() {
        let store = CcrStore::new();
        store.store(
            "j1".to_string(),
            10,
            vec![json!({"id": 1}), json!({"id": 2}), json!({"id": 3})],
        );
        let tool = CcrRetrieveTool::new(store);
        let result = tool
            .execute(json!({ "hash": "j1", "offset": 1, "limit": 1 }))
            .await
            .expect("execute");
        assert!(result.success);
        let data = result.output.data().expect("structured output");
        assert_eq!(data["count"], 1);
        assert_eq!(data["items"][0]["id"], 2);
    }
}
