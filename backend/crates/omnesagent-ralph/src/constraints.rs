//! Floor guard: the `CONSTRAINTS.md` quality floor checked before an optimization
//! candidate is promoted (Ф-I5.6).
//!
//! `CONSTRAINTS.md` records each measured dimension as a *ratchet*: today's value
//! plus the direction the number must not move against — `must not fall` for
//! higher-is-better metrics (the test count), `must not grow` for lower-is-better
//! ones (clippy warnings, binary size, latency). Ralph Optimize measures those
//! dimensions through its evaluator and consults this guard before it commits a
//! `keep`, so an experiment cannot buy a better score by lowering the project's
//! quality bar.
//!
//! The contract follows `agent-skills/constraint-driven-development`
//! (`references/floor-guard.md`): tightening the bar is silent, loosening it is
//! loud. This module is the loud half; the silent half is "a candidate that only
//! tightens produces no violation".

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use thiserror::Error;

/// Canonical floor file, resolved from the repo root at guard time.
pub const CONSTRAINTS_FILE: &str = "CONSTRAINTS.md";

/// Direction a ratcheted metric must not move against.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FloorDirection {
    /// Higher is better: the value must not fall below the baseline.
    MustNotFall,
    /// Lower is better: the value must not grow above the baseline.
    MustNotGrow,
}

impl FloorDirection {
    /// Lower-case token used in violation messages.
    pub fn as_str(self) -> &'static str {
        match self {
            FloorDirection::MustNotFall => "must not fall",
            FloorDirection::MustNotGrow => "must not grow",
        }
    }

    /// Whether `candidate` still satisfies the floor recorded as `baseline`.
    pub fn holds(self, baseline: f64, candidate: f64) -> bool {
        match self {
            FloorDirection::MustNotFall => candidate >= baseline,
            FloorDirection::MustNotGrow => candidate <= baseline,
        }
    }
}

/// One ratcheted dimension parsed from `CONSTRAINTS.md`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FloorMetric {
    /// Metric key (the table's first cell), matched against the evaluator's
    /// `name=value` tokens.
    pub name: String,
    /// Recorded baseline: the project's value when the ratchet was set.
    pub baseline: f64,
    pub direction: FloorDirection,
}

/// A measured value that crossed its floor.
#[derive(Debug, Clone, PartialEq)]
pub struct FloorViolation {
    pub name: String,
    pub baseline: f64,
    pub measured: f64,
    pub direction: FloorDirection,
}

impl std::fmt::Display for FloorViolation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "floor: {} = {} ({} baseline {})",
            self.name,
            self.measured,
            self.direction.as_str(),
            self.baseline,
        )
    }
}

#[derive(Debug, Error)]
pub enum ConstraintError {
    #[error("failed to read constraints file '{path}': {source}")]
    Read {
        path: String,
        #[source]
        source: std::io::Error,
    },
}

/// Parse the ratcheted metrics from the `CONSTRAINTS.md` tables.
///
/// A row qualifies only when its third cell names a direction
/// (`must not fall` / `must not grow`) and its second cell carries a number, so
/// the prose and "Checked by" tables are ignored. The metric key is the first
/// cell, trimmed; unit suffixes (`%`, `MB`, `ms`) are dropped.
pub fn parse_floor_metrics(markdown: &str) -> Vec<FloorMetric> {
    let mut metrics = Vec::new();
    for line in markdown.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('|') {
            continue;
        }
        let cells: Vec<&str> = trimmed
            .trim_matches('|')
            .split('|')
            .map(str::trim)
            .collect();
        if cells.len() < 3 {
            continue;
        }
        let name = cells[0];
        if name.is_empty() || name.eq_ignore_ascii_case("metric") || name.starts_with("---") {
            continue; // header or separator row
        }
        let Some(direction) = parse_direction(cells[2]) else {
            continue;
        };
        let Some(baseline) = first_number(cells[1]) else {
            continue;
        };
        metrics.push(FloorMetric {
            name: name.to_string(),
            baseline,
            direction,
        });
    }
    metrics
}

/// Read and parse the floor metrics from a `CONSTRAINTS.md` file.
pub fn load_floor_metrics(path: &Path) -> Result<Vec<FloorMetric>, ConstraintError> {
    let text = std::fs::read_to_string(path).map_err(|source| ConstraintError::Read {
        path: path.display().to_string(),
        source,
    })?;
    Ok(parse_floor_metrics(&text))
}

