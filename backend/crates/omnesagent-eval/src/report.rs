//! Pass/fail aggregation and rendering.

use crate::grader::GradeResult;

/// Collapse embedded newlines so a multi-line detail (e.g. a regex parse error)
/// cannot break the table's one-line-per-check layout.
fn one_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

/// The result of running a single eval case.
#[derive(Debug)]
pub struct CaseReport {
    /// The trace's `model_name` (the fixture's stem when the trace never parsed).
    pub name: String,
    /// The fixture file name the case came from.
    pub source: String,
    /// Per-check grades.
    pub grades: Vec<GradeResult>,
    /// Set if the run itself errored (e.g. trace exhausted, fixture unparseable) — counts as a failure.
    pub error: Option<String>,
    /// Accumulated input tokens reported by the provider (0 when the case never ran).
    pub input_tokens: u64,
    /// Accumulated output tokens reported by the provider (0 when the case never ran).
    pub output_tokens: u64,
    /// Wall-clock duration of the case run in milliseconds.
    pub duration_ms: u64,
}

impl CaseReport {
    /// A case passes when it ran without error and every check passed.
    pub fn passed(&self) -> bool {
        self.error.is_none() && self.grades.iter().all(|g| g.passed)
    }

    fn checks_passed(&self) -> usize {
        self.grades.iter().filter(|g| g.passed).count()
    }
}

/// Aggregated results for a whole suite.
#[derive(Debug)]
pub struct SuiteReport {
    pub cases: Vec<CaseReport>,
    /// The suite directory the fixtures were loaded from.
    pub suite_dir: String,
    /// The execution mode the suite ran under (`replay` today).
    pub mode: String,
    /// Wall-clock duration of the whole suite run in milliseconds.
    pub duration_ms: u64,
}

impl SuiteReport {
    pub fn passed_count(&self) -> usize {
        self.cases.iter().filter(|c| c.passed()).count()
    }

    pub fn failed_count(&self) -> usize {
        self.cases.len() - self.passed_count()
    }

    pub fn all_passed(&self) -> bool {
        self.cases.iter().all(CaseReport::passed)
    }

    pub fn total_input_tokens(&self) -> u64 {
        self.cases.iter().map(|c| c.input_tokens).sum()
    }

    pub fn total_output_tokens(&self) -> u64 {
        self.cases.iter().map(|c| c.output_tokens).sum()
    }

    /// Render a human-readable table. Statuses are ASCII (`[OK]`/`[FAIL]`) so the
    /// report survives legacy console codepages. Failing checks are listed
    /// beneath their case.
    pub fn render_table(&self) -> String {
        let mut s = String::new();
        s.push_str(&format!(
            "\n  eval suite: {}  |  mode: {}\n\n",
            self.suite_dir, self.mode
        ));
        for case in &self.cases {
            let status = if case.passed() { "[OK]" } else { "[FAIL]" };
            if let Some(err) = &case.error {
                s.push_str(&format!(
                    "  {status:<6} {} ({})  —  run error: {}\n",
                    case.name,
                    case.source,
                    one_line(err)
                ));
                continue;
            }
            s.push_str(&format!(
                "  {status:<6} {} ({})  {}/{} checks  {}+{} tok  {} ms\n",
                case.name,
                case.source,
                case.checks_passed(),
                case.grades.len(),
                case.input_tokens,
                case.output_tokens,
                case.duration_ms
            ));
            for g in case.grades.iter().filter(|g| !g.passed) {
                s.push_str(&format!(
                    "      FAIL {}: {}\n",
                    g.check,
                    one_line(&g.detail)
                ));
            }
        }
        s.push('\n');
        s.push_str(&format!(
            "  {}/{} cases passed  |  {} in / {} out tok  |  {} ms",
            self.passed_count(),
            self.cases.len(),
            self.total_input_tokens(),
            self.total_output_tokens(),
            self.duration_ms
        ));
        if self.all_passed() {
            s.push_str("  [OK]\n");
        } else {
            s.push_str(&format!("  ({} failed)\n", self.failed_count()));
        }
        s
    }

