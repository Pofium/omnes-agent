//! Shadow-checkpoint guard (opt-in builtin hook).
//!
//! Before a matching tool rewrites a file, the guard copies the file's current
//! content into a shadow directory so it can be recovered if the write is
//! regretted. It is advisory: it never changes the tool's arguments and never
//! blocks the call — failures (missing directory, unreadable file) are logged
//! and ignored.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::hooks::traits::{HookHandler, HookResult};
use omnesagent_config::schema::ShadowCheckpointConfig;

/// Tool argument keys that carry the target file path (checked in order).
const PATH_ARG_KEYS: [&str; 2] = ["path", "file_path"];

/// Snapshot index, one JSON object per line. It records the source path a
/// snapshot belongs to, so `/rewind` can map a snapshot file back onto the
/// file it came from.
const MANIFEST_FILE: &str = "manifest.jsonl";

/// One line of `manifest.jsonl`: which file was snapshotted, by which tool,
/// and into which snapshot file.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct ShadowManifestEntry {
    /// Path of the file that was snapshotted, as the tool named it.
    source_path: String,
    /// Tool that triggered the snapshot.
    tool: String,
    /// Snapshot file name inside the shadow directory.
    snapshot: String,
    /// Capture time in unix milliseconds (audit ordering only).
    captured_at_unix_ms: u64,
}

/// Outcome of [`rewind_shadow`].
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RewindReport {
    /// Source files whose pre-mutation content was restored.
    pub restored: Vec<String>,
    /// Source files whose snapshot was missing or could not be written back.
    pub failed: Vec<String>,
}

impl RewindReport {
    /// Number of files restored.
    pub fn restored_count(&self) -> usize {
        self.restored.len()
    }

    /// True when the manifest held nothing to restore.
    pub fn is_empty(&self) -> bool {
        self.restored.is_empty() && self.failed.is_empty()
    }
}

/// Restore every file recorded in the shadow manifest from the latest snapshot
/// taken before it was last mutated — the filesystem half of `/rewind`.
///
/// The last entry per source path wins: the hook appends in capture order, so
/// the final line for a given file is the snapshot taken immediately before its
/// most recent mutation. Missing manifests or snapshots are reported, never
/// fatal, so a rewind degrades to a no-op instead of failing the session.
pub fn rewind_shadow(dir: &Path) -> RewindReport {
    let manifest = dir.join(MANIFEST_FILE);
    let contents = match std::fs::read_to_string(&manifest) {
        Ok(contents) => contents,
        Err(_) => return RewindReport::default(),
    };

    let mut latest: BTreeMap<String, ShadowManifestEntry> = BTreeMap::new();
    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(entry) = serde_json::from_str::<ShadowManifestEntry>(trimmed) {
            latest.insert(entry.source_path.clone(), entry);
        }
    }

    let mut report = RewindReport::default();
    for (source, entry) in latest {
        let snapshot = dir.join(&entry.snapshot);
        match std::fs::read(&snapshot) {
            Ok(bytes) => match std::fs::write(&source, &bytes) {
                Ok(()) => report.restored.push(source),
                Err(error) => {
                    ::omnesagent_log::record!(
                        WARN,
                        ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Fail)
                            .with_outcome(::omnesagent_log::EventOutcome::Failure)
                            .with_attrs(::serde_json::json!({
                                "hook": "shadow-checkpoint",
                                "path": source,
                                "snapshot": snapshot.to_string_lossy(),
                                "error": error.to_string(),
                            })),
                        "rewind could not write a snapshot back to its source file"
                    );
                    report.failed.push(source);
                }
            },
            Err(error) => {
                ::omnesagent_log::record!(
                    WARN,
                    ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Note)
                        .with_outcome(::omnesagent_log::EventOutcome::Unknown)
                        .with_attrs(::serde_json::json!({
                            "hook": "shadow-checkpoint",
                            "path": source,
                            "snapshot": snapshot.to_string_lossy(),
                            "error": error.to_string(),
                        })),
                    "rewind could not read a snapshot"
                );
                report.failed.push(source);
            }
        }
    }
    report
}

