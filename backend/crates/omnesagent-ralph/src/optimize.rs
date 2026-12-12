//! Ralph Optimize: autonomous optimization loop over a deterministic evaluator.
//!
//! Conforms to `tools/ralph-optimize-program.md` (Ф-I1) and Ф-I5.1 of the
//! improvements plan. The loop is deliberately hermetic: every step guards the
//! working tree against read-only paths, runs the evaluator with its output
//! redirected to a log file, and records a `keep`/`discard`/`crash` decision in
//! an append-only `results.tsv` journal.
//!
//! The revision control of an experiment is *not* a temporary commit: the
//! candidate lives in the working tree, is measured, and is either committed
//! (`keep`) or rolled back with `git reset --hard` (`discard`/`crash`). Rolling
//! the tree back to `HEAD` is sufficient because `HEAD` is always the best
//! accepted commit — a losing candidate is never committed before it is judged.

use crate::constraints::{
    floor_violations, load_floor_metrics, parse_measurements, summarize_violations, FloorViolation,
    CONSTRAINTS_FILE,
};
use crate::git::{GitError, GitRepo};
use crate::minimality::{loc_delta, simplicity_prefers_candidate};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};
use thiserror::Error;

/// Header line of `results.tsv` (tab-separated, stable column order).
pub const RESULTS_HEADER: &str = "commit\tmetric\tduration_ms\tloc_delta\tstatus\tdescription";

#[derive(Debug, Error)]
pub enum OptimizeError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("git error: {0}")]
    Git(#[from] GitError),
    #[error("invalid metric_regex '{pattern}': {source}")]
    InvalidRegex {
        pattern: String,
        #[source]
        source: regex::Error,
    },
    #[error("metric_regex '{0}' did not capture a numeric metric from the evaluator output")]
    MetricNotCaptured(String),
    #[error("failed to spawn evaluator command: {0}")]
    EvalSpawn(String),
    #[error(transparent)]
    Constraints(#[from] crate::constraints::ConstraintError),
}

/// Which direction is "better" for the scalar metric.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    /// Larger is better (score, recall, accuracy).
    #[default]
    HigherIsBetter,
    /// Smaller is better (latency, binary size, warnings count).
    LowerIsBetter,
}

impl Direction {
    /// Whether `candidate` is a strict improvement over `incumbent`.
    pub fn is_improvement(self, candidate: f64, incumbent: f64) -> bool {
        match self {
            Direction::HigherIsBetter => candidate > incumbent,
            Direction::LowerIsBetter => candidate < incumbent,
        }
    }
}

/// Verdict for a single optimization step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrialStatus {
    /// The candidate improved the metric (or won the simplicity tie-break) and
    /// was committed as the new best.
    Keep,
    /// The candidate was measured but did not improve the metric; rolled back.
    Discard,
    /// The evaluator failed, timed out, or produced no metric; rolled back.
    Crash,
}

impl TrialStatus {
    /// Lower-case token used in `results.tsv`.
    pub fn as_str(self) -> &'static str {
        match self {
            TrialStatus::Keep => "keep",
            TrialStatus::Discard => "discard",
            TrialStatus::Crash => "crash",
        }
    }
}

/// Declarative contract for one optimization session (`ralph-optimize-program.md`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OptimizeSpec {
    /// Paths the evaluator owns; a candidate touching any of them is discarded
    /// before it is measured (never mutated).
    #[serde(default)]
    pub readonly_paths: Vec<String>,
    /// The only surfaces a candidate may mutate. Recorded for the operator; the
    /// guard enforces `readonly_paths` because a blocklist is what keeps the
    /// evaluator honest.
    #[serde(default)]
    pub mutable_paths: Vec<String>,
    /// Shell command that produces the metric on stdout/stderr.
    pub eval_cmd: String,
    /// Regex whose first capture group (or whole match) is the scalar metric.
    pub metric_regex: String,
    #[serde(default)]
    pub direction: Direction,
    /// Hard wall-clock limit for one evaluator run.
    #[serde(default = "default_step_timeout_sec")]
    pub step_timeout_sec: u64,
    /// Enable the Simplicity Criterion tie-break (Ф-I5.2): on an equal metric a
    /// candidate with a strictly smaller `loc_delta` wins.
    #[serde(default = "default_true")]
    pub simplicity_tiebreak: bool,
}

