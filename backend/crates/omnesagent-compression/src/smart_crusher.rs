//! SmartCrusher for JSON arrays, tables, and long logs based on Headroom algorithms.
//!
//! Provides structural compression of uniform JSON records, table projection,
//! log compaction, and reversible row-capping with CCR sentinels.

use regex::Regex;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use crate::ccr_store::{CcrStore, DEFAULT_LOG_CHUNK_SIZE};

pub const DEFAULT_MAX_JSON_ROWS: usize = 30;
pub const DEFAULT_MAX_LOG_LINES: usize = 60;
/// Number of relevance chunks pulled back into the compacted log when the
/// caller supplies the last user prompt.
pub const RELEVANCE_CHUNKS: usize = 3;

/// Native SmartCrusher for tool outputs.
pub struct SmartCrusher {
    ccr_store: CcrStore,
    max_json_rows: usize,
    max_log_lines: usize,
}

impl SmartCrusher {
    #[must_use]
    pub fn new(ccr_store: CcrStore) -> Self {
        Self {
            ccr_store,
            max_json_rows: DEFAULT_MAX_JSON_ROWS,
            max_log_lines: DEFAULT_MAX_LOG_LINES,
        }
    }

    /// Overrides the JSON-array row cap and log-line cap.
    ///
    /// The compression layer raises these for a tool whose offload the model
    /// had to recover (see [`crate::lost_bet::LostBetTracker`]), so the next
    /// output of that tool survives intact for the rest of the session.
    #[must_use]
    pub fn with_row_limits(mut self, max_json_rows: usize, max_log_lines: usize) -> Self {
        self.max_json_rows = max_json_rows.max(1);
        self.max_log_lines = max_log_lines.max(1);
        self
    }

    /// Crushes tool output text. If it's JSON, applies structural array crushing;
    /// otherwise, applies log compaction and ANSI cleanup.
    ///
    /// `last_user_prompt`, when supplied, is used to pull the most relevant
    /// omitted log lines back into the compacted output (see [`Self::compact_logs`]).
    #[must_use]
    pub fn crush_output(&self, text: &str, last_user_prompt: Option<&str>) -> String {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return String::new();
        }