/// Snapshots a file's current content before a matching tool rewrites it.
pub struct ShadowCheckpointHook {
    config: ShadowCheckpointConfig,
}

impl ShadowCheckpointHook {
    pub fn new(config: ShadowCheckpointConfig) -> Self {
        Self { config }
    }

    fn matches(&self, tool: &str) -> bool {
        self.config
            .tool_patterns
            .iter()
            .any(|pattern| pattern.eq_ignore_ascii_case(tool))
    }

    /// Deterministic, collision-resistant snapshot name inside `dir`.
    fn snapshot_path(&self, tool: &str, source: &Path) -> PathBuf {
        let mut hasher = DefaultHasher::new();
        source.to_string_lossy().hash(&mut hasher);
        let digest = hasher.finish();
        let base = source
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("snapshot");
        Path::new(&self.config.dir).join(format!("{digest:016x}-{tool}-{base}"))
    }

    fn target_path<'a>(&self, args: &'a Value) -> Option<&'a str> {
        PATH_ARG_KEYS
            .iter()
            .find_map(|key| args.get(*key).and_then(|value| value.as_str()))
    }

    async fn snapshot(&self, tool: &str, path: &str) {
        if self.config.dir.is_empty() {
            return;
        }
        let source = Path::new(path);
        // Only regular files have content worth preserving; a new or absent
        // file is a no-op, not an error.
        let metadata = match tokio::fs::metadata(source).await {
            Ok(metadata) => metadata,
            Err(_) => return,
        };
        if !metadata.is_file() {
            return;
        }

        if let Err(error) = tokio::fs::create_dir_all(&self.config.dir).await {
            ::omnesagent_log::record!(
                WARN,
                ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Fail)
                    .with_outcome(::omnesagent_log::EventOutcome::Failure)
                    .with_attrs(::serde_json::json!({
                        "hook": "shadow-checkpoint",
                        "dir": self.config.dir,
                        "error": error.to_string(),
                    })),
                "shadow checkpoint could not create the shadow directory"
            );
            return;
        }

        let bytes = match tokio::fs::read(source).await {
            Ok(bytes) => bytes,
            Err(error) => {
                ::omnesagent_log::record!(
                    WARN,
                    ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Note)
                        .with_outcome(::omnesagent_log::EventOutcome::Unknown)
                        .with_attrs(::serde_json::json!({
                            "hook": "shadow-checkpoint",
                            "path": path,
                            "error": error.to_string(),
                        })),
                    "shadow checkpoint could not read the file to snapshot"
                );
                return;
            }
        };

        let destination = self.snapshot_path(tool, source);
        match tokio::fs::write(&destination, &bytes).await {
            Ok(()) => {
                ::omnesagent_log::record!(
                    INFO,
                    ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Note)
                        .with_attrs(::serde_json::json!({
                            "hook": "shadow-checkpoint",
                            "tool": tool,
                            "path": path,
                            "snapshot": destination.to_string_lossy(),
                        })),
                    "shadow checkpoint captured a pre-mutation snapshot"
                );
                self.append_manifest(tool, source, &destination).await;
            }
            Err(error) => {
                ::omnesagent_log::record!(
                    WARN,
                    ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Fail)
                        .with_outcome(::omnesagent_log::EventOutcome::Failure)
                        .with_attrs(::serde_json::json!({
                            "hook": "shadow-checkpoint",
                            "path": path,
                            "snapshot": destination.to_string_lossy(),
                            "error": error.to_string(),
                        })),
                    "shadow checkpoint could not write the snapshot"
                );
            }
        }
    }

    /// Append one line to `manifest.jsonl` mapping the snapshot file back to
    /// its source path. Failures are advisory: `/rewind` simply will not see
    /// the entry, but the snapshot itself is already safely on disk.
    async fn append_manifest(&self, tool: &str, source: &Path, snapshot: &Path) {
        let entry = ShadowManifestEntry {
            source_path: source.to_string_lossy().into_owned(),
            tool: tool.to_string(),
            snapshot: snapshot
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            captured_at_unix_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|elapsed| elapsed.as_millis() as u64)
                .unwrap_or(0),
        };
        let line = match serde_json::to_string(&entry) {
            Ok(line) => line,
            Err(error) => {
                ::omnesagent_log::record!(
                    WARN,
                    ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Fail)
                        .with_outcome(::omnesagent_log::EventOutcome::Failure)
                        .with_attrs(::serde_json::json!({
                            "hook": "shadow-checkpoint",
                            "path": source.to_string_lossy(),
                            "error": error.to_string(),
                        })),
                    "shadow checkpoint could not serialize a manifest entry"
                );
                return;
            }
        };
        let manifest = Path::new(&self.config.dir).join(MANIFEST_FILE);
        if let Err(error) = Self::append_line(&manifest, &line).await {
            ::omnesagent_log::record!(
                WARN,
                ::omnesagent_log::Event::new(module_path!(), ::omnesagent_log::Action::Fail)
                    .with_outcome(::omnesagent_log::EventOutcome::Failure)
                    .with_attrs(::serde_json::json!({
                        "hook": "shadow-checkpoint",
                        "manifest": manifest.to_string_lossy(),
                        "error": error.to_string(),
                    })),
                "shadow checkpoint could not append to the manifest"
            );
        }
    }

    /// Append `line` plus a trailing newline to `path`, creating the file when
    /// absent. Kept separate so `append_manifest` stays readable.
    async fn append_line(path: &Path, line: &str) -> std::io::Result<()> {
        use tokio::io::AsyncWriteExt;
        let mut file = tokio::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .await?;
        file.write_all(line.as_bytes()).await?;
        file.write_all(b"\n").await?;
        Ok(())
    }
}