fn default_step_timeout_sec() -> u64 {
    300
}

fn default_true() -> bool {
    true
}

/// One row of `results.tsv`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrialRecord {
    /// Short SHA of the resulting commit (best commit on discard/crash).
    pub commit: String,
    pub metric: f64,
    pub duration_ms: u64,
    /// Net line delta of the candidate diff (added minus removed).
    pub loc_delta: i64,
    pub status: TrialStatus,
    pub description: String,
}

impl TrialRecord {
    /// Serialize the record as a single tab-separated line.
    pub fn to_tsv_line(&self) -> String {
        format!(
            "{}\t{:.4}\t{}\t{}\t{}\t{}",
            sanitize(&self.commit),
            self.metric,
            self.duration_ms,
            self.loc_delta,
            self.status.as_str(),
            sanitize(&self.description),
        )
    }
}

/// Collapse field-internal tabs/newlines so a record stays one TSV line.
fn sanitize(field: &str) -> String {
    field
        .chars()
        .map(|c| if c == '\t' || c == '\n' || c == '\r' { ' ' } else { c })
        .collect()
}

/// Normalize a repo-relative path for prefix comparison (`\` -> `/`, strip quotes).
fn normalize(path: &str) -> String {
    path.trim_matches('"').replace('\\', "/")
}

/// First changed path that violates `readonly_paths`, if any.
///
/// A path is in scope when it equals a read-only entry or starts with it — the
/// same prefix convention `GitRepo::check_paths_scope` uses.
pub fn readonly_violation(changed: &[String], readonly_paths: &[String]) -> Option<String> {
    for file in changed {
        let normalized = normalize(file);
        let violates = readonly_paths.iter().any(|ro| {
            let ro_norm = normalize(ro);
            !ro_norm.is_empty() && (normalized == ro_norm || normalized.starts_with(&ro_norm))
        });
        if violates {
            return Some(file.clone());
        }
    }
    None
}

/// Extract the scalar metric from evaluator output using `pattern`.
///
/// Uses the first capture group when one is present, otherwise the whole match.
pub fn parse_metric(pattern: &str, output: &str) -> Result<f64, OptimizeError> {
    let re = Regex::new(pattern).map_err(|source| OptimizeError::InvalidRegex {
        pattern: pattern.to_string(),
        source,
    })?;
    let captures = re
        .captures(output)
        .ok_or_else(|| OptimizeError::MetricNotCaptured(pattern.to_string()))?;
    let raw = captures
        .get(1)
        .or_else(|| captures.get(0))
        .map(|m| m.as_str())
        .unwrap_or_default();
    raw.trim()
        .parse::<f64>()
        .map_err(|_| OptimizeError::MetricNotCaptured(pattern.to_string()))
}

/// Append `record` to the `results.tsv` at `path`, writing the header once.
pub fn append_results_tsv(path: &Path, record: &TrialRecord) -> Result<(), OptimizeError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let needs_header = !path.exists() || std::fs::metadata(path).map(|m| m.len() == 0)?;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    if needs_header {
        writeln!(file, "{RESULTS_HEADER}")?;
    }
    writeln!(file, "{}", record.to_tsv_line())?;
    file.sync_data()?;
    Ok(())
}

/// Keep only the last `n` lines of `text` (mirrors `tail -n n`).
fn tail_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(n);
    lines[start..].join("\n")
}

/// Read the tail of an evaluator log for crash diagnostics.
pub fn read_log_tail(log_path: &Path, n: usize) -> String {
    std::fs::read_to_string(log_path)
        .map(|text| tail_lines(&text, n))
        .unwrap_or_default()
}

