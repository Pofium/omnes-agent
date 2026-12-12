//! Content Cache Retrieval (CCR) store based on Headroom algorithms.
//!
//! Temporarily holds offloaded items from large JSON arrays, tables, and long
//! logs, allowing reversible on-demand expansion while keeping the active
//! prompt lean. Offloaded payloads are additionally indexed for full-text
//! search (see [`crate::ccr_fts`]) so nothing dropped from the prompt becomes
//! permanently unreachable (ADR-I1/ADR-I2).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use parking_lot::RwLock;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::ccr_fts::{CcrFtsStore, CcrSearchHit};

/// Default number of log lines grouped into one searchable chunk.
pub const DEFAULT_LOG_CHUNK_SIZE: usize = 25;

/// Stable 16-hex-char content hash used as a CCR marker key. Shared by every
/// offloading path (SmartCrusher, history masking, resume-state pointers) so a
/// payload written by one is addressable by the others.
#[must_use]
pub fn content_hash(content: &str) -> String {
    use std::fmt::Write as _;
    let digest = Sha256::digest(content.as_bytes());
    let mut out = String::with_capacity(16);
    for byte in &digest[..8] {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Offloaded payload held by a CCR entry.
#[derive(Debug, Clone)]
pub enum CcrPayload {
    /// Dropped items from a large JSON array.
    JsonItems(Vec<Value>),
    /// Dropped middle lines of a long log, grouped for search in `chunk_size` blocks.
    LogLines { lines: Vec<String>, chunk_size: usize },
}

impl CcrPayload {
    /// Number of offloaded units (JSON items or log lines).
    #[must_use]
    fn len(&self) -> usize {
        match self {
            Self::JsonItems(items) => items.len(),
            Self::LogLines { lines, .. } => lines.len(),
        }
    }

    /// Materialises the payload as JSON values (lines become JSON strings).
    #[must_use]
    fn to_values(&self) -> Vec<Value> {
        match self {
            Self::JsonItems(items) => items.clone(),
            Self::LogLines { lines, .. } => {
                lines.iter().map(|l| Value::String(l.clone())).collect()
            }
        }
    }

    /// Groups the payload into searchable text chunks.
    #[must_use]
    fn chunks(&self) -> Vec<String> {
        match self {
            Self::JsonItems(items) => items.iter().map(Value::to_string).collect(),
            Self::LogLines { lines, chunk_size } => {
                let size = (*chunk_size).max(1);
                lines
                    .chunks(size)
                    .map(|block| block.join("\n"))
                    .collect()
            }
        }
    }
}

/// Stored offloaded payload.
#[derive(Debug, Clone)]
pub struct CcrEntry {
    pub hash: String,
    pub original_count: usize,
    pub dropped_count: usize,
    pub payload: CcrPayload,
}

/// Thread-safe CCR store with an optional SQLite FTS5 search backend.
#[derive(Clone, Default)]
pub struct CcrStore {
    entries: Arc<RwLock<HashMap<String, CcrEntry>>>,
    fts: Option<Arc<CcrFtsStore>>,
}

impl CcrStore {
    /// Creates a new in-memory store with no search backend (the default path
    /// used when SQLite is unavailable).
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: Arc::new(RwLock::new(HashMap::new())),
            fts: None,
        }
    }

    /// Creates a store backed by a file-based SQLite FTS5 search index.
    pub fn with_fts(path: &Path) -> rusqlite::Result<Self> {
        Ok(Self {
            entries: Arc::new(RwLock::new(HashMap::new())),
            fts: Some(Arc::new(CcrFtsStore::open(path)?)),
        })
    }

    /// Creates a store backed by a transient in-memory SQLite FTS5 index.
    pub fn with_in_memory_fts() -> rusqlite::Result<Self> {
        Ok(Self {
            entries: Arc::new(RwLock::new(HashMap::new())),
            fts: Some(Arc::new(CcrFtsStore::open_in_memory()?)),
        })
    }

    /// Stores dropped JSON items under a generated hash.
    pub fn store(&self, hash: String, original_count: usize, dropped: Vec<Value>) {
        self.store_payload(hash, original_count, CcrPayload::JsonItems(dropped));
    }

    /// Stores the dropped middle lines of a long log under a generated hash,
    /// indexing them in `chunk_size` blocks for search.
    pub fn store_log(&self, hash: String, lines: Vec<String>, chunk_size: usize) {
        self.store_payload(
            hash,
            lines.len(),
            CcrPayload::LogLines { lines, chunk_size },
        );
    }

    /// Stores a payload and indexes its searchable chunks.
    fn store_payload(&self, hash: String, original_count: usize, payload: CcrPayload) {
        let dropped_count = payload.len();
        if let Some(fts) = &self.fts {
            // Search is best-effort: a failed index must never drop the payload.
            let _ = fts.index_chunks(&hash, &payload.chunks());
        }
        self.entries.write().insert(
            hash.clone(),
            CcrEntry {
                hash,
                original_count,
                dropped_count,
                payload,
            },
        );
    }

    /// Retrieves offloaded items by hash with optional slice (offset, limit).
    #[must_use]
    pub fn retrieve(&self, hash: &str, offset: usize, limit: Option<usize>) -> Option<Vec<Value>> {
        let store = self.entries.read();
        let entry = store.get(hash)?;
        let values = entry.payload.to_values();

        if offset >= values.len() {
            return Some(Vec::new());
        }

        let slice = &values[offset..];
        let count = limit.unwrap_or(slice.len()).min(slice.len());
        Some(slice[..count].to_vec())
    }

    /// Full-text searches the offloaded payload of `hash`.
    ///
    /// Uses the SQLite FTS5 index when configured, and falls back to a
    /// term-based scan over the in-memory payload otherwise: a chunk matches
    /// when it contains any alphanumeric query term, ranked by how many
    /// distinct terms it covers.
    #[must_use]
    pub fn search(&self, hash: &str, query: &str, limit: usize) -> Vec<CcrSearchHit> {
        if let Some(fts) = &self.fts {
            return fts.search(hash, query, limit).unwrap_or_default();
        }

        let terms: Vec<String> = query
            .split(|c: char| !c.is_alphanumeric())
            .filter(|term| !term.is_empty())
            .map(str::to_lowercase)
            .collect();
        if terms.is_empty() {
            return Vec::new();
        }
        let store = self.entries.read();
        let Some(entry) = store.get(hash) else {
            return Vec::new();
        };
        let mut hits: Vec<CcrSearchHit> = entry
            .payload
            .chunks()
            .into_iter()
            .enumerate()
            .filter_map(|(index, chunk)| {
                let lowered = chunk.to_lowercase();
                let matched = terms
                    .iter()
                    .filter(|term| lowered.contains(term.as_str()))
                    .count();
                (matched > 0).then(|| CcrSearchHit {
                    hash: hash.to_string(),
                    chunk_index: index,
                    text: chunk,
                    score: matched as f64,
                })
            })
            .collect();
        hits.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        hits.truncate(limit);
        hits
    }

    /// Checks if a hash exists in the CCR store.
    #[must_use]
    pub fn contains(&self, hash: &str) -> bool {
        self.entries.read().contains_key(hash)
    }

    /// Clears the store (and its search index, when present).
    pub fn clear(&self) {
        let hashes: Vec<String> = self.entries.read().keys().cloned().collect();
        if let Some(fts) = &self.fts {
            for hash in &hashes {
                let _ = fts.clear(hash);
            }
        }
        self.entries.write().clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn search_finds_offloaded_middle_line_in_memory() {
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

        let hits = store.search("h1", "mismatched", 5);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].text.contains("policy.rs"));
    }

    #[test]
    fn search_finds_offloaded_middle_line_via_fts() {
        let store = CcrStore::with_in_memory_fts().expect("fts store");
        let lines: Vec<String> = (0..500)
            .map(|i| {
                if i == 250 {
                    "line 250: error[E0308]: mismatched types in policy.rs".to_string()
                } else {
                    format!("line {i}: compiler output")
                }
            })
            .collect();
        store.store_log("h2".to_string(), lines, DEFAULT_LOG_CHUNK_SIZE);

        let hits = store.search("h2", "mismatched", 5);
        assert!(!hits.is_empty());
        assert!(hits[0].text.contains("mismatched types"));
    }

    #[test]
    fn retrieve_json_items_unchanged() {
        let store = CcrStore::new();
        store.store("h3".to_string(), 10, vec![json!({"id": 1}), json!({"id": 2})]);
        let got = store.retrieve("h3", 0, None).expect("retrieve");
        assert_eq!(got.len(), 2);
        assert_eq!(got[0]["id"], 1);
    }
}
