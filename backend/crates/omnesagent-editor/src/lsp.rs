//! LSP document diagnostics/hover/completion store (Ф5) and latest-wins syntax version gate (R3).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

/// Diagnostic severity matching LSP specification (1=Error, 2=Warning, 3=Info, 4=Hint).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LspSeverity {
    Error,
    Warning,
    Information,
    Hint,
}

/// Single diagnostic attached to a buffer URI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LspDiagnostic {
    pub line: u32,
    pub col: u32,
    pub end_line: u32,
    pub end_col: u32,
    pub severity: LspSeverity,
    pub message: String,
    #[serde(default)]
    pub source: Option<String>,
}

/// Completion suggestion returned by a language server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LspCompletionItem {
    pub label: String,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub insert_text: Option<String>,
}

/// Stores per-URI diagnostics and synced document versions for LSP servers (Rust/Dart/TS/Python).
#[derive(Debug, Default)]
pub struct LspDocumentStore {
    diagnostics: HashMap<String, Vec<LspDiagnostic>>,
    versions: HashMap<String, u64>,
}

impl LspDocumentStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a synchronized document version for `uri`.
    pub fn set_version(&mut self, uri: impl Into<String>, version: u64) {
        self.versions.insert(uri.into(), version);
    }

    /// Replace published diagnostics for `uri` (from `textDocument/publishDiagnostics`).
    pub fn publish_diagnostics(&mut self, uri: impl Into<String>, items: Vec<LspDiagnostic>) {
        self.diagnostics.insert(uri.into(), items);
    }

    /// Retrieve current diagnostics for `uri`.
    #[must_use]
    pub fn diagnostics_for(&self, uri: &str) -> &[LspDiagnostic] {
        self.diagnostics.get(uri).map_or(&[], Vec::as_slice)
    }

    /// Retrieve last synced version for `uri`.
    #[must_use]
    pub fn version_for(&self, uri: &str) -> Option<u64> {
        self.versions.get(uri).copied()
    }
}

/// Latest-wins version gate for background WASM/tree-sitter parsing (R3 from `rokartur/rscode`):
/// background parse tasks check [`Self::is_stale`] before publishing tokens so stale trees
/// never overwrite newer edits on the main thread.
pub struct SyntaxVersionGate {
    latest: AtomicU64,
}

impl SyntaxVersionGate {
    #[must_use]
    pub fn new(initial: u64) -> Self {
        Self {
            latest: AtomicU64::new(initial),
        }
    }

    /// Advance the latest document version on an edit (non-blocking).
    pub fn bump(&self) -> u64 {
        self.latest.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Current authoritative version.
    #[must_use]
    pub fn latest(&self) -> u64 {
        self.latest.load(Ordering::SeqCst)
    }

    /// Returns `true` if `parse_version` is older than the latest edit and should be cancelled/dropped.
    #[must_use]
    pub fn is_stale(&self, parse_version: u64) -> bool {
        parse_version < self.latest.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lsp_store_tracks_versions_and_diagnostics() {
        let mut store = LspDocumentStore::new();
        store.set_version("file:///src/main.rs", 5);
        store.publish_diagnostics(
            "file:///src/main.rs",
            vec![LspDiagnostic {
                line: 10,
                col: 4,
                end_line: 10,
                end_col: 12,
                severity: LspSeverity::Error,
                message: "mismatched types".into(),
                source: Some("rust-analyzer".into()),
            }],
        );
        assert_eq!(store.version_for("file:///src/main.rs"), Some(5));
        assert_eq!(store.diagnostics_for("file:///src/main.rs").len(), 1);
    }

    #[test]
    fn syntax_version_gate_cancels_stale_background_parse() {
        let gate = SyntaxVersionGate::new(1);
        assert!(!gate.is_stale(1));
        let v2 = gate.bump();
        assert_eq!(v2, 2);
        assert!(gate.is_stale(1));
        assert!(!gate.is_stale(2));
    }
}
