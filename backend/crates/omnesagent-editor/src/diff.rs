//! Line diff engine, gutter markers, unchanged-region folding, and hunk revert (Ф4 + R5).

use serde::{Deserialize, Serialize};

/// Gutter change marker for a single line in the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GutterMarkerKind {
    Added,
    Modified,
    Deleted,
}

/// A contiguous changed region between `base` and `current` text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffHunk {
    pub old_start: usize,
    pub old_count: usize,
    pub new_start: usize,
    pub new_count: usize,
    pub old_lines: Vec<String>,
    pub new_lines: Vec<String>,
}

/// Collapsible unchanged block between hunks (inspired by `rscode` `diff_editor/unchanged_regions.rs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnchangedRegion {
    pub start_line: usize,
    pub end_line: usize,
}

/// Compute contiguous line-level diff hunks using LCS dynamic programming.
#[must_use]
pub fn compute_line_diff(base: &str, current: &str) -> Vec<DiffHunk> {
    let old: Vec<&str> = base.lines().collect();
    let new: Vec<&str> = current.lines().collect();
    let n = old.len();
    let m = new.len();

    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if old[i] == new[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }

    let mut hunks = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < n || j < m {
        if i < n && j < m && old[i] == new[j] {
            i += 1;
            j += 1;
            continue;
        }
        let old_start = i;
        let new_start = j;
        while i < n || j < m {
            if i < n && j < m && old[i] == new[j] {
                break;
            }
            if i < n && (j == m || dp[i + 1][j] >= dp[i][j + 1]) {
                i += 1;
            } else {
                j += 1;
            }
        }
        hunks.push(DiffHunk {
            old_start,
            old_count: i - old_start,
            new_start,
            new_count: j - new_start,
            old_lines: old[old_start..i].iter().map(|s| (*s).to_string()).collect(),
            new_lines: new[new_start..j].iter().map(|s| (*s).to_string()).collect(),
        });
    }
    hunks
}

/// Compute collapsible unchanged regions leaving `context_lines` around every hunk.
#[must_use]
pub fn compute_unchanged_regions(
    hunks: &[DiffHunk],
    total_new_lines: usize,
    context_lines: usize,
) -> Vec<UnchangedRegion> {
    if total_new_lines == 0 {
        return Vec::new();
    }
    if hunks.is_empty() {
        return vec![UnchangedRegion {
            start_line: 0,
            end_line: total_new_lines,
        }];
    }

    let mut regions = Vec::new();
    let mut cursor = 0usize;
    for hunk in hunks {
        let visible_start = hunk.new_start.saturating_sub(context_lines);
        if visible_start > cursor {
            regions.push(UnchangedRegion {
                start_line: cursor,
                end_line: visible_start,
            });
        }
        cursor = (hunk.new_start + hunk.new_count + context_lines).min(total_new_lines);
    }
    if cursor < total_new_lines {
        regions.push(UnchangedRegion {
            start_line: cursor,
            end_line: total_new_lines,
        });
    }
    regions
}

/// Derive per-line gutter markers for the current buffer from diff hunks.
#[must_use]
pub fn gutter_markers(hunks: &[DiffHunk]) -> Vec<(usize, GutterMarkerKind)> {
    let mut markers = Vec::new();
    for h in hunks {
        if h.new_count == 0 {
            markers.push((h.new_start, GutterMarkerKind::Deleted));
        } else if h.old_count == 0 {
            for line in h.new_start..(h.new_start + h.new_count) {
                markers.push((line, GutterMarkerKind::Added));
            }
        } else {
            for line in h.new_start..(h.new_start + h.new_count) {
                markers.push((line, GutterMarkerKind::Modified));
            }
        }
    }
    markers
}

/// Revert a single diff hunk by index in `current` back to its `base` lines.
#[must_use]
pub fn revert_hunk(base: &str, current: &str, hunk_index: usize) -> Option<String> {
    let hunks = compute_line_diff(base, current);
    let hunk = hunks.get(hunk_index)?;
    let mut lines: Vec<String> = current.lines().map(str::to_string).collect();
    let end = (hunk.new_start + hunk.new_count).min(lines.len());
    lines.splice(hunk.new_start..end, hunk.old_lines.clone());
    Some(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_and_revert_hunk_round_trip() {
        let base = "a\nb\nc\nd\ne\nf\ng";
        let current = "a\nb\nC_MOD\nd\ne\nf\ng";
        let hunks = compute_line_diff(base, current);
        assert_eq!(hunks.len(), 1);
        assert_eq!(gutter_markers(&hunks), vec![(2, GutterMarkerKind::Modified)]);

        let regions = compute_unchanged_regions(&hunks, 7, 1);
        assert_eq!(
            regions,
            vec![
                UnchangedRegion { start_line: 0, end_line: 1 },
                UnchangedRegion { start_line: 4, end_line: 7 },
            ]
        );

        let reverted = revert_hunk(base, current, 0).unwrap();
        assert_eq!(reverted, base);
    }
}
