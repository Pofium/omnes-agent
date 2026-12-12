//! Persistence for [`RunRecord`]s so a suite can be re-graded offline
//! (`omnesagent eval --regrade`) without re-invoking the executor.
//!
//! Each record is one JSON file named after the case it came from, holding both
//! the case name and the captured run. Re-grading pairs a loaded record with the
//! expectations already present in the suite directory, so the executor is
//! called zero times.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::record::RunRecord;

/// A persisted run, keyed by the case it was produced from.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordedRun {
    /// Case name — the fixture file stem within the suite directory.
    pub case: String,
    /// The captured run.
    pub record: RunRecord,
}

/// Persist `record` as `<dir>/<case>.json`, creating `dir` if needed. Returns the
/// path written.
pub fn save_record(dir: &Path, case: &str, record: &RunRecord) -> Result<PathBuf> {
    let path = record_path(dir, case)?;
    std::fs::create_dir_all(dir)
        .with_context(|| format!("failed to create records directory {}", dir.display()))?;
    let recorded = RecordedRun {
        case: case.to_string(),
        record: record.clone(),
    };
    let json = serde_json::to_string_pretty(&recorded).context("failed to serialize run record")?;
    std::fs::write(&path, json).with_context(|| format!("failed to write {}", path.display()))?;
    Ok(path)
}

/// Load every `*.json` record under `dir`, sorted by case name. A missing
/// directory yields an empty set.
pub fn load_records(dir: &Path) -> Result<Vec<RecordedRun>> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in
        std::fs::read_dir(dir).with_context(|| format!("failed to read {}", dir.display()))?
    {
        let path = entry?.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let raw = std::fs::read_to_string(&path)
            .with_context(|| format!("failed to read {}", path.display()))?;
        let recorded: RecordedRun = serde_json::from_str(&raw)
            .with_context(|| format!("invalid run record {}", path.display()))?;
        out.push(recorded);
    }
    out.sort_by(|a, b| a.case.cmp(&b.case));
    Ok(out)
}

/// Resolve `<dir>/<case>.json`, rejecting case names that would escape `dir`.
fn record_path(dir: &Path, case: &str) -> Result<PathBuf> {
    let safe = !case.is_empty()
        && !case.contains('/')
        && !case.contains('\\')
        && case != "."
        && case != "..";
    if !safe {
        anyhow::bail!("invalid eval case name for record: {case:?}");
    }
    Ok(dir.join(format!("{case}.json")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> RunRecord {
        RunRecord {
            final_response: "done".into(),
            history: Vec::new(),
            tools_called: vec!["shell".into()],
            all_tools_succeeded: true,
            input_tokens: 10,
            output_tokens: 5,
        }
    }

    #[test]
    fn round_trips_a_record() {
        let dir = tempfile::tempdir().unwrap();
        save_record(dir.path(), "echo-basic", &sample()).unwrap();
        let loaded = load_records(dir.path()).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].case, "echo-basic");
        assert_eq!(loaded[0].record.final_response, "done");
        assert_eq!(loaded[0].record.tools_called, vec!["shell".to_string()]);
        assert_eq!(loaded[0].record.output_tokens, 5);
    }

    #[test]
    fn missing_directory_loads_empty() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load_records(&dir.path().join("absent")).unwrap().is_empty());
    }

    #[test]
    fn rejects_case_names_that_escape_the_directory() {
        let dir = tempfile::tempdir().unwrap();
        assert!(save_record(dir.path(), "../escape", &sample()).is_err());
        assert!(save_record(dir.path(), "a/b", &sample()).is_err());
        assert!(save_record(dir.path(), "", &sample()).is_err());
    }

    #[test]
    fn records_load_sorted_by_case() {
        let dir = tempfile::tempdir().unwrap();
        save_record(dir.path(), "zeta", &sample()).unwrap();
        save_record(dir.path(), "alpha", &sample()).unwrap();
        let loaded = load_records(dir.path()).unwrap();
        assert_eq!(
            loaded.iter().map(|r| r.case.as_str()).collect::<Vec<_>>(),
            vec!["alpha", "zeta"]
        );
    }
}
