//! `omnesagent eval` — run the agent evaluation harness.

use anyhow::{Context, Result};
use omnesagent_eval::{Comparison, Mode, SuiteReport};
use std::path::PathBuf;

/// Run a suite of eval cases and return the aggregated report. When `record` is
/// set, each case's run record is persisted there for a later `--regrade`.
pub async fn run(suite: PathBuf, mode: Mode, record: Option<PathBuf>) -> Result<SuiteReport> {
    Box::pin(omnesagent_eval::run_suite_with_records(
        &suite,
        mode,
        record.as_deref(),
    ))
    .await
}

/// Re-grade recorded runs from `records` against the suite's current
/// expectations — zero executor calls (no provider, no agent loop, no network).
pub fn regrade(records: PathBuf, suite: PathBuf) -> Result<SuiteReport> {
    omnesagent_eval::regrade(&records, &suite)
}

/// Compare `report` against a baseline `--format json` report, restricted to the
/// suite's `trustworthy_evals.json` filter.
pub fn compare(suite: PathBuf, baseline: PathBuf, report: &SuiteReport) -> Result<Comparison> {
    let baseline_json = std::fs::read_to_string(&baseline)
        .with_context(|| format!("reading baseline eval report {}", baseline.display()))?;
    let trustworthy = omnesagent_eval::load_trustworthy_for_suite(&suite)?;
    omnesagent_eval::compare(&baseline_json, report, &trustworthy)
}

/// Output format for the eval report.
#[derive(Copy, Clone, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum OutputFormat {
    /// Human-readable table.
    Table,
    /// Machine-readable JSON, for CI artifacts.
    Json,
}

/// Render a suite report in the requested format.
pub fn print_report(report: &SuiteReport, format: OutputFormat) {
    match format {
        OutputFormat::Json => println!("{}", report.to_json()),
        OutputFormat::Table => println!("{}", report.render_table()),
    }
}