/// A measured evaluator run, or the reason it could not be measured.
enum EvalOutcome {
    /// The command exited `0` and its output was captured in the log.
    Completed,
    /// The command exited non-zero, timed out, or was killed.
    Failed(String),
}

/// Run `cmd_str` through the platform shell with stdout+stderr redirected to
/// `log_path`, bounded by `timeout_secs`.
async fn exec_evaluator(
    cmd_str: &str,
    working_dir: &Path,
    log_path: &Path,
    timeout_secs: u64,
) -> Result<EvalOutcome, OptimizeError> {
    if let Some(parent) = log_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let log = std::fs::File::create(log_path)?;
    let log_err = log.try_clone()?;

    let mut cmd = if cfg!(windows) {
        let mut cmd = tokio::process::Command::new("cmd");
        cmd.args(["/C", cmd_str]);
        cmd
    } else {
        let mut cmd = tokio::process::Command::new("sh");
        cmd.args(["-c", cmd_str]);
        cmd
    };
    cmd.current_dir(working_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err))
        .kill_on_drop(true);

    let mut child = cmd
        .spawn()
        .map_err(|e| OptimizeError::EvalSpawn(e.to_string()))?;

    match tokio::time::timeout(Duration::from_secs(timeout_secs), child.wait()).await {
        Ok(Ok(status)) if status.success() => Ok(EvalOutcome::Completed),
        Ok(Ok(status)) => Ok(EvalOutcome::Failed(format!(
            "evaluator exited with {:?}",
            status.code()
        ))),
        Ok(Err(e)) => Err(OptimizeError::Io(e)),
        Err(_) => {
            let _ = child.kill().await;
            let _ = child.wait().await;
            Ok(EvalOutcome::Failed(format!(
                "evaluator timed out after {timeout_secs}s"
            )))
        }
    }
}

/// One optimization session: holds the incumbent metric and drives steps.
pub struct OptimizeSession {
    pub repo_root: PathBuf,
    pub run_id: String,
    pub spec: OptimizeSpec,
    /// Metric of the best accepted commit (`None` until the first step).
    pub best_metric: Option<f64>,
    /// `loc_delta` of the best accepted commit.
    pub best_loc_delta: i64,
    /// SHA of the best accepted commit.
    pub best_sha: Option<String>,
    /// Number of steps already evaluated (drives the `iter_<n>.log` name).
    pub step: usize,
}

impl OptimizeSession {
    /// Create a session rooted at `repo_root` writing to `.ralph/runs/<run_id>/`.
    pub fn new(repo_root: impl Into<PathBuf>, run_id: impl Into<String>, spec: OptimizeSpec) -> Self {
        Self {
            repo_root: repo_root.into(),
            run_id: run_id.into(),
            spec,
            best_metric: None,
            best_loc_delta: 0,
            best_sha: None,
            step: 0,
        }
    }

    /// Directory holding this run's logs and `results.tsv`.
    pub fn run_dir(&self) -> PathBuf {
        self.repo_root.join(".ralph").join("runs").join(&self.run_id)
    }

    /// Path of the `results.tsv` journal.
    pub fn results_path(&self) -> PathBuf {
        self.run_dir().join("results.tsv")
    }

    /// Decide the verdict for a measured candidate.
    fn decide(&self, candidate_metric: f64, candidate_loc_delta: i64) -> TrialStatus {
        match self.best_metric {
            // No baseline yet: the first measured candidate establishes it.
            None => TrialStatus::Keep,
            Some(best) => {
                if self.spec.direction.is_improvement(candidate_metric, best) {
                    TrialStatus::Keep
                } else if candidate_metric == best
                    && self.spec.simplicity_tiebreak
                    && simplicity_prefers_candidate(self.best_loc_delta, candidate_loc_delta)
                {
                    TrialStatus::Keep
                } else {
                    TrialStatus::Discard
                }
            }
        }
    }