/// Report every `metric` whose measured value crossed its floor.
///
/// A metric with no measurement is skipped: the guard blocks only on evidence,
/// so a dimension the evaluator did not report stays an aspiration rather than a
/// false failure.
pub fn floor_violations(
    metrics: &[FloorMetric],
    measured: &HashMap<String, f64>,
) -> Vec<FloorViolation> {
    metrics
        .iter()
        .filter_map(|metric| {
            let value = *measured.get(&metric.name)?;
            if metric.direction.holds(metric.baseline, value) {
                None
            } else {
                Some(FloorViolation {
                    name: metric.name.clone(),
                    baseline: metric.baseline,
                    measured: value,
                    direction: metric.direction,
                })
            }
        })
        .collect()
}

/// Join violations into a single one-line reason for a `results.tsv` row.
pub fn summarize_violations(violations: &[FloorViolation]) -> String {
    violations
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("; ")
}

/// Extract every `name=value` measurement token from evaluator output.
///
/// The evaluator reports the optimized metric and the ratcheted dimensions on
/// the same stream (`score=0.80 clippy_warnings=0 test_count=10254`), so the
/// floor guard can read them without a second run. The last value wins when a
/// key repeats, matching "the tail is the truth".
pub fn parse_measurements(output: &str) -> HashMap<String, f64> {
    let mut measured = HashMap::new();
    let is_token =
        |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '=' || c == '.' || c == '-';
    for raw in output.split(|c: char| !is_token(c)) {
        let Some((key, value)) = raw.split_once('=') else {
            continue;
        };
        let valid_key = !key.is_empty()
            && key
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        let Ok(parsed) = value.parse::<f64>() else {
            continue;
        };
        if valid_key {
            measured.insert(key.to_string(), parsed);
        }
    }
    measured
}

/// Map a direction cell to its enum value, or `None` for prose cells.
fn parse_direction(cell: &str) -> Option<FloorDirection> {
    let lower = cell.to_ascii_lowercase();
    if lower.contains("must not grow")
        || lower.contains("must not exceed")
        || lower.contains("must not rise")
        || lower.contains("no more than")
    {
        Some(FloorDirection::MustNotGrow)
    } else if lower.contains("must not fall")
        || lower.contains("must not drop")
        || lower.contains("must not decrease")
        || lower.contains("no less than")
    {
        Some(FloorDirection::MustNotFall)
    } else {
        None
    }
}

