//! Agent collaboration primitives: BulkEditPreview (R8) and OpenEditor cursor/fold sync (R5).

use crate::diff::{DiffHunk, compute_line_diff};
use serde::{Deserialize, Serialize};

/// Reviewable hunk within a multi-file agent edit proposal.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewableHunk {
    pub index: usize,
    pub hunk: DiffHunk,
    pub accepted: bool,
}

/// Reviewable file proposal inside a [`BulkEditPreview`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileEditProposal {
    pub path: String,
    pub base_content: String,
    pub proposed_content: String,
    pub hunks: Vec<ReviewableHunk>,
}

impl FileEditProposal {
    /// Build a reviewable proposal by diffing `base_content` against `proposed_content`.
    #[must_use]
    pub fn from_contents(
        path: impl Into<String>,
        base_content: impl Into<String>,
        proposed_content: impl Into<String>,
    ) -> Self {
        let base = base_content.into();
        let proposed = proposed_content.into();
        let hunks = compute_line_diff(&base, &proposed)
            .into_iter()
            .enumerate()
            .map(|(index, hunk)| ReviewableHunk {
                index,
                hunk,
                accepted: true,
            })
            .collect();
        Self {
            path: path.into(),
            base_content: base,
            proposed_content: proposed,
            hunks,
        }
    }

    /// Set acceptance state for a single hunk by index.
    pub fn set_hunk_accepted(&mut self, index: usize, accepted: bool) -> bool {
        if let Some(h) = self.hunks.get_mut(index) {
            h.accepted = accepted;
            true
        } else {
            false
        }
    }

    /// Set acceptance state for every hunk in this file.
    pub fn set_all_accepted(&mut self, accepted: bool) {
        for h in &mut self.hunks {
            h.accepted = accepted;
        }
    }

    /// Produce final file text applying only accepted hunks onto `base_content`.
    #[must_use]
    pub fn materialize(&self) -> String {
        let mut lines: Vec<String> = self.base_content.lines().map(str::to_string).collect();
        // Apply from bottom to top so earlier line indices remain valid.
        for item in self.hunks.iter().rev() {
            if !item.accepted {
                continue;
            }
            let start = item.hunk.old_start.min(lines.len());
            let end = (item.hunk.old_start + item.hunk.old_count).min(lines.len());
            lines.splice(start..end, item.hunk.new_lines.clone());
        }
        lines.join("\n")
    }
}

/// Multi-file agent edit preview container (R8, inspired by `rscode` `bulk_edit_preview.rs`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BulkEditPreview {
    pub files: Vec<FileEditProposal>,
}

impl BulkEditPreview {
    #[must_use]
    pub fn new(files: Vec<FileEditProposal>) -> Self {
        Self { files }
    }

    /// Materialize final content for every file in the preview.
    #[must_use]
    pub fn materialize_all(&self) -> Vec<(String, String)> {
        self.files
            .iter()
            .map(|f| (f.path.clone(), f.materialize()))
            .collect()
    }
}

/// Per-view cursor and fold state synchronized against shared `TextModel` edits (R5 `sync_with_model`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenEditorViewState {
    pub cursor_line: usize,
    pub cursor_col: usize,
    pub folds: Vec<(usize, usize)>,
}

impl OpenEditorViewState {
    /// Clamp cursors and folds to the current buffer text so an edit that shortens a line
    /// or removes lines can never leave a cursor out of bounds (rscode#909 invariant).
    pub fn sync_with_model(&mut self, buffer_text: &str) {
        let lines: Vec<&str> = buffer_text.lines().collect();
        if lines.is_empty() {
            self.cursor_line = 0;
            self.cursor_col = 0;
            self.folds.clear();
            return;
        }
        let max_line = lines.len() - 1;
        self.cursor_line = self.cursor_line.min(max_line);
        let max_col = lines[self.cursor_line].chars().count();
        self.cursor_col = self.cursor_col.min(max_col);

        self.folds.retain_mut(|(start, end)| {
            if *start >= max_line {
                return false;
            }
            *end = (*end).min(max_line);
            *end > *start
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bulk_edit_preview_applies_only_accepted_hunks() {
        let base = "line1\nline2\nline3\nline4\nline5";
        let proposed = "LINE1\nline2\nline3\nline4\nLINE5";
        let mut file = FileEditProposal::from_contents("src/lib.rs", base, proposed);
        assert_eq!(file.hunks.len(), 2);

        // Reject first hunk, keep second hunk
        file.set_hunk_accepted(0, false);
        let preview = BulkEditPreview::new(vec![file]);
        let res = preview.materialize_all();
        assert_eq!(res[0].1, "line1\nline2\nline3\nline4\nLINE5");
    }

    #[test]
    fn sync_with_model_clamps_cursor_and_prunes_invalid_folds() {
        let mut view = OpenEditorViewState {
            cursor_line: 10,
            cursor_col: 99,
            folds: vec![(0, 5), (8, 12)],
        };
        view.sync_with_model("short\nabc");
        assert_eq!(view.cursor_line, 1);
        assert_eq!(view.cursor_col, 3);
        assert_eq!(view.folds, vec![(0, 1)]);
    }
}