    /// Load `CONSTRAINTS.md` (when present) and report the ratcheted metrics the
    /// evaluator log crossed.
    ///
    /// A repo without the file has no floor to guard, and a metric the evaluator
    /// did not report stays an aspiration rather than a false failure.
    fn floor_violations_for(&self, log_path: &Path) -> Result<Vec<FloorViolation>, OptimizeError> {
        let path = self.repo_root.join(CONSTRAINTS_FILE);
        if !path.exists() {
            return Ok(Vec::new());
        }
        let metrics = load_floor_metrics(&path)?;
        if metrics.is_empty() {
            return Ok(Vec::new());
        }
        let measured = parse_measurements(&read_log_tail(log_path, 200));
        Ok(floor_violations(&metrics, &measured))
    }

    /// Evaluate the candidate currently present in the working tree.
    ///
    /// The candidate is expected to be *uncommitted*; this method guards it,
    /// measures it, records a `results.tsv` row, and either commits it (keep) or
    /// rolls the tree back to the incumbent commit (discard/crash).
    pub async fn evaluate(&mut self, description: &str) -> Result<TrialRecord, OptimizeError> {
        self.step += 1;
        let git = GitRepo::new(&self.repo_root);
        let started = Instant::now();

        // 1. Pre-run guard: a candidate that touches a read-only path is
        //    discarded before it can be measured (`ralph-optimize-program.md` §3).
        let changed = git.list_changed_files()?;
        if let Some(offender) = readonly_violation(&changed, &self.spec.readonly_paths) {
            let head = head_sha(&git);
            git.reset_hard(&head)?;
            let record = TrialRecord {
                commit: short_sha(&head),
                metric: self.best_metric.unwrap_or(0.0),
                duration_ms: started.elapsed().as_millis() as u64,
                loc_delta: 0,
                status: TrialStatus::Discard,
                description: format!("{description} [readonly violation: {offender}]"),
            };
            append_results_tsv(&self.results_path(), &record)?;
            return Ok(record);
        }

        // 2. Stage so newly added files appear in the diff, then measure the
        //    candidate's net line delta for the Simplicity tie-break (§7/§8).
        git.stage_all()?;
        let diff = git.diff(None)?;
        let candidate_loc_delta = loc_delta(&diff);

        // 3. Run the evaluator with its output redirected out of the context.
        let log_path = self.run_dir().join(format!("iter_{}.log", self.step));
        let outcome = exec_evaluator(
            &self.spec.eval_cmd,
            &self.repo_root,
            &log_path,
            self.spec.step_timeout_sec,
        )
        .await?;
        let duration_ms = started.elapsed().as_millis() as u64;

        let (status, metric) = match outcome {
            EvalOutcome::Failed(_) => (TrialStatus::Crash, self.best_metric.unwrap_or(0.0)),
            EvalOutcome::Completed => match parse_metric(
                &self.spec.metric_regex,
                &read_log_tail(&log_path, 200),
            ) {
                Ok(measured) => (
                    self.decide(measured, candidate_loc_delta),
                    measured,
                ),
                Err(_) => (TrialStatus::Crash, self.best_metric.unwrap_or(0.0)),
            },
        };

        // 4. Floor guard (Ф-I5.6): a `keep` that crosses a ratchet recorded in
        //    `CONSTRAINTS.md` is demoted to `discard` before it is committed, so
        //    an experiment cannot buy a better score by lowering the bar.
        let mut status = status;
        let mut description = description.to_string();
        if status == TrialStatus::Keep {
            let violations = self.floor_violations_for(&log_path)?;
            if !violations.is_empty() {
                status = TrialStatus::Discard;
                description = format!(
                    "{description} [floor violation: {}]",
                    summarize_violations(&violations)
                );
            }
        }

        // 5. Commit the winner, roll everything else back to the incumbent.
        let commit = match status {
            TrialStatus::Keep => {
                let sha = git.commit_experiment(description.as_str())?;
                self.best_metric = Some(metric);
                self.best_loc_delta = candidate_loc_delta;
                self.best_sha = Some(sha.clone());
                short_sha(&sha)
            }
            TrialStatus::Discard | TrialStatus::Crash => {
                git.reset_hard(&head_sha(&git))?;
                short_sha(&head_sha(&git))
            }
        };

        let record = TrialRecord {
            commit,
            metric,
            duration_ms,
            loc_delta: candidate_loc_delta,
            status,
            description,
        };
        append_results_tsv(&self.results_path(), &record)?;
        Ok(record)
    }
}

