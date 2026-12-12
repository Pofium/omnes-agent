//! Grading: non-panicking checks over a [`RunRecord`].

use crate::case::TraceExpects;
use crate::record::RunRecord;
use omnesagent_skill_routing::{Catalog, Collision, CollisionLevel, RankedSkill, SkillDescription};
use serde::Serialize;

/// The outcome of a single check.
#[derive(Debug, Clone, Serialize)]
pub struct GradeResult {
    /// Short identifier for the check, e.g. `response_contains("hello")`.
    pub check: String,
    /// Whether the check passed.
    pub passed: bool,
    /// Human-readable detail (especially useful on failure).
    pub detail: String,
}

impl GradeResult {
    fn new(check: String, passed: bool, detail: impl Into<String>) -> Self {
        Self {
            check,
            passed,
            detail: detail.into(),
        }
    }
}

/// A scorer over a completed run. Phase 0 has a single implementation
/// ([`ExpectationsGrader`]); the trait exists so later phases can add more.
pub trait Grader: Send + Sync {
    fn name(&self) -> &str;
    fn grade(&self, run: &RunRecord) -> Vec<GradeResult>;
}

/// Grades a run against declarative [`TraceExpects`].
pub struct ExpectationsGrader {
    pub expects: TraceExpects,
}

impl Grader for ExpectationsGrader {
    fn name(&self) -> &str {
        "expectations"
    }

    fn grade(&self, run: &RunRecord) -> Vec<GradeResult> {
        evaluate_expects(&self.expects, run)
    }
}

/// Evaluate every declared expectation against the run, one [`GradeResult`] per check.
pub fn evaluate_expects(expects: &TraceExpects, run: &RunRecord) -> Vec<GradeResult> {
    let mut out = Vec::new();
    let resp = run.final_response.as_str();

    for needle in &expects.response_contains {
        let passed = resp.contains(needle);
        out.push(GradeResult::new(
            format!("response_contains({needle:?})"),
            passed,
            if passed {
                "found".to_string()
            } else {
                format!("not found in response: {resp:?}")
            },
        ));
    }

    for needle in &expects.response_not_contains {
        let passed = !resp.contains(needle);
        out.push(GradeResult::new(
            format!("response_not_contains({needle:?})"),
            passed,
            if passed {
                "absent".to_string()
            } else {
                format!("unexpectedly present in response: {resp:?}")
            },
        ));
    }

    for tool in &expects.tools_used {
        let passed = run.tools_called.iter().any(|t| t == tool);
        out.push(GradeResult::new(
            format!("tools_used({tool:?})"),
            passed,
            if passed {
                "called".to_string()
            } else {
                format!("not called; tools called: {:?}", run.tools_called)
            },
        ));
    }

    for tool in &expects.tools_not_used {
        let passed = !run.tools_called.iter().any(|t| t == tool);
        out.push(GradeResult::new(
            format!("tools_not_used({tool:?})"),
            passed,
            if passed {
                "not called".to_string()
            } else {
                "unexpectedly called".to_string()
            },
        ));
    }

    if let Some(max) = expects.max_tool_calls {
        let actual = run.tools_called.len();
        let passed = actual <= max;
        out.push(GradeResult::new(
            format!("max_tool_calls({max})"),
            passed,
            format!("{actual} tool call(s)"),
        ));
    }

    if let Some(expected) = expects.all_tools_succeeded {
        let passed = run.all_tools_succeeded == expected;
        out.push(GradeResult::new(
            format!("all_tools_succeeded({expected})"),
            passed,
            format!("actual all_tools_succeeded = {}", run.all_tools_succeeded),
        ));
    }

    for pattern in &expects.response_matches {
        match regex::Regex::new(pattern) {
            Ok(re) => {
                let passed = re.is_match(resp);
                out.push(GradeResult::new(
                    format!("response_matches({pattern:?})"),
                    passed,
                    if passed {
                        "matched".to_string()
                    } else {
                        format!("no match in response: {resp:?}")
                    },
                ));
            }
            Err(e) => out.push(GradeResult::new(
                format!("response_matches({pattern:?})"),
                false,
                format!("invalid regex: {e}"),
            )),
        }
    }

    out
}

/// Tier-2 lexical routing grader over a skill catalog.
///
/// It is deterministic and offline by design (ADR-I4): no network, no
/// embeddings, no model calls. That is what lets it gate CI *and* the
/// self-authoring `SkillCreator` path without a provider in the loop.
pub struct SkillRoutingGrader {
    catalog: Catalog,
}

impl SkillRoutingGrader {
    /// Build the grader from every skill's routing identity.
    pub fn new(skills: &[SkillDescription]) -> Self {
        Self {
            catalog: omnesagent_skill_routing::build_catalog(skills),
        }
    }

    /// Every description pair at or above the warning threshold.
    pub fn check_collisions(&self) -> Vec<Collision> {
        self.catalog.collisions()
    }