#[async_trait]
impl HookHandler for ShadowCheckpointHook {
    fn name(&self) -> &str {
        "shadow-checkpoint"
    }

    fn priority(&self) -> i32 {
        0
    }

    async fn before_tool_call(&self, name: String, args: Value) -> HookResult<(String, Value)> {
        if self.matches(&name) {
            if let Some(path) = self.target_path(&args).map(str::to_string) {
                self.snapshot(&name, &path).await;
            }
        }
        // Advisory: the call always proceeds unchanged.
        HookResult::Continue((name, args))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hook(dir: &Path) -> ShadowCheckpointHook {
        ShadowCheckpointHook::new(ShadowCheckpointConfig {
            enabled: true,
            dir: dir.to_string_lossy().into_owned(),
            ..Default::default()
        })
    }

    #[tokio::test]
    async fn snapshots_existing_file_before_write() {
        let workspace = tempfile::tempdir().expect("temp dir");
        let shadow = workspace.path().join("shadow");
        let target = workspace.path().join("target.txt");
        std::fs::write(&target, b"original content").expect("seed file");

        let hook = hook(&shadow);
        let args = serde_json::json!({"path": target.to_string_lossy(), "content": "new"});
        let result = hook.before_tool_call("file_write".into(), args.clone()).await;
        assert!(!result.is_cancel(), "advisory guard must not cancel");

        let mut snapshots: Vec<_> = std::fs::read_dir(&shadow)
            .expect("shadow dir exists")
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name() != MANIFEST_FILE)
            .collect();
        assert_eq!(snapshots.len(), 1, "exactly one snapshot expected");
        let captured = std::fs::read(snapshots.pop().unwrap().path()).expect("read snapshot");
        assert_eq!(captured, b"original content");
    }