/// Current `HEAD` SHA, or `"unknown"` in a repo without commits.
fn head_sha(git: &GitRepo<'_>) -> String {
    git.rev_parse_head().unwrap_or_else(|_| "unknown".to_string())
}

/// Abbreviate a SHA for the `results.tsv` `commit` column.
fn short_sha(sha: &str) -> String {
    if sha.len() > 8 {
        sha[..8].to_string()
    } else {
        sha.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use tempfile::tempdir;

    fn run_git(dir: &Path, args: &[&str]) {
        let out = Command::new("git")
            .args(args)
            .current_dir(dir)
            .output()
            .expect("git should be installed");
        assert!(
            out.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// Initialize a repo with a committed `target.rs` and a `.ralph/` ignore rule.
    fn init_repo(dir: &Path) {
        run_git(dir, &["init", "-q"]);
        run_git(dir, &["config", "user.email", "ralph@example.com"]);
        run_git(dir, &["config", "user.name", "Ralph"]);
        run_git(dir, &["config", "commit.gpgsign", "false"]);
        // Keep line endings byte-exact on Windows: without this, `reset --hard`
        // checks files out as CRLF and byte-for-byte assertions fail.
        run_git(dir, &["config", "core.autocrlf", "false"]);
        std::fs::write(dir.join(".gitignore"), ".ralph/\n").unwrap();
        std::fs::write(dir.join("target.rs"), "line1\nline2\nline3\nline4\n").unwrap();
        run_git(dir, &["add", "-A"]);
        run_git(dir, &["commit", "-q", "-m", "init"]);
    }

    fn spec(eval_cmd: &str, readonly: &[&str]) -> OptimizeSpec {
        OptimizeSpec {
            readonly_paths: readonly.iter().map(|s| s.to_string()).collect(),
            mutable_paths: vec![".".to_string()],
            eval_cmd: eval_cmd.to_string(),
            metric_regex: r"score=([0-9.]+)".to_string(),
            direction: Direction::HigherIsBetter,
            step_timeout_sec: 30,
            simplicity_tiebreak: true,
        }
    }

    #[test]
    fn readonly_violation_matches_exact_and_prefix_paths() {
        let changed = vec!["backend/evals/grader.rs".to_string(), "src/lib.rs".to_string()];
        assert_eq!(
            readonly_violation(&changed, &["backend/evals".to_string()]),
            Some("backend/evals/grader.rs".to_string())
        );
        // Windows-style separators are normalized before comparison.
        let win = vec!["backend\\evals\\grader.rs".to_string()];
        assert!(readonly_violation(&win, &["backend/evals".to_string()]).is_some());
        assert!(readonly_violation(&changed, &["src/other".to_string()]).is_none());
    }

    #[test]
    fn parse_metric_prefers_capture_group_and_reports_absence() {
        assert_eq!(parse_metric(r"score=([0-9.]+)", "noise\nscore=0.8125\n").unwrap(), 0.8125);
        // Without a capture group the whole match is parsed.
        assert_eq!(parse_metric(r"([0-9.]+)ms", "p95: 31.2ms").unwrap(), 31.2);
        assert!(matches!(
            parse_metric(r"score=([0-9.]+)", "nothing here"),
            Err(OptimizeError::MetricNotCaptured(_))
        ));
    }

    #[test]
    fn trial_record_serializes_single_line_tsv() {
        let record = TrialRecord {
            commit: "a1b2c3d4".to_string(),
            metric: 0.8015,
            duration_ms: 1234,
            loc_delta: -18,
            status: TrialStatus::Keep,
            description: "remove unused branch\nwith newline".to_string(),
        };
        assert_eq!(
            record.to_tsv_line(),
            "a1b2c3d4\t0.8015\t1234\t-18\tkeep\tremove unused branch with newline"
        );
    }

    #[test]
    fn append_results_tsv_writes_header_once() {
        let dir = tempdir().unwrap();
        let path = dir.path().join(".ralph").join("results.tsv");
        let record = TrialRecord {
            commit: "baseline".to_string(),
            metric: 0.5,
            duration_ms: 1,
            loc_delta: 0,
            status: TrialStatus::Keep,
            description: "baseline".to_string(),
        };
        append_results_tsv(&path, &record).unwrap();
        append_results_tsv(&path, &record).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.matches(RESULTS_HEADER).count(), 1);
        assert_eq!(text.lines().count(), 3); // header + two rows
    }

    #[tokio::test]
    async fn keep_then_regress_rolls_back_and_records_results() {
        let dir = tempdir().unwrap();
        init_repo(dir.path());

        let mut session = OptimizeSession::new(dir.path(), "run_1", spec("echo score=0.50", &[]));

        // Baseline candidate: measured and kept (first measurement wins).
        std::fs::write(dir.path().join("target.rs"), "line1\n").unwrap();
        let baseline = session.evaluate("baseline").await.unwrap();
        assert_eq!(baseline.status, TrialStatus::Keep);
        assert_eq!(baseline.metric, 0.50);
        let baseline_head = head_sha(&GitRepo::new(dir.path()));

        // Improvement: higher score is kept.
        session.spec.eval_cmd = "echo score=0.80".to_string();
        std::fs::write(dir.path().join("target.rs"), "line1\nline2\n").unwrap();
        let improved = session.evaluate("raise score").await.unwrap();
        assert_eq!(improved.status, TrialStatus::Keep);
        assert_eq!(improved.metric, 0.80);

        // Regression: lower score is discarded and the tree rolls back.
        session.spec.eval_cmd = "echo score=0.20".to_string();
        std::fs::write(dir.path().join("target.rs"), "regressed\n").unwrap();
        let regressed = session.evaluate("lower score").await.unwrap();
        assert_eq!(regressed.status, TrialStatus::Discard);
        assert_ne!(head_sha(&GitRepo::new(dir.path())), baseline_head);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("target.rs")).unwrap(),
            "line1\nline2\n"
        );

        let text = std::fs::read_to_string(session.results_path()).unwrap();
        let rows: Vec<&str> = text.lines().collect();
        assert_eq!(rows[0], RESULTS_HEADER);
        assert_eq!(rows.len(), 4); // header + 3 steps
        assert!(rows[1].ends_with("\tkeep\tbaseline"));
        assert!(rows[2].ends_with("\tkeep\traise score"));
        assert!(rows[3].ends_with("\tdiscard\tlower score"));

        // Logs are redirected out of the context and persisted per step.
        assert!(session.run_dir().join("iter_1.log").exists());
        assert!(session.run_dir().join("iter_3.log").exists());
    }

    #[tokio::test]
    async fn readonly_violation_is_discarded_before_measurement() {
        let dir = tempdir().unwrap();
        init_repo(dir.path());

        let mut session =
            OptimizeSession::new(dir.path(), "run_ro", spec("echo score=1.00", &["forbidden.txt"]));

        // A candidate that adds a read-only file must be rolled back untouched.
        std::fs::write(dir.path().join("forbidden.txt"), "do not touch\n").unwrap();
        std::fs::write(dir.path().join("target.rs"), "mutated\n").unwrap();
        let record = session.evaluate("touch the evaluator").await.unwrap();

        assert_eq!(record.status, TrialStatus::Discard);
        assert!(record.description.contains("readonly violation"));
        assert!(!dir.path().join("forbidden.txt").exists());
        assert_eq!(
            std::fs::read_to_string(dir.path().join("target.rs")).unwrap(),
            "line1\nline2\nline3\nline4\n"
        );
        // No evaluator was executed: there is no log for this step.
        assert!(!session.run_dir().join("iter_1.log").exists());
    }

    #[tokio::test]
    async fn simplicity_tiebreak_keeps_the_net_deletion() {
        let dir = tempdir().unwrap();
        init_repo(dir.path());

        let mut session = OptimizeSession::new(dir.path(), "run_simple", spec("echo score=0.50", &[]));

        // Baseline: keep the full 4-line file at score 0.50.
        std::fs::write(dir.path().join("target.rs"), "a\nb\nc\nd\n").unwrap();
        assert_eq!(session.evaluate("baseline").await.unwrap().status, TrialStatus::Keep);

        // Same metric, net deletion -> kept by the Simplicity Criterion.
        std::fs::write(dir.path().join("target.rs"), "a\nb\n").unwrap();
        let simpler = session.evaluate("delete two lines").await.unwrap();
        assert_eq!(simpler.status, TrialStatus::Keep);
        assert!(simpler.loc_delta < 0, "loc_delta was {}", simpler.loc_delta);

        // Same metric, net addition -> discarded.
        std::fs::write(dir.path().join("target.rs"), "a\nb\nc\nd\ne\nf\n").unwrap();
        let added = session.evaluate("add two lines").await.unwrap();
        assert_eq!(added.status, TrialStatus::Discard);

        assert_eq!(
            std::fs::read_to_string(dir.path().join("target.rs")).unwrap(),
            "a\nb\n"
        );
    }

    #[tokio::test]
    async fn evaluator_failure_is_a_crash_and_rolls_back() {
        let dir = tempdir().unwrap();
        init_repo(dir.path());

        let mut session = OptimizeSession::new(dir.path(), "run_crash", spec("exit 1", &[]));
        std::fs::write(dir.path().join("target.rs"), "broken\n").unwrap();
        let record = session.evaluate("broken candidate").await.unwrap();

        assert_eq!(record.status, TrialStatus::Crash);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("target.rs")).unwrap(),
            "line1\nline2\nline3\nline4\n"
        );
        assert!(session.run_dir().join("iter_1.log").exists());
    }

    #[tokio::test]
    async fn floor_violation_demotes_keep_to_discard() {
        let dir = tempdir().unwrap();
        init_repo(dir.path());

        // The ratchet records a test-count floor; the evaluator reports both the
        // optimized score and the measured test count on the same stream.
        std::fs::write(
            dir.path().join("CONSTRAINTS.md"),
            "| Metric | Today | Direction |\n\
             |--------|-------|-----------|\n\
             | test_count | 100 | must not fall |\n",
        )
        .unwrap();
        run_git(dir.path(), &["add", "-A"]);
        run_git(dir.path(), &["commit", "-q", "-m", "constraints"]);

        let mut session = OptimizeSession::new(
            dir.path(),
            "run_floor",
            spec("echo score=0.90 test_count=90", &[]),
        );

        // A better score that lowered the test count must not be committed.
        std::fs::write(dir.path().join("target.rs"), "trade tests for score\n").unwrap();
        let cheated = session.evaluate("trade tests for score").await.unwrap();
        assert_eq!(cheated.status, TrialStatus::Discard);
        assert!(cheated.description.contains("floor violation"));
        assert!(cheated.description.contains("test_count"));
        assert!(session.best_metric.is_none());
        assert_eq!(
            std::fs::read_to_string(dir.path().join("target.rs")).unwrap(),
            "line1\nline2\nline3\nline4\n"
        );

        // The same score that holds the floor is kept.
        session.spec.eval_cmd = "echo score=0.90 test_count=110".to_string();
        std::fs::write(dir.path().join("target.rs"), "hold the floor\n").unwrap();
        let honest = session.evaluate("raise score honestly").await.unwrap();
        assert_eq!(honest.status, TrialStatus::Keep);
        assert!(!honest.description.contains("floor violation"));
    }
}