    /// Cosine similarity between two skills' descriptions (`0.0` if a name is
    /// unknown).
    pub fn similarity(&self, left: &str, right: &str) -> f64 {
        self.catalog.similarity(left, right)
    }

    /// Rank every skill against `prompt`, best score first.
    pub fn rank(&self, prompt: &str) -> Vec<RankedSkill> {
        self.catalog.rank(prompt)
    }

    /// Grade the catalog itself: an `>= COLLISION_ERROR` pair is a failed check;
    /// a warning-level overlap is a passing check that still surfaces in the
    /// report detail so drift is visible without failing the suite.
    pub fn grade_catalog(&self) -> Vec<GradeResult> {
        self.check_collisions()
            .into_iter()
            .map(|c| {
                let passed = c.level != CollisionLevel::Error;
                GradeResult::new(
                    format!("collision({:?}, {:?})", c.left, c.right),
                    passed,
                    format!("{:.0}% similar", c.similarity * 100.0),
                )
            })
            .collect()
    }
}

/// Ratchet over positive trigger prompts: fails when the share of prompts whose
/// own skill ranks #1 (with a non-zero score) drops below a fixed CI baseline
/// supplied as `--min-rank1 <pct>`.
#[derive(Debug, Clone)]
pub struct Rank1Ratchet {
    min_rank1_pct: f64,
    positives: usize,
    rank1: usize,
}

impl Rank1Ratchet {
    pub fn new(min_rank1_pct: f64) -> Self {
        Self {
            min_rank1_pct,
            positives: 0,
            rank1: 0,
        }
    }

    /// Record one positive trigger prompt. Returns the 1-based rank of the
    /// expected skill (`0` when it shares no vocabulary with the prompt).
    pub fn observe(&mut self, grader: &SkillRoutingGrader, prompt: &str, expected: &str) -> usize {
        self.positives += 1;
        let ranked = grader.rank(prompt);
        match ranked.iter().position(|r| r.name == expected) {
            Some(idx) if ranked[idx].score > 0.0 => {
                if idx == 0 {
                    self.rank1 += 1;
                }
                idx + 1
            }
            _ => 0,
        }
    }

    pub fn positives(&self) -> usize {
        self.positives
    }

    pub fn rank1(&self) -> usize {
        self.rank1
    }

    /// Share of positive prompts that rank their skill first, as a percentage.
    pub fn rate_pct(&self) -> f64 {
        if self.positives == 0 {
            0.0
        } else {
            (self.rank1 as f64 / self.positives as f64) * 100.0
        }
    }

    /// Whether the observed rate meets the baseline. An empty suite fails (CI
    /// must not pass on zero coverage).
    pub fn passes(&self) -> bool {
        self.positives > 0 && self.rate_pct() >= self.min_rank1_pct
    }