    /// Render the report as pretty JSON for machine consumption / CI artifacts.
    pub fn to_json(&self) -> String {
        let cases: Vec<serde_json::Value> = self
            .cases
            .iter()
            .map(|c| {
                serde_json::json!({
                    "name": c.name,
                    "source": c.source,
                    "passed": c.passed(),
                    "error": c.error,
                    "input_tokens": c.input_tokens,
                    "output_tokens": c.output_tokens,
                    "duration_ms": c.duration_ms,
                    "grades": c.grades,
                })
            })
            .collect();

        let value = serde_json::json!({
            "suite_dir": self.suite_dir,
            "mode": self.mode,
            "passed": self.passed_count(),
            "failed": self.failed_count(),
            "total": self.cases.len(),
            "all_passed": self.all_passed(),
            "input_tokens": self.total_input_tokens(),
            "output_tokens": self.total_output_tokens(),
            "duration_ms": self.duration_ms,
            "cases": cases,
        });
        serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grade(check: &str, passed: bool, detail: &str) -> GradeResult {
        GradeResult {
            check: check.to_string(),
            passed,
            detail: detail.to_string(),
        }
    }

    fn case(name: &str, grades: Vec<GradeResult>, error: Option<&str>) -> CaseReport {
        CaseReport {
            name: name.to_string(),
            source: "fixture.json".to_string(),
            grades,
            error: error.map(str::to_string),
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

    #[test]
    fn case_passes_only_when_no_error_and_all_checks_pass() {
        assert!(
            case(
                "a",
                vec![grade("c1", true, ""), grade("c2", true, "")],
                None
            )
            .passed()
        );
        // One failing check fails the case.
        assert!(
            !case(
                "a",
                vec![grade("c1", true, ""), grade("c2", false, "")],
                None
            )
            .passed()
        );
        // A run error fails the case even when every check passed.
        assert!(!case("a", vec![grade("c1", true, "")], Some("trace exhausted")).passed());
        // No checks and no error passes vacuously.
        assert!(case("a", vec![], None).passed());
    }

    #[test]
    fn suite_counts_reflect_per_case_pass_fail() {
        let suite = suite(vec![
            case("ok", vec![grade("c", true, "")], None),
            case("bad", vec![grade("c", false, "")], None),
            case("err", vec![], Some("boom")),
        ]);
        assert_eq!(suite.passed_count(), 1);
        assert_eq!(suite.failed_count(), 2);
        assert!(!suite.all_passed());
    }

    #[test]
    fn empty_suite_passes_vacuously() {
        let suite = suite(vec![]);
        assert_eq!(suite.passed_count(), 0);
        assert_eq!(suite.failed_count(), 0);
        assert!(suite.all_passed());
    }

    #[test]
    fn render_table_marks_failures_and_lists_failing_checks() {
        let suite = suite(vec![
            case("ok", vec![grade("c", true, "")], None),
            case(
                "bad",
                vec![grade("response_contains", false, "not found")],
                None,
            ),
        ]);
        let table = suite.render_table();
        // Statuses are ASCII so the report survives legacy console codepages.
        assert!(table.contains("[OK]   ok"), "got: {table}");
        assert!(table.contains("[FAIL] bad"), "got: {table}");
        assert!(!table.contains('\u{2713}'), "no non-ASCII glyphs");
        assert!(table.contains("FAIL response_contains: not found"));
        assert!(table.contains("1/2 cases passed"));
        assert!(table.contains("(1 failed)"));
    }

    #[test]
    fn render_table_reports_run_errors() {
        let suite = suite(vec![case("err", vec![], Some("trace exhausted"))]);
        let table = suite.render_table();
        assert!(table.contains("run error: trace exhausted"));
    }

    #[test]
    fn render_table_collapses_multiline_details() {
        // A regex parse error embeds newlines; the table must stay one line per check.
        let suite = suite(vec![case(
            "bad",
            vec![grade(
                "response_matches",
                false,
                "invalid regex: error\nunclosed group\n^",
            )],
            None,
        )]);
        let table = suite.render_table();
        assert!(table.contains("FAIL response_matches: invalid regex: error unclosed group ^"));
        let failing_lines = table
            .lines()
            .filter(|l| l.trim_start().starts_with("FAIL "))
            .count();
        assert_eq!(failing_lines, 1, "got:\n{table}");
    }

    #[test]
    fn render_table_shows_run_context_and_usage() {
        let mut c = case("ok", vec![grade("c", true, "")], None);
        c.input_tokens = 80;
        c.output_tokens = 25;
        c.duration_ms = 12;
        let suite = SuiteReport {
            cases: vec![c],
            suite_dir: "target/eval-manual/x".to_string(),
            mode: "replay".to_string(),
            duration_ms: 34,
        };
        let table = suite.render_table();
        assert!(table.contains("eval suite: target/eval-manual/x"));
        assert!(table.contains("mode: replay"));
        assert!(table.contains("80+25 tok"));
        assert!(table.contains("12 ms"));
        assert!(table.contains("80 in / 25 out tok"));
        assert!(table.contains("34 ms"));
    }

    #[test]
    fn to_json_serializes_aggregate_and_cases() {
        let suite = suite(vec![
            case("ok", vec![grade("c", true, "")], None),
            case("bad", vec![grade("c", false, "")], None),
        ]);
        let json: serde_json::Value = serde_json::from_str(&suite.to_json()).unwrap();
        assert_eq!(json["passed"].as_u64(), Some(1));
        assert_eq!(json["failed"].as_u64(), Some(1));
        assert_eq!(json["total"].as_u64(), Some(2));
        assert_eq!(json["all_passed"].as_bool(), Some(false));
        assert_eq!(json["cases"].as_array().unwrap().len(), 2);
        assert_eq!(json["cases"][0]["name"].as_str(), Some("ok"));
        assert_eq!(json["cases"][0]["passed"].as_bool(), Some(true));
    }

    #[test]
    fn to_json_includes_run_context_and_usage() {
        let mut c = case("ok", vec![grade("c", true, "")], None);
        c.input_tokens = 80;
        c.output_tokens = 25;
        c.duration_ms = 12;
        let suite = SuiteReport {
            cases: vec![c],
            suite_dir: "evals".to_string(),
            mode: "replay".to_string(),
            duration_ms: 34,
        };
        let json: serde_json::Value = serde_json::from_str(&suite.to_json()).unwrap();
        assert_eq!(json["suite_dir"].as_str(), Some("evals"));
        assert_eq!(json["mode"].as_str(), Some("replay"));
        assert_eq!(json["input_tokens"].as_u64(), Some(80));
        assert_eq!(json["output_tokens"].as_u64(), Some(25));
        assert_eq!(json["duration_ms"].as_u64(), Some(34));
        assert_eq!(json["cases"][0]["input_tokens"].as_u64(), Some(80));
        assert_eq!(json["cases"][0]["output_tokens"].as_u64(), Some(25));
        assert_eq!(json["cases"][0]["duration_ms"].as_u64(), Some(12));
    }
}