    #[tokio::test]
    async fn skips_non_matching_and_missing_files() {
        let workspace = tempfile::tempdir().expect("temp dir");
        let shadow = workspace.path().join("shadow");
        let hook = hook(&shadow);

        // Non-matching tool: no snapshot even for an existing file.
        let target = workspace.path().join("keep.txt");
        std::fs::write(&target, b"data").expect("seed file");
        hook.before_tool_call(
            "file_read".into(),
            serde_json::json!({"path": target.to_string_lossy()}),
        )
        .await;

        // Matching tool but the file does not exist: no snapshot, no error.
        hook.before_tool_call(
            "file_write".into(),
            serde_json::json!({"path": workspace.path().join("absent.txt").to_string_lossy()}),
        )
        .await;

        assert!(
            !shadow.exists() || std::fs::read_dir(&shadow).unwrap().next().is_none(),
            "nothing should be snapshotted"
        );
    }

    #[tokio::test]
    async fn passthrough_preserves_name_and_args() {
        let workspace = tempfile::tempdir().expect("temp dir");
        let hook = hook(&workspace.path().join("shadow"));
        let args = serde_json::json!({"path": "/nonexistent"});
        match hook.before_tool_call("file_edit".into(), args.clone()).await {
            HookResult::Continue((name, returned)) => {
                assert_eq!(name, "file_edit");
                assert_eq!(returned, args);
            }
            HookResult::Cancel(_) => panic!("shadow checkpoint must never cancel"),
        }
    }

    #[tokio::test]
    async fn rewind_restores_pre_mutation_content() {
        let workspace = tempfile::tempdir().expect("temp dir");
        let shadow = workspace.path().join("shadow");
        let target = workspace.path().join("target.txt");
        std::fs::write(&target, b"original content").expect("seed file");

        let hook = hook(&shadow);
        hook.before_tool_call(
            "file_write".into(),
            serde_json::json!({"path": target.to_string_lossy()}),
        )
        .await;
        // Simulate the mutation that the snapshot now guards against.
        std::fs::write(&target, b"mutated content").expect("mutate file");

        let report = rewind_shadow(&shadow);
        assert_eq!(report.restored_count(), 1);
        assert!(report.failed.is_empty());
        assert_eq!(
            std::fs::read(&target).expect("read restored file"),
            b"original content"
        );
    }

    #[tokio::test]
    async fn rewind_last_snapshot_wins() {
        let workspace = tempfile::tempdir().expect("temp dir");
        let shadow = workspace.path().join("shadow");
        let target = workspace.path().join("target.txt");

        let hook = hook(&shadow);
        // First capture then mutation, then a second capture then mutation.
        std::fs::write(&target, b"v1").expect("seed v1");
        hook.before_tool_call(
            "file_write".into(),
            serde_json::json!({"path": target.to_string_lossy()}),
        )
        .await;
        std::fs::write(&target, b"v2").expect("mutate v2");
        hook.before_tool_call(
            "file_write".into(),
            serde_json::json!({"path": target.to_string_lossy()}),
        )
        .await;
        std::fs::write(&target, b"v3").expect("mutate v3");

        let report = rewind_shadow(&shadow);
        assert_eq!(report.restored_count(), 1);
        // The most recent snapshot (taken before v3 was written) wins.
        assert_eq!(std::fs::read(&target).expect("read restored"), b"v2");
    }

    #[test]
    fn rewind_without_manifest_is_a_noop() {
        let workspace = tempfile::tempdir().expect("temp dir");
        let report = rewind_shadow(&workspace.path().join("missing"));
        assert!(report.is_empty());
        assert_eq!(report.restored_count(), 0);
    }

    #[test]
    fn rewind_reports_missing_snapshot() {
        let workspace = tempfile::tempdir().expect("temp dir");
        let shadow = workspace.path().join("shadow");
        std::fs::create_dir_all(&shadow).expect("create shadow dir");
        let manifest = format!(
            "{}\n",
            serde_json::json!({
                "source_path": workspace.path().join("gone.txt").to_string_lossy(),
                "tool": "file_write",
                "snapshot": "deadbeef-file_write-gone.txt",
                "captured_at_unix_ms": 1,
            })
        );
        std::fs::write(shadow.join(MANIFEST_FILE), manifest).expect("write manifest");

        let report = rewind_shadow(&shadow);
        assert_eq!(report.restored_count(), 0);
        assert_eq!(report.failed.len(), 1);
    }
}