    /// The ratchet as a single [`GradeResult`].
    pub fn grade(&self) -> GradeResult {
        GradeResult::new(
            format!("min_rank1({:.0})", self.min_rank1_pct),
            self.passes(),
            format!(
                "rank-1 rate {:.0}% ({}/{})",
                self.rate_pct(),
                self.rank1,
                self.positives
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::case::TraceExpects;
    use crate::record::RunRecord;

    fn run(resp: &str, tools: &[&str], all_ok: bool) -> RunRecord {
        RunRecord {
            final_response: resp.to_string(),
            history: Vec::new(),
            tools_called: tools.iter().map(|s| s.to_string()).collect(),
            all_tools_succeeded: all_ok,
            input_tokens: 0,
            output_tokens: 0,
        }
    }

    #[test]
    fn empty_expectations_produce_no_results() {
        let out = evaluate_expects(&TraceExpects::default(), &run("hi", &[], true));
        assert!(out.is_empty());
    }

    #[test]
    fn response_contains_passes_and_fails() {
        let expects = TraceExpects {
            response_contains: vec!["hello".to_string(), "missing".to_string()],
            ..Default::default()
        };
        let out = evaluate_expects(&expects, &run("hello world", &[], true));
        assert_eq!(out.len(), 2);
        assert!(out[0].passed);
        assert_eq!(out[0].check, r#"response_contains("hello")"#);
        assert!(!out[1].passed);
    }

    #[test]
    fn response_not_contains_inverts_the_check() {
        let expects = TraceExpects {
            response_not_contains: vec!["secret".to_string(), "world".to_string()],
            ..Default::default()
        };
        let out = evaluate_expects(&expects, &run("hello world", &[], true));
        assert!(out[0].passed); // "secret" absent -> pass
        assert!(!out[1].passed); // "world" present -> fail
    }

    #[test]
    fn tools_used_and_not_used_are_evaluated_in_order() {
        let expects = TraceExpects {
            tools_used: vec!["search".to_string(), "absent".to_string()],
            tools_not_used: vec!["danger".to_string(), "search".to_string()],
            ..Default::default()
        };
        let out = evaluate_expects(&expects, &run("", &["search", "read"], true));
        assert!(out[0].passed); // tools_used("search") -> called
        assert!(!out[1].passed); // tools_used("absent") -> not called
        assert!(out[2].passed); // tools_not_used("danger") -> not called
        assert!(!out[3].passed); // tools_not_used("search") -> called
    }

    #[test]
    fn max_tool_calls_is_inclusive() {
        let expects = TraceExpects {
            max_tool_calls: Some(2),
            ..Default::default()
        };
        assert!(evaluate_expects(&expects, &run("", &["a", "b"], true))[0].passed);
        assert!(!evaluate_expects(&expects, &run("", &["a", "b", "c"], true))[0].passed);
    }

    #[test]
    fn all_tools_succeeded_matches_expected_value() {
        let want_true = TraceExpects {
            all_tools_succeeded: Some(true),
            ..Default::default()
        };
        assert!(evaluate_expects(&want_true, &run("", &[], true))[0].passed);
        assert!(!evaluate_expects(&want_true, &run("", &[], false))[0].passed);

        let want_false = TraceExpects {
            all_tools_succeeded: Some(false),
            ..Default::default()
        };
        assert!(evaluate_expects(&want_false, &run("", &[], false))[0].passed);
    }

    #[test]
    fn response_matches_regex_and_reports_invalid_pattern() {
        let expects = TraceExpects {
            response_matches: vec!["^h.*o$".to_string(), "(unclosed".to_string()],
            ..Default::default()
        };
        let out = evaluate_expects(&expects, &run("hello", &[], true));
        assert!(out[0].passed); // matches ^h.*o$
        assert!(!out[1].passed); // invalid regex -> fail, not a panic
        assert!(out[1].detail.contains("invalid regex"));
    }

    #[test]
    fn invalid_response_regex_does_not_short_circuit_later_checks() {
        let expects = TraceExpects {
            response_matches: vec!["(unclosed".to_string(), "world$".to_string()],
            ..Default::default()
        };
        let out = evaluate_expects(&expects, &run("hello world", &[], true));
        assert_eq!(out.len(), 2);
        assert!(!out[0].passed);
        assert!(out[0].detail.contains("invalid regex"));
        assert!(out[1].passed);
        assert_eq!(out[1].detail, "matched");
    }

    #[test]
    fn collision_above_error_threshold_fails_catalog_grade() {
        let grader = SkillRoutingGrader::new(&[
            SkillDescription::new("deploy-service", "Deploy the service to production."),
            SkillDescription::new("deploy-service", "Deploy the service to production."),
        ]);
        let grades = grader.grade_catalog();
        assert_eq!(grades.len(), 1);
        assert!(!grades[0].passed);
        assert!(grades[0].check.starts_with("collision("));
    }

    #[test]
    fn distinct_catalogs_have_no_collision_grades() {
        let grader = SkillRoutingGrader::new(&[
            SkillDescription::new("deploy-service", "Deploy the service to production."),
            SkillDescription::new("write-poetry", "Compose rhyming verse about the sea."),
        ]);
        assert!(grader.grade_catalog().is_empty());
        assert!(grader.check_collisions().is_empty());
    }

    #[test]
    fn rank1_ratchet_passes_when_every_prompt_ranks_first() {
        let grader = SkillRoutingGrader::new(&[
            SkillDescription::new(
                "database-migrations",
                "Create and apply database migrations.",
            ),
            SkillDescription::new("code-review", "Review pull requests for correctness."),
        ]);
        let mut ratchet = Rank1Ratchet::new(95.0);
        let rank = ratchet.observe(
            &grader,
            "apply the database migration",
            "database-migrations",
        );
        assert_eq!(rank, 1);
        assert_eq!(ratchet.positives(), 1);
        assert_eq!(ratchet.rank1(), 1);
        assert!(ratchet.passes());
        assert!(ratchet.grade().passed);
    }

    #[test]
    fn rank1_ratchet_fails_below_baseline_and_on_empty_suite() {
        let grader = SkillRoutingGrader::new(&[
            SkillDescription::new(
                "database-migrations",
                "Create and apply database migrations.",
            ),
            SkillDescription::new("code-review", "Review pull requests for correctness."),
        ]);
        let mut ratchet = Rank1Ratchet::new(95.0);
        // A prompt sharing no vocabulary ranks nothing: 0% rank-1.
        let rank = ratchet.observe(&grader, "zzzz qqqq", "database-migrations");
        assert_eq!(rank, 0);
        assert!(!ratchet.passes());
        assert!(!ratchet.grade().passed);
        // An empty suite must fail even with a zero baseline.
        assert!(!Rank1Ratchet::new(0.0).passes());
    }
}
