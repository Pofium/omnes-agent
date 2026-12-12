//! Tier-3 grading: an LLM-as-a-judge with plural majority voting.
//!
//! A single judge call is noisy, so the verdict is taken over `votes`
//! independent judge runs (default 3) and decided by plurality: `YES` must
//! strictly outvote both `NO` and `OTHER`. The tally is a pure function of the
//! raw replies, so it is deterministic and reproducible — and, because the raw
//! replies are supplied up front, grading works under `--regrade` with no
//! provider in the loop.

use crate::grader::GradeResult;
use crate::record::RunRecord;

/// Number of independent judge runs aggregated into one verdict.
pub const DEFAULT_JUDGE_VOTES: usize = 3;

/// System prompt that constrains the judge to a `YES`/`NO` answer.
pub const JUDGE_SYSTEM_PROMPT: &str = "You are a strict, impartial expert judge. \
You are given a rubric and a candidate answer. Decide whether the answer satisfies \
the rubric. You MUST answer with ONLY 'YES' or 'NO' — no explanation, no punctuation.";

/// One judge's classified vote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JudgeVote {
    Yes,
    No,
    /// Anything that is neither a clean `YES` nor a clean `NO` (including an
    /// ambiguous reply that says both).
    Other,
}

/// The aggregated vote across every judge run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JudgeVerdict {
    pub yes: usize,
    pub no: usize,
    pub other: usize,
}

impl JudgeVerdict {
    /// Plurality: the answer passes only when `YES` strictly outvotes both
    /// `NO` and `OTHER` (a tie never passes).
    pub fn passed(&self) -> bool {
        self.yes > self.no && self.yes > self.other
    }

    /// Total number of votes cast.
    pub fn total(&self) -> usize {
        self.yes + self.no + self.other
    }
}

/// Classify one raw judge reply into a [`JudgeVote`].
///
/// Normalises to uppercase words first, so `"The answer is YES."` is a `YES`
/// while `"maybe"` and `"YES and NO"` (ambiguous) are `OTHER`.
pub fn classify_vote(raw: &str) -> JudgeVote {
    let cleaned: String = raw
        .to_ascii_uppercase()
        .chars()
        .map(|c| if c.is_ascii_alphabetic() { c } else { ' ' })
        .collect();
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    match (words.contains(&"YES"), words.contains(&"NO")) {
        (true, false) => JudgeVote::Yes,
        (false, true) => JudgeVote::No,
        _ => JudgeVote::Other,
    }
}

/// Tally raw judge replies into a [`JudgeVerdict`].
pub fn tally_votes(raw: &[String]) -> JudgeVerdict {
    let mut verdict = JudgeVerdict {
        yes: 0,
        no: 0,
        other: 0,
    };
    for reply in raw {
        match classify_vote(reply) {
            JudgeVote::Yes => verdict.yes += 1,
            JudgeVote::No => verdict.no += 1,
            JudgeVote::Other => verdict.other += 1,
        }
    }
    verdict
}

/// The question a judge sees: the rubric plus the candidate answer.
pub fn judge_question(rubric: &str, answer: &str) -> String {
    format!(
        "Rubric:\n{rubric}\n\nCandidate answer:\n{answer}\n\nDoes the answer satisfy the rubric?"
    )
}

/// Grades a recorded run with a plural-majority LLM judge.
///
/// The raw judge replies are supplied when grading, so the verdict is a pure
/// function of them (offline, `--regrade`-compatible).
pub struct LlmJudgeGrader {
    rubric: String,
    votes: usize,
}

impl LlmJudgeGrader {
    /// A judge for `rubric` with [`DEFAULT_JUDGE_VOTES`] independent runs.
    pub fn new(rubric: impl Into<String>) -> Self {
        Self {
            rubric: rubric.into(),
            votes: DEFAULT_JUDGE_VOTES,
        }
    }

    /// Override the number of independent judge runs.
    pub fn with_votes(mut self, votes: usize) -> Self {
        self.votes = votes;
        self
    }

    pub fn rubric(&self) -> &str {
        &self.rubric
    }

    pub fn votes(&self) -> usize {
        self.votes
    }

    /// The question to put to each judge run for `run`.
    pub fn question(&self, run: &RunRecord) -> String {
        judge_question(&self.rubric, &run.final_response)
    }

    /// Grade a run from its pre-collected raw judge replies.
    pub fn grade_votes(&self, raw_votes: &[String]) -> GradeResult {
        let verdict = tally_votes(raw_votes);
        GradeResult {
            check: "llm_judge".to_string(),
            passed: verdict.passed(),
            detail: format!(
                "judge votes yes={} no={} other={} ({} of {} runs)",
                verdict.yes,
                verdict.no,
                verdict.other,
                verdict.total(),
                self.votes
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn replies(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn classify_handles_the_documented_forms() {
        assert_eq!(classify_vote("YES"), JudgeVote::Yes);
        assert_eq!(classify_vote("The answer is YES."), JudgeVote::Yes);
        assert_eq!(classify_vote("yes"), JudgeVote::Yes);
        assert_eq!(classify_vote("NO"), JudgeVote::No);
        assert_eq!(classify_vote("No."), JudgeVote::No);
        assert_eq!(classify_vote("maybe"), JudgeVote::Other);
        assert_eq!(classify_vote(""), JudgeVote::Other);
        // A reply that says both is ambiguous, not a pass.
        assert_eq!(classify_vote("YES and NO"), JudgeVote::Other);
    }

    #[test]
    fn tally_counts_each_bucket() {
        let v = tally_votes(&replies(&["YES", "yes", "NO", "unsure"]));
        assert_eq!(v.total(), 4);
        assert_eq!((v.yes, v.no, v.other), (2, 1, 1));
    }

    #[test]
    fn plurality_requires_strict_yes_majority() {
        assert!(tally_votes(&replies(&["YES", "YES", "NO"])).passed());
        assert!(tally_votes(&replies(&["YES", "YES", "YES"])).passed());
        // A tie between YES and NO does not pass.
        assert!(!tally_votes(&replies(&["YES", "NO"])).passed());
        // YES tied with OTHER does not pass.
        assert!(!tally_votes(&replies(&["YES", "OTHER"])).passed());
        assert!(!tally_votes(&replies(&["NO", "NO", "YES"])).passed());
    }

    #[test]
    fn grade_votes_reports_the_verdict() {
        let grader = LlmJudgeGrader::new("answers must cite a source");
        assert_eq!(grader.votes(), 3);
        let passed = grader.grade_votes(&replies(&["YES", "YES", "YES"]));
        assert!(passed.passed);
        assert_eq!(passed.check, "llm_judge");
        assert!(passed.detail.contains("yes=3"), "got: {}", passed.detail);

        let failed = grader.grade_votes(&replies(&["YES", "NO", "NO"]));
        assert!(!failed.passed);
    }

    #[test]
    fn question_includes_rubric_and_answer() {
        let run = RunRecord {
            final_response: "The deploy succeeded.".into(),
            history: vec![],
            tools_called: vec![],
            all_tools_succeeded: true,
            input_tokens: 0,
            output_tokens: 0,
        };
        let grader = LlmJudgeGrader::new("state whether the deploy succeeded");
        let q = grader.question(&run);
        assert!(q.contains("state whether the deploy succeeded"));
        assert!(q.contains("The deploy succeeded."));
    }
}
