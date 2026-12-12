//! Ponytail Minimality Review: generates and safely applies delete-lists before commits.
//!
//! Conforms to §2 (#6), §7.2.1, FR-A5 of specification.

use serde::{Deserialize, Serialize};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum MinimalityError {
    #[error("I/O error applying delete-list: {0}")]
    Io(#[from] std::io::Error),
    #[error("Violates carve-out: {0}")]
    CarveOutViolation(String),
}

/// Protected categories that a delete-list must never touch (§7.2.1).
pub const CARVE_OUT_KEYWORDS: &[&str] = &[
    "trust",
    "boundary",
    "auth",
    "sanitize",
    "validate",
    "security",
    "permission",
    "dataloss",
    "data_loss",
    "rollback",
    "transaction",
    "accessibility",
    "a11y",
];

/// A single deletion or simplification proposed by the minimality review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteItem {
    pub file: String,
    pub target_pattern: String,
    pub rationale: String,
}

/// A structured delete-list output by minimality review.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DeleteList {
    pub items: Vec<DeleteItem>,
}

impl DeleteList {
    /// Return whether this delete list has actionable items.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Check whether an item violates any protected carve-outs (§7.2.1).
    pub fn is_carve_out(item: &DeleteItem) -> bool {
        let text_lower = format!("{} {}", item.file, item.rationale).to_lowercase();
        let pattern_lower = item.target_pattern.to_lowercase();

        for &kw in CARVE_OUT_KEYWORDS {
            if text_lower.contains(kw) || pattern_lower.contains(kw) {
                return true;
            }
        }
        false
    }

    /// Filter out any proposed deletions that collide with carve-outs.
    pub fn sanitize_carve_outs(&mut self) -> Vec<DeleteItem> {
        let mut removed = Vec::new();
        self.items.retain(|item| {
            if Self::is_carve_out(item) {
                removed.push(item.clone());
                false
            } else {
                true
            }
        });
        removed
    }

    /// Apply clean line deletions to the specified repository root.
    pub fn apply(&self, root: &Path) -> Result<usize, MinimalityError> {
        let mut applied_count = 0;

        for item in &self.items {
            if Self::is_carve_out(item) {
                continue;
            }

            let file_path = root.join(&item.file);
            if !file_path.exists() {
                continue;
            }

            let content = std::fs::read_to_string(&file_path)?;
            if content.contains(&item.target_pattern) {
                let updated = content.replace(&item.target_pattern, "");
                std::fs::write(&file_path, updated)?;
                applied_count += 1;
            }
        }

        Ok(applied_count)
    }
}

/// Net line-of-code delta of a unified diff: lines added minus lines removed.
///
/// `+++`/`---` file headers are skipped (a deletion still names its file), but
/// inside a hunk every line is content, so an added `+++i` or removed `--- x`
/// is counted as a real change. A negative result means the change deleted more
/// than it added — the Simplicity Criterion's notion of "simpler" (Ф-I5.2).
///
/// Callers compute it on the diff *after* [`DeleteList::sanitize_carve_outs`],
/// so a removed security boundary never registers as a simplification.
pub fn loc_delta(diff: &str) -> i64 {
    let mut added: i64 = 0;
    let mut removed: i64 = 0;
    let mut in_header = false;

    for line in diff.lines() {
        if line.starts_with("diff ") || line.starts_with("index ") {
            in_header = true;
            continue;
        }
        if line.starts_with("@@") {
            in_header = false;
            continue;
        }
        if in_header && (line.starts_with("+++ ") || line.starts_with("--- ")) {
            continue;
        }
        if line.starts_with('+') {
            added += 1;
        } else if line.starts_with('-') {
            removed += 1;
        }
    }

    added - removed
}

/// Simplicity Criterion tie-break (Ф-I5.2): when two candidates tie on the
/// primary metric, the strictly simpler one — the smaller `loc_delta` — wins.
pub fn simplicity_prefers_candidate(incumbent_loc_delta: i64, candidate_loc_delta: i64) -> bool {
    candidate_loc_delta < incumbent_loc_delta
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_carve_out_filtering() {
        let mut dl = DeleteList {
            items: vec![
                DeleteItem {
                    file: "src/util.rs".to_string(),
                    target_pattern: "// unnecessary helper\nfn foo() {}".to_string(),
                    rationale: "Unused abstraction".to_string(),
                },
                DeleteItem {
                    file: "src/auth.rs".to_string(),
                    target_pattern: "fn validate_input() {}".to_string(),
                    rationale: "Security validation boundary".to_string(),
                },
            ],
        };

        let removed = dl.sanitize_carve_outs();
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].file, "src/auth.rs");
        assert_eq!(dl.items.len(), 1);
        assert_eq!(dl.items[0].file, "src/util.rs");
    }

    #[test]
    fn test_apply_delete_list() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("code.rs");
        std::fs::write(&file_path, "line1\nline_to_remove\nline3\n").unwrap();

        let dl = DeleteList {
            items: vec![DeleteItem {
                file: "code.rs".to_string(),
                target_pattern: "line_to_remove\n".to_string(),
                rationale: "Dead code".to_string(),
            }],
        };

        let count = dl.apply(dir.path()).unwrap();
        assert_eq!(count, 1);

        let content = std::fs::read_to_string(&file_path).unwrap();
        assert_eq!(content, "line1\nline3\n");
    }

    #[test]
    fn loc_delta_counts_added_minus_removed_and_skips_headers() {
        let diff = "\
diff --git a/src/lib.rs b/src/lib.rs
index 111..222 100644
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -1,3 +1,3 @@
 context line
-removed one
-removed two
+added one
";
        // Two removed, one added -> -1 (net deletion).
        assert_eq!(loc_delta(diff), -1);
    }

    #[test]
    fn loc_delta_treats_hunk_content_that_looks_like_a_header_as_a_change() {
        // Inside a hunk `+++i` is an added line, not a file header.
        let diff = "\
diff --git a/src/lib.rs b/src/lib.rs
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -1,1 +1,1 @@
-++i
+++i
";
        assert_eq!(loc_delta(diff), 0);
    }

    #[test]
    fn simplicity_tiebreak_prefers_the_net_deletion() {
        // Equal metric: the smaller loc_delta (net deletion) is simpler.
        assert!(simplicity_prefers_candidate(10, -3));
        assert!(simplicity_prefers_candidate(0, -1));
        assert!(!simplicity_prefers_candidate(-3, -3));
        assert!(!simplicity_prefers_candidate(-3, 2));
    }
}
