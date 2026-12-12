//! Baseline regression comparison and the `trustworthy_evals.json` filter.
//!
//! A *baseline* is a previous run serialized with `--format json`. Comparing the
//! current run against it surfaces cases that used to pass and now fail — the
//! CI-blocking signal (`Action Required`). The optional `trustworthy_evals.json`
//! is the flaky filter: only listed cases are considered, so a known-noisy case
//! cannot spuriously block a change.

use std::path::Path;

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::report::SuiteReport;

/// Conventional file name of the trustworthy-case filter, resolved inside the
/// suite directory.
pub const TRUSTWORTHY_FILE: &str = "trustworthy_evals.json";

/// The outcome of one case recorded in a baseline report.
#[derive(Debug, Deserialize)]
struct BaselineCase {
    name: String,
    passed: bool,
}

/// A baseline is the same shape `--format json` emits for a whole suite.
#[derive(Debug, Deserialize)]
struct BaselineReport {
    cases: Vec<BaselineCase>,
}

/// The `trustworthy_evals.json` document: an explicit allowlist of case names
/// stable enough to gate CI.
#[derive(Debug, Default, Deserialize)]
struct TrustworthyFile {
    #[serde(default)]
    cases: Vec<String>,
}

/// The result of comparing a baseline run against the current run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison {
    /// Trustworthy cases present in both runs and therefore compared.
    pub considered: usize,
    /// Cases that passed in the baseline and fail now — the CI blocker.
    pub regressions: Vec<String>,
    /// Cases that failed in the baseline and pass now (informational).
    pub recovered: Vec<String>,
}

impl Comparison {
    /// Whether the comparison demands action (any regression). CI exits non-zero.
    pub fn has_action_required(&self) -> bool {
        !self.regressions.is_empty()
    }

    /// Render the comparison as a short Markdown block. Carries the literal
    /// `Action Required` marker when a regression is present so a caller can
    /// grep for it, mirroring the reference CI pipeline.
    pub fn render_markdown(&self) -> String {
        if self.regressions.is_empty() {
            return format!(
                "No eval regressions detected ({} trustworthy case{} compared).",
                self.considered,
                if self.considered == 1 { "" } else { "s" }
            );
        }

        let mut out = String::new();
        out.push_str("### Action Required: Eval Regressions Detected\n\n");
        out.push_str(
            "The following trustworthy evaluations passed on the baseline but fail now:\n\n",
        );
        for name in &self.regressions {
            out.push_str(&format!("- {name}\n"));
        }
        out.push_str("\nAddress these regressions before merging.");
        out
    }
}

/// True when `name` is selected by the filter; an empty filter selects everything.
fn is_trustworthy(name: &str, trustworthy: &[String]) -> bool {
    trustworthy.is_empty() || trustworthy.iter().any(|t| t == name)
}

/// Compare the current report against a baseline JSON report, restricted to the
/// trustworthy filter. A case missing from the baseline is not compared (there is
/// nothing to have regressed from) and is excluded from `considered`.
pub fn compare(
    baseline_json: &str,
    current: &SuiteReport,
    trustworthy: &[String],
) -> Result<Comparison> {
    let baseline: BaselineReport =
        serde_json::from_str(baseline_json).context("parsing baseline eval report")?;

    let mut considered = 0usize;
    let mut regressions = Vec::new();
    let mut recovered = Vec::new();

    for case in &current.cases {
        if !is_trustworthy(&case.name, trustworthy) {
            continue;
        }
        let Some(previous) = baseline.cases.iter().find(|b| b.name == case.name) else {
            continue;
        };
        considered += 1;
        let now = case.passed();
        if previous.passed && !now {
            regressions.push(case.name.clone());
        } else if !previous.passed && now {
            recovered.push(case.name.clone());
        }
    }

    Ok(Comparison {
        considered,
        regressions,
        recovered,
    })
}

