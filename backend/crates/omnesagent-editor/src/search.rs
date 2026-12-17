//! Buffer/project search, symbol outline extraction, and breadcrumbs (Ф6 + R5).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Single text match within a file or buffer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchMatch {
    pub path: Option<String>,
    pub line: usize,
    pub col: usize,
    pub line_text: String,
}

/// Extracted structural symbol for outline and breadcrumbs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutlineSymbol {
    pub name: String,
    pub kind: String,
    pub line: usize,
}

/// Search `text` for `query` (optionally case-sensitive).
#[must_use]
pub fn search_in_text(text: &str, query: &str, case_sensitive: bool) -> Vec<SearchMatch> {
    if query.is_empty() {
        return Vec::new();
    }
    let needle = if case_sensitive {
        query.to_string()
    } else {
        query.to_lowercase()
    };

    let mut out = Vec::new();
    for (line_idx, line) in text.lines().enumerate() {
        let hay = if case_sensitive {
            line.to_string()
        } else {
            line.to_lowercase()
        };
        let mut start = 0;
        while let Some(pos) = hay[start..].find(&needle) {
            let col = start + pos;
            out.push(SearchMatch {
                path: None,
                line: line_idx,
                col,
                line_text: line.to_string(),
            });
            start = col + needle.len().max(1);
        }
    }
    out
}

/// Recursively search text files under `root`, skipping `.git`, `target`, and `node_modules`.
#[must_use]
pub fn search_in_directory(
    root: &Path,
    query: &str,
    case_sensitive: bool,
    max_results: usize,
) -> Vec<SearchMatch> {
    if query.is_empty() || max_results == 0 {
        return Vec::new();
    }
    let mut results = Vec::new();
    let mut stack: Vec<PathBuf> = vec![root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if path.is_dir() {
                if matches!(name_str.as_ref(), ".git" | "target" | "node_modules" | "build") {
                    continue;
                }
                stack.push(path);
            } else if let Ok(content) = fs::read_to_string(&path) {
                for mut m in search_in_text(&content, query, case_sensitive) {
                    m.path = Some(path.to_string_lossy().into_owned());
                    results.push(m);
                    if results.len() >= max_results {
                        return results;
                    }
                }
            }
        }
    }
    results
}

/// Extract lightweight outline symbols (`fn`, `struct`, `enum`, `trait`, `class`, `def`) for outline & breadcrumbs.
#[must_use]
pub fn extract_outline_symbols(text: &str) -> Vec<OutlineSymbol> {
    let mut symbols = Vec::new();
    for (line_idx, raw) in text.lines().enumerate() {
        let trimmed = raw.trim_start();
        let rest = trimmed
            .strip_prefix("pub ")
            .or_else(|| trimmed.strip_prefix("pub(crate) "))
            .or_else(|| trimmed.strip_prefix("export "))
            .unwrap_or(trimmed);
        let rest = rest.strip_prefix("async ").unwrap_or(rest);

        for (kw, kind) in [
            ("fn ", "function"),
            ("struct ", "struct"),
            ("enum ", "enum"),
            ("trait ", "trait"),
            ("class ", "class"),
            ("def ", "function"),
            ("function ", "function"),
        ] {
            if let Some(after) = rest.strip_prefix(kw) {
                let name: String = after
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                if !name.is_empty() {
                    symbols.push(OutlineSymbol {
                        name,
                        kind: kind.to_string(),
                        line: line_idx,
                    });
                }
                break;
            }
        }
    }
    symbols
}

/// Return the nearest enclosing outline symbol at or before `line`.
#[must_use]
pub fn breadcrumb_for_line(symbols: &[OutlineSymbol], line: usize) -> Option<&OutlineSymbol> {
    symbols.iter().rev().find(|s| s.line <= line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_and_outline_extract_symbols_and_breadcrumbs() {
        let src = "pub struct Engine {}\npub async fn run_turn() {\n    let x = 1;\n}\n";
        let hits = search_in_text(src, "run_turn", false);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].line, 1);

        let syms = extract_outline_symbols(src);
        assert_eq!(syms.len(), 2);
        assert_eq!(syms[0].name, "Engine");
        assert_eq!(syms[1].name, "run_turn");
        assert_eq!(breadcrumb_for_line(&syms, 2).unwrap().name, "run_turn");
    }
}
