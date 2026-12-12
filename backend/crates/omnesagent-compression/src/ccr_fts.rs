//! SQLite FTS5-backed search index for offloaded CCR chunks (ADR-I2, clean-room).
//!
//! The Headroom CCR store historically retained offloaded payloads only for
//! keyed retrieval, so anything dropped from the prompt became unreachable.
//! This module adds a dual-index SQLite FTS5 backend — a Porter-stemmed
//! `unicode61` index for natural-language recall and a `trigram` index for
//! substring / identifier recall — fused with Reciprocal Rank Fusion (RRF).
//!
//! The implementation is a clean-room reconstruction of the documented
//! algorithms; no source is copied from the ELv2 `context-mode` project.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use parking_lot::Mutex;
use rusqlite::{Connection, params};

/// Reciprocal Rank Fusion constant (standard value).
pub const RRF_K: f64 = 60.0;

/// One ranked hit returned from the CCR full-text index.
#[derive(Debug, Clone, PartialEq)]
pub struct CcrSearchHit {
    /// CCR hash the chunk belongs to.
    pub hash: String,
    /// Zero-based index of the chunk within its payload.
    pub chunk_index: usize,
    /// Chunk text (already ANSI-cleaned for log payloads).
    pub text: String,
    /// Fused RRF score (higher is better).
    pub score: f64,
}

/// SQLite FTS5-backed chunk index, shared across `CcrStore` clones.
pub struct CcrFtsStore {
    conn: Arc<Mutex<Connection>>,
}

impl CcrFtsStore {
    /// Opens the index on a file-backed SQLite database (WAL mode).
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    /// Opens the index on a transient in-memory SQLite database.
    pub fn open_in_memory() -> rusqlite::Result<Self> {
        let conn = Connection::open_in_memory()?;
        Self::init(conn)
    }

    /// Creates the two FTS5 indexes and returns the initialised store.
    fn init(conn: Connection) -> rusqlite::Result<Self> {
        // WAL is a no-op for in-memory databases and safe to issue unconditionally.
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.execute_batch(
            "CREATE VIRTUAL TABLE IF NOT EXISTS ccr_chunks_fts USING fts5(
                 hash UNINDEXED,
                 chunk_index UNINDEXED,
                 text,
                 tokenize = 'porter unicode61 remove_diacritics 2'
             );
             CREATE VIRTUAL TABLE IF NOT EXISTS ccr_chunks_trigram USING fts5(
                 hash UNINDEXED,
                 chunk_index UNINDEXED,
                 text,
                 tokenize = 'trigram'
             );",
        )?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Indexes a payload's chunks under `hash`, replacing any previous rows.
    pub fn index_chunks(&self, hash: &str, chunks: &[String]) -> rusqlite::Result<()> {
        let mut guard = self.conn.lock();
        let tx = guard.transaction()?;
        tx.execute("DELETE FROM ccr_chunks_fts WHERE hash = ?1", params![hash])?;
        tx.execute("DELETE FROM ccr_chunks_trigram WHERE hash = ?1", params![hash])?;
        {
            let mut ins_fts = tx.prepare(
                "INSERT INTO ccr_chunks_fts (hash, chunk_index, text) VALUES (?1, ?2, ?3)",
            )?;
            let mut ins_tri = tx.prepare(
                "INSERT INTO ccr_chunks_trigram (hash, chunk_index, text) VALUES (?1, ?2, ?3)",
            )?;
            for (index, chunk) in chunks.iter().enumerate() {
                ins_fts.execute(params![hash, index as i64, chunk])?;
                ins_tri.execute(params![hash, index as i64, chunk])?;
            }
        }
        tx.commit()
    }

    /// Searches the indexed chunks of `hash` for `query`, fused with RRF.
    pub fn search(
        &self,
        hash: &str,
        query: &str,
        limit: usize,
    ) -> rusqlite::Result<Vec<CcrSearchHit>> {
        let porter_expr = porter_match(query);
        let trigram_expr = trigram_match(query);
        if porter_expr.is_empty() && trigram_expr.is_empty() {
            return Ok(Vec::new());
        }

        let guard = self.conn.lock();
        let porter = if porter_expr.is_empty() {
            Vec::new()
        } else {
            ranked_query(&guard, "ccr_chunks_fts", hash, &porter_expr, limit)?
        };
        let trigram = if trigram_expr.is_empty() {
            Vec::new()
        } else {
            ranked_query(&guard, "ccr_chunks_trigram", hash, &trigram_expr, limit)?
        };

        Ok(fuse_rrf(hash, porter, trigram, limit))
    }