/// Load the trustworthy filter from an explicit path. A missing file yields an
/// empty filter (every case is considered).
pub fn load_trustworthy(path: &Path) -> Result<Vec<String>> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("reading trustworthy eval filter {}", path.display()))?;
    let file: TrustworthyFile = serde_json::from_str(&raw)
        .with_context(|| format!("parsing trustworthy eval filter {}", path.display()))?;
    Ok(file.cases)
}

/// Load the trustworthy filter from `<suite_dir>/trustworthy_evals.json`.
pub fn load_trustworthy_for_suite(suite_dir: &Path) -> Result<Vec<String>> {
    load_trustworthy(&suite_dir.join(TRUSTWORTHY_FILE))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::CaseReport;

    fn case(name: &str, passed: bool) -> CaseReport {
        CaseReport {
            name: name.to_string(),
            source: format!("{name}.json"),
            grades: vec![],
            error: if passed { None } else { Some("boom".into()) },
            input_tokens: 0,
            output_tokens: 0,
            duration_ms: 0,
        }
    }

    fn suite(cases: Vec<CaseReport>) -> SuiteReport {
        SuiteReport {
            cases,
            suite_dir: "evals".to_string(),
            mode: "replay".to_string(),
            duration_ms: 0,
        }
    }

    const BASELINE: &str = r#"{
        "cases": [
            {"name": "a", "passed": true},
            {"name": "b", "passed": false},
            {"name": "c", "passed": true}
        ]
    }"#;

    #[test]
    fn passing_baseline_case_that_now_fails_is_a_regression() {
        let current = suite(vec![case("a", false), case("b", false), case("c", true)]);
        let cmp = compare(BASELINE, &current, &[]).unwrap();
        assert_eq!(cmp.considered, 3);
        assert_eq!(cmp.regressions, vec!["a".to_string()]);
        assert!(cmp.recovered.is_empty());
        assert!(cmp.has_action_required());
    }

    #[test]
    fn failing_baseline_case_that_now_passes_is_recovered() {
        let current = suite(vec![case("a", true), case("b", true), case("c", true)]);
        let cmp = compare(BASELINE, &current, &[]).unwrap();
        assert!(cmp.regressions.is_empty());
        assert_eq!(cmp.recovered, vec!["b".to_string()]);
        assert!(!cmp.has_action_required());
    }

    #[test]
    fn trustworthy_filter_scopes_the_comparison() {
        // Only "c" is trustworthy, so a failing "a" must not block CI.
        let current = suite(vec![case("a", false), case("c", true)]);
        let cmp = compare(BASELINE, &current, &["c".to_string()]).unwrap();
        assert_eq!(cmp.considered, 1);
        assert!(cmp.regressions.is_empty());
        assert!(!cmp.has_action_required());
    }

    #[test]
    fn missing_baseline_case_is_not_compared() {
        let current = suite(vec![case("a", true), case("brand-new", false)]);
        let cmp = compare(BASELINE, &current, &[]).unwrap();
        assert_eq!(cmp.considered, 1, "only the shared case is compared");
        assert!(cmp.regressions.is_empty());
    }

    #[test]
    fn render_markdown_marks_action_required_only_on_regression() {
        let regressing = compare(BASELINE, &suite(vec![case("a", false)]), &[]).unwrap();
        let md = regressing.render_markdown();
        assert!(md.contains("Action Required"), "got: {md}");
        assert!(md.contains("- a"));

        let clean = compare(BASELINE, &suite(vec![case("a", true)]), &[]).unwrap();
        assert!(!clean.render_markdown().contains("Action Required"));
    }

    #[test]
    fn load_trustworthy_missing_file_is_empty_and_reads_cases() {
        let dir = tempfile::tempdir().unwrap();
        assert!(
            load_trustworthy(&dir.path().join("absent.json"))
                .unwrap()
                .is_empty()
        );

        let path = dir.path().join(TRUSTWORTHY_FILE);
        std::fs::write(&path, r#"{"cases": ["a", "b"]}"#).unwrap();
        assert_eq!(load_trustworthy(&path).unwrap(), vec!["a", "b"]);
    }
}