/// The first decimal number in `cell`, with any unit suffix ignored.
fn first_number(cell: &str) -> Option<f64> {
    let start = cell.find(|c: char| c.is_ascii_digit())?;
    let rest = &cell[start..];
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(rest.len());
    rest[..end].parse::<f64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
# Constraints

## Enforced with numbers

| Dimension | Rule | Checked by | Runs at |
|-----------|------|-----------|---------|
| Lint | Zero errors | `clippy` | every edit |

## Measured, not yet enforced

| Metric | Today | Direction |
|--------|-------|-----------|
| clippy_warnings | 0 | must not grow |
| test_count | 10254 | must not fall |
| binary_size_mb | 20 MB | must not grow |
";

    #[test]
    fn parses_ratchet_rows_and_ignores_prose_tables() {
        let metrics = parse_floor_metrics(SAMPLE);
        assert_eq!(metrics.len(), 3);
        assert_eq!(metrics[0].name, "clippy_warnings");
        assert_eq!(metrics[0].baseline, 0.0);
        assert_eq!(metrics[0].direction, FloorDirection::MustNotGrow);
        assert_eq!(metrics[1].name, "test_count");
        assert_eq!(metrics[1].baseline, 10254.0);
        assert_eq!(metrics[1].direction, FloorDirection::MustNotFall);
        // Unit suffix is dropped.
        assert_eq!(metrics[2].baseline, 20.0);
    }

    #[test]
    fn direction_holds_matches_the_ratchet() {
        assert!(FloorDirection::MustNotFall.holds(10.0, 10.0));
        assert!(FloorDirection::MustNotFall.holds(10.0, 11.0));
        assert!(!FloorDirection::MustNotFall.holds(10.0, 9.0));

        assert!(FloorDirection::MustNotGrow.holds(10.0, 10.0));
        assert!(FloorDirection::MustNotGrow.holds(10.0, 9.0));
        assert!(!FloorDirection::MustNotGrow.holds(10.0, 11.0));
    }

    #[test]
    fn floor_violation_only_for_measured_metrics() {
        let metrics = parse_floor_metrics(SAMPLE);

        // A run that lowered the test count is loud; the untouched dims are quiet.
        let measured = HashMap::from([
            ("clippy_warnings".to_string(), 0.0),
            ("test_count".to_string(), 10250.0),
        ]);
        let violations = floor_violations(&metrics, &measured);
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].name, "test_count");
        assert_eq!(violations[0].baseline, 10254.0);
        assert_eq!(violations[0].measured, 10250.0);

        // Nothing measured -> nothing blocked.
        assert!(floor_violations(&metrics, &HashMap::new()).is_empty());

        // Tightening the bar is silent.
        let better = HashMap::from([("clippy_warnings".to_string(), 0.0)]);
        assert!(floor_violations(&metrics, &better).is_empty());
    }

    #[test]
    fn summary_joins_violations_into_one_line() {
        let violations = vec![
            FloorViolation {
                name: "clippy_warnings".to_string(),
                baseline: 0.0,
                measured: 3.0,
                direction: FloorDirection::MustNotGrow,
            },
            FloorViolation {
                name: "test_count".to_string(),
                baseline: 10254.0,
                measured: 10200.0,
                direction: FloorDirection::MustNotFall,
            },
        ];
        let summary = summarize_violations(&violations);
        assert!(!summary.contains('\n'));
        assert!(summary.contains("clippy_warnings = 3"));
        assert!(summary.contains("test_count = 10200"));
    }

    #[test]
    fn load_missing_file_is_an_error() {
        let err = load_floor_metrics(Path::new("definitely/missing/CONSTRAINTS.md"));
        assert!(matches!(err, Err(ConstraintError::Read { .. })));
    }

    #[test]
    fn parse_measurements_reads_named_tokens() {
        let measured = parse_measurements(
            "noise\nscore=0.80 clippy_warnings=0\ntest_count=10254 latency_ms=31.2\n",
        );
        assert_eq!(measured.get("score"), Some(&0.80));
        assert_eq!(measured.get("clippy_warnings"), Some(&0.0));
        assert_eq!(measured.get("test_count"), Some(&10254.0));
        assert_eq!(measured.get("latency_ms"), Some(&31.2));

        // A repeated key keeps the last value; non-numeric and bare keys are ignored.
        let repeated = parse_measurements("x=1 x=2 flag=yes =5 a-b=3");
        assert_eq!(repeated.get("x"), Some(&2.0));
        assert_eq!(repeated.len(), 1);
    }

    #[test]
    fn repo_constraints_parse_into_the_expected_ratchets() {
        // Tie the parser to the canonical file so a reformatted table or a
        // renamed metric is caught at test time, not silently at guard time.
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..")
            .join(CONSTRAINTS_FILE);
        let metrics = load_floor_metrics(&path).expect("repo CONSTRAINTS.md should load");
        let by_name: HashMap<&str, &FloorMetric> =
            metrics.iter().map(|m| (m.name.as_str(), m)).collect();

        assert_eq!(
            by_name.get("clippy_warnings").map(|m| m.direction),
            Some(FloorDirection::MustNotGrow)
        );
        assert_eq!(
            by_name.get("test_count").map(|m| m.direction),
            Some(FloorDirection::MustNotFall)
        );
        assert_eq!(
            by_name.get("binary_size_mb").map(|m| m.direction),
            Some(FloorDirection::MustNotGrow)
        );
    }

    #[test]
    fn measurements_feed_the_floor_guard_end_to_end() {
        let metrics = parse_floor_metrics(SAMPLE);
        let measured =
            parse_measurements("score=0.81 test_count=10000 clippy_warnings=0 binary_size_mb=21");
        let violations = floor_violations(&metrics, &measured);
        let names: Vec<&str> = violations.iter().map(|v| v.name.as_str()).collect();
        // test_count fell below the ratchet and binary_size_mb grew above it.
        assert_eq!(names, vec!["test_count", "binary_size_mb"]);
    }
}