        // Try JSON parsing
        if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
            let crushed_val = self.crush_json_value(val);
            return serde_json::to_string(&crushed_val).unwrap_or_else(|_| text.to_string());
        }

        // Fallback to Log Compactor
        self.compact_logs(text, last_user_prompt)
    }

    /// Structurally compacts a JSON value.
    #[must_use]
    pub fn crush_json_value(&self, val: Value) -> Value {
        match val {
            Value::Array(items) => {
                if items.len() <= self.max_json_rows {
                    Value::Array(items.into_iter().map(|it| self.crush_json_value(it)).collect())
                } else {
                    // Lossy capping with CCR offload
                    let total = items.len();
                    let (kept, dropped) = items.split_at(self.max_json_rows);
                    let mut kept_vec: Vec<Value> = kept.iter().cloned().map(|it| self.crush_json_value(it)).collect();

                    let hash = self.compute_hash_from_values(dropped);
                    self.ccr_store.store(hash.clone(), total, dropped.to_vec());

                    // Append CCR sentinel
                    kept_vec.push(json!({
                        "_ccr_dropped": format!("<<ccr:{hash} {}_items_offloaded>>", dropped.len())
                    }));

                    Value::Array(kept_vec)
                }
            }
            Value::Object(map) => {
                let mut out = Map::new();
                for (k, v) in map {
                    out.insert(k, self.crush_json_value(v));
                }
                Value::Object(out)
            }
            other => other,
        }
    }

    /// Compacts terminal logs by stripping ANSI codes and collapsing duplicate lines.
    ///
    /// The omitted middle is offloaded to the CCR store under a content hash and
    /// indexed for search, so it remains recoverable via `ccr_search` (ADR-I1).
    /// When `last_user_prompt` is supplied, the top [`RELEVANCE_CHUNKS`] chunks
    /// of the omitted middle that best match the prompt are pulled back into the
    /// output, so prompt-relevant lines survive truncation.
    #[must_use]
    pub fn compact_logs(&self, text: &str, last_user_prompt: Option<&str>) -> String {
        let ansi_regex = Regex::new(r"\x1b\[[0-9;]*[a-zA-Z]").unwrap();
        let cleaned = ansi_regex.replace_all(text, "");

        let lines: Vec<&str> = cleaned.lines().collect();
        if lines.len() <= self.max_log_lines {
            return cleaned.to_string();
        }

        // Head-tail preservation (keep top 25 and bottom 25 lines)
        let head_count = self.max_log_lines / 2;
        let tail_count = self.max_log_lines - head_count;

        let head = &lines[..head_count];
        let tail = &lines[lines.len() - tail_count..];
        let omitted = lines.len() - head_count - tail_count;

        // Offload the omitted middle to the CCR and index it for search.
        let middle: Vec<String> = lines[head_count..lines.len() - tail_count]
            .iter()
            .map(|line| (*line).to_string())
            .collect();
        let hash = self.compute_hash_from_str(&middle.join("\n"));
        self.ccr_store
            .store_log(hash.clone(), middle, DEFAULT_LOG_CHUNK_SIZE);

        // Relevance recall: keep the omitted chunks that best match the user's
        // current request, so the middle is not blindly dropped.
        let relevance = self.relevance_excerpts(&hash, last_user_prompt);

        format!(
            "{}{}\n... [SmartCrusher: {omitted} log lines omitted] <<ccr:{hash} {omitted}_lines_offloaded; use ccr_search(\"{hash}\", query)>>\n{}",
            head.join("\n"),
            relevance,
            tail.join("\n")
        )
    }

    /// Renders up to [`RELEVANCE_CHUNKS`] omitted chunks matching `prompt`, each
    /// wrapped so the model can tell them from the retained head/tail.
    fn relevance_excerpts(&self, hash: &str, prompt: Option<&str>) -> String {
        let Some(prompt) = prompt.map(str::trim).filter(|p| !p.is_empty()) else {
            return String::new();
        };
        let hits = self.ccr_store.search(hash, prompt, RELEVANCE_CHUNKS);
        if hits.is_empty() {
            return String::new();
        }

        let mut out = String::from("\n... [relevant omitted lines] ...\n");
        for hit in &hits {
            out.push_str(&hit.text);
            out.push('\n');
        }
        out.push_str("... [relevance excerpts end] ...");
        out
    }

    fn compute_hash_from_values(&self, values: &[Value]) -> String {
        let mut hasher = Sha256::new();
        for v in values {
            hasher.update(v.to_string().as_bytes());
        }
        let result = hasher.finalize();
        result[..4].iter().map(|b| format!("{b:02x}")).collect()
    }

    fn compute_hash_from_str(&self, text: &str) -> String {
        let mut hasher = Sha256::new();
        hasher.update(text.as_bytes());
        let result = hasher.finalize();
        result[..4].iter().map(|b| format!("{b:02x}")).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_smart_crusher_json_capping() {
        let ccr = CcrStore::new();
        let mut crusher = SmartCrusher::new(ccr.clone());
        crusher.max_json_rows = 5;

        let items: Vec<Value> = (0..20).map(|i| json!({ "id": i, "name": format!("item_{i}") })).collect();
        let json_str = serde_json::to_string(&items).unwrap();

        let crushed = crusher.crush_output(&json_str, None);
        let parsed: Value = serde_json::from_str(&crushed).unwrap();
        let arr = parsed.as_array().unwrap();

        // 5 kept items + 1 CCR sentinel
        assert_eq!(arr.len(), 6);
        let sentinel = arr.last().unwrap();
        assert!(sentinel.get("_ccr_dropped").is_some());
        assert!(ccr.contains(&crusher.compute_hash_from_values(&items[5..])));
    }

    #[test]
    fn test_log_compaction() {
        let ccr = CcrStore::new();
        let crusher = SmartCrusher::new(ccr);
        let mut log = String::new();
        for i in 0..100 {
            log.push_str(&format!("Line {i}: some compiler status output\n"));
        }

        let compacted = crusher.compact_logs(&log, None);
        assert!(compacted.contains("SmartCrusher: 40 log lines omitted"));
    }

    #[test]
    fn test_log_middle_is_offloaded_and_searchable() {
        let ccr = CcrStore::new();
        let crusher = SmartCrusher::new(ccr.clone());

        let mut log = String::new();
        for i in 0..100 {
            if i == 50 {
                log.push_str("Line 50: error[E0308]: mismatched types in policy.rs\n");
            } else {
                log.push_str(&format!("Line {i}: compiler status output\n"));
            }
        }

        let compacted = crusher.compact_logs(&log, None);
        // ADR-I1: the truncation marker must carry the hash + search recipe.
        assert!(compacted.contains("ccr_search("), "got: {compacted}");

        let hash = compacted
            .split("<<ccr:")
            .nth(1)
            .and_then(|s| s.split_whitespace().next())
            .expect("hash in marker")
            .to_string();
        let hits = ccr.search(&hash, "mismatched", 5);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].text.contains("policy.rs"));
    }

    #[test]
    fn relevant_middle_lines_survive_truncation() {
        let ccr = CcrStore::new();
        let crusher = SmartCrusher::new(ccr);

        let mut log = String::new();
        for i in 0..100 {
            if i == 50 {
                log.push_str("Line 50: error[E0308]: mismatched types in policy.rs\n");
            } else {
                log.push_str(&format!("Line {i}: compiler status output\n"));
            }
        }

        // With the last user prompt supplied, the matching omitted chunk is
        // pulled back into the head/tail output.
        let compacted = crusher.compact_logs(&log, Some("why did policy.rs fail to compile?"));
        assert!(compacted.contains("[relevant omitted lines]"), "got: {compacted}");
        assert!(compacted.contains("policy.rs"), "got: {compacted}");

        // Without a prompt, no relevance section is emitted.
        let plain = crusher.compact_logs(&log, None);
        assert!(!plain.contains("[relevant omitted lines]"));
    }
}
