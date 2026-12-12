//! Agent evaluation harness for OmnesAgent.

pub mod case;
pub mod compare;
pub mod grader;
pub mod judge;
pub mod observer;
pub mod record;
pub mod replay;
pub mod report;
pub mod runner;
pub mod store;
pub mod tools;

pub use case::{LlmTrace, TraceExpects};
pub use compare::{Comparison, compare, load_trustworthy_for_suite};
pub use record::RunRecord;
pub use report::{CaseReport, SuiteReport};
pub use runner::{regrade, run_case, run_suite, run_suite_with_records};

use std::str::FromStr;

/// How an evaluation suite is executed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Deterministic replay against scripted LLM responses — no network, no cost.
    Replay,
    /// Live execution against a real provider. Added in a later phase; the Phase 0
    /// runner returns a clear error so the variant can already be parsed from the CLI.
    Live,
}

impl FromStr for Mode {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "replay" => Ok(Mode::Replay),
            "live" => Ok(Mode::Live),
            other => anyhow::bail!("unknown eval mode '{other}' (expected 'replay' or 'live')"),
        }
    }
}

impl std::fmt::Display for Mode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Mode::Replay => "replay",
            Mode::Live => "live",
        })
    }
}
