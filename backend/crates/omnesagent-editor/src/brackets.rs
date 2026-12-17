//! Bracket-pair matching and nesting-depth colorization (Ф8 + R5 from rokartur/rscode).

use serde::{Deserialize, Serialize};

/// A single bracket span with its 0-based nesting depth for rainbow colorization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BracketSpan {
    pub byte_offset: usize,
    pub depth: usize,
    pub mismatched: bool,
}

fn matching_open(close: u8) -> Option<u8> {
    match close {
        b')' => Some(b'('),
        b']' => Some(b'['),
        b'}' => Some(b'{'),
        _ => None,
    }
}

/// Scan `text` for `()`, `[]`, `{}` pairs (ignoring string literals and `//` comments),
/// returning nesting-depth spans and marking unmatched delimiters.
#[must_use]
pub fn bracket_color_spans(text: &str) -> Vec<BracketSpan> {
    let bytes = text.as_bytes();
    let mut stack: Vec<(u8, usize, usize)> = Vec::new();
    let mut spans = Vec::new();
    let mut i = 0;
    let mut in_string: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = in_string {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                in_string = None;
            }
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'"' || b == b'\'' {
            in_string = Some(b);
            i += 1;
            continue;
        }
        match b {
            b'(' | b'[' | b'{' => {
                let depth = stack.len();
                let span_idx = spans.len();
                stack.push((b, depth, span_idx));
                spans.push(BracketSpan {
                    byte_offset: i,
                    depth,
                    mismatched: false,
                });
            }
            b')' | b']' | b'}' => {
                let expected = matching_open(b);
                if let Some((open, depth, _)) = stack.last().copied()
                    && Some(open) == expected
                {
                    stack.pop();
                    spans.push(BracketSpan {
                        byte_offset: i,
                        depth,
                        mismatched: false,
                    });
                } else {
                    spans.push(BracketSpan {
                        byte_offset: i,
                        depth: 0,
                        mismatched: true,
                    });
                }
            }
            _ => {}
        }
        i += 1;
    }

    for (_, _, span_idx) in stack {
        spans[span_idx].mismatched = true;
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bracket_spans_assign_depth_and_flag_mismatches() {
        let spans = bracket_color_spans("fn f(a: Vec<usize>) { let s = \"(\"; [1] }");
        assert!(spans.iter().all(|s| !s.mismatched));
        assert_eq!(spans.len(), 6);
        assert_eq!(spans[0].depth, 0); // (
        assert_eq!(spans[2].depth, 0); // {
        assert_eq!(spans[3].depth, 1); // [

        let bad = bracket_color_spans("fn g( { )");
        assert!(bad.iter().any(|s| s.mismatched));
    }
}