    /// Removes all indexed chunks for `hash`.
    pub fn clear(&self, hash: &str) -> rusqlite::Result<()> {
        let guard = self.conn.lock();
        guard.execute("DELETE FROM ccr_chunks_fts WHERE hash = ?1", params![hash])?;
        guard.execute(
            "DELETE FROM ccr_chunks_trigram WHERE hash = ?1",
            params![hash],
        )?;
        Ok(())
    }
}

/// Runs one ranked FTS5 query and returns `(chunk_index, text)` ordered best-first.
fn ranked_query(
    conn: &Connection,
    table: &str,
    hash: &str,
    match_expr: &str,
    limit: usize,
) -> rusqlite::Result<Vec<(i64, String)>> {
    let sql = format!(
        "SELECT chunk_index, text FROM {table} \
         WHERE hash = ?1 AND {table} MATCH ?2 ORDER BY rank LIMIT ?3"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![hash, match_expr, limit as i64], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
    })?;
    rows.collect()
}

/// Builds a Porter-index MATCH expression: an OR of individually quoted terms.
fn porter_match(query: &str) -> String {
    query
        .split_whitespace()
        .map(|term| format!("\"{}\"", term.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" OR ")
}

/// Builds a trigram-index MATCH expression: one quoted phrase (needs 3+ chars).
fn trigram_match(query: &str) -> String {
    let trimmed = query.trim();
    if trimmed.chars().count() < 3 {
        return String::new();
    }
    format!("\"{}\"", trimmed.replace('"', "\"\""))
}

/// Fuses two ranked lists into one by Reciprocal Rank Fusion.
fn fuse_rrf(
    hash: &str,
    porter: Vec<(i64, String)>,
    trigram: Vec<(i64, String)>,
    limit: usize,
) -> Vec<CcrSearchHit> {
    let mut scores: HashMap<i64, (String, f64)> = HashMap::new();
    for (rank, (index, text)) in porter.into_iter().enumerate() {
        let entry = scores.entry(index).or_insert_with(|| (text, 0.0));
        entry.1 += 1.0 / (RRF_K + (rank as f64 + 1.0));
    }
    for (rank, (index, text)) in trigram.into_iter().enumerate() {
        let entry = scores.entry(index).or_insert_with(|| (text, 0.0));
        entry.1 += 1.0 / (RRF_K + (rank as f64 + 1.0));
    }

    let mut hits: Vec<CcrSearchHit> = scores
        .into_iter()
        .map(|(index, (text, score))| CcrSearchHit {
            hash: hash.to_string(),
            chunk_index: index as usize,
            text,
            score,
        })
        .collect();
    hits.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(Ordering::Equal));
    hits.truncate(limit);
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn porter_and_trigram_indexes_are_searchable() {
        let store = CcrFtsStore::open_in_memory().expect("open in-memory");
        let chunks = vec![
            "line 240: compiling omnesagent-runtime".to_string(),
            "line 250: error[E0308]: mismatched types in policy.rs".to_string(),
            "line 260: linking failed".to_string(),
        ];
        store.index_chunks("deadbeef", &chunks).expect("index");

        let hits = store.search("deadbeef", "mismatched", 5).expect("search");
        assert!(!hits.is_empty(), "porter search must find the error chunk");
        assert!(hits[0].text.contains("mismatched types"));

        // Trigram index recovers identifier substrings the stemmer may drop.
        let trigram_hits = store.search("deadbeef", "policy.rs", 5).expect("search");
        assert!(!trigram_hits.is_empty(), "trigram search must match file name");
    }

    #[test]
    fn search_is_scoped_to_hash() {
        let store = CcrFtsStore::open_in_memory().expect("open in-memory");
        store
            .index_chunks("aaaa", &["alpha content".to_string()])
            .expect("index a");
        store
            .index_chunks("bbbb", &["beta content".to_string()])
            .expect("index b");

        assert!(store.search("aaaa", "beta", 5).expect("search").is_empty());
        assert_eq!(store.search("bbbb", "beta", 5).expect("search").len(), 1);
    }
}
