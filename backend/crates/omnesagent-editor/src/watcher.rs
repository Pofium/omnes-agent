//! File-system event coalescer and watcher restart policy (Ф3 + R4 from rokartur/rscode).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Normalized file-system event kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FsEventKind {
    Created,
    Updated,
    Deleted,
}

/// Raw file-system notification event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawFsEvent {
    pub path: PathBuf,
    pub kind: FsEventKind,
    pub is_dir: bool,
}

/// Coalesced file-system event emitted to editor/workspace consumers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoalescedFsEvent {
    pub path: PathBuf,
    pub kind: FsEventKind,
}

fn canonical_key(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

/// Coalesce a batch of raw FS events following `rokartur/rscode` `files/src/watcher.rs::coalesce`:
/// - `Created` followed by `Deleted` cancels out (dropped).
/// - `Deleted` followed by `Created` becomes `Updated`.
/// - Deletes under a deleted parent directory are collapsed to the parent delete.
#[must_use]
pub fn coalesce_events(events: &[RawFsEvent]) -> Vec<CoalescedFsEvent> {
    let mut state: HashMap<String, (PathBuf, FsEventKind, bool)> = HashMap::new();

    for ev in events {
        let key = canonical_key(&ev.path);
        match state.get(&key).map(|(_, k, _)| *k) {
            None => {
                state.insert(key, (ev.path.clone(), ev.kind, ev.is_dir));
            }
            Some(FsEventKind::Created) => match ev.kind {
                FsEventKind::Deleted => {
                    state.remove(&key);
                }
                FsEventKind::Created | FsEventKind::Updated => {}
            },
            Some(FsEventKind::Deleted) => match ev.kind {
                FsEventKind::Created | FsEventKind::Updated => {
                    state.insert(key, (ev.path.clone(), FsEventKind::Updated, ev.is_dir));
                }
                FsEventKind::Deleted => {}
            },
            Some(FsEventKind::Updated) => match ev.kind {
                FsEventKind::Deleted => {
                    state.insert(key, (ev.path.clone(), FsEventKind::Deleted, ev.is_dir));
                }
                FsEventKind::Created | FsEventKind::Updated => {}
            },
        }
    }

    let deleted_dirs: Vec<String> = state
        .iter()
        .filter_map(|(k, (_, kind, is_dir))| {
            (*kind == FsEventKind::Deleted && *is_dir).then(|| format!("{k}/"))
        })
        .collect();

    let mut out: Vec<CoalescedFsEvent> = state
        .into_iter()
        .filter(|(k, (_, kind, _))| {
            if *kind != FsEventKind::Deleted {
                return true;
            }
            !deleted_dirs.iter().any(|prefix| k.starts_with(prefix))
        })
        .map(|(_, (path, kind, _))| CoalescedFsEvent { path, kind })
        .collect();

    out.sort_by(|a, b| canonical_key(&a.path).cmp(&canonical_key(&b.path)));
    out
}

/// 100ms delete-confirmation debouncer (rscode / VS Code #13665) so atomic rename-saves
/// are not misreported as file deletions.
pub struct DeleteDebouncer {
    delay: Duration,
    pending: HashMap<String, (PathBuf, Instant)>,
}

impl DeleteDebouncer {
    #[must_use]
    pub fn new(delay: Duration) -> Self {
        Self {
            delay,
            pending: HashMap::new(),
        }
    }

    /// Record a delete event; call [`Self::flush_ready`] after `delay` to confirm.
    pub fn record_delete(&mut self, path: PathBuf, now: Instant) {
        self.pending.insert(canonical_key(&path), (path, now));
    }

    /// Cancel a pending delete if the path was recreated/updated.
    pub fn cancel_delete(&mut self, path: &Path) {
        self.pending.remove(&canonical_key(path));
    }

    /// Drain deletes that have persisted longer than `delay`.
    pub fn flush_ready(&mut self, now: Instant) -> Vec<PathBuf> {
        let mut ready = Vec::new();
        self.pending.retain(|_, (path, seen_at)| {
            if now.duration_since(*seen_at) >= self.delay {
                ready.push(path.clone());
                false
            } else {
                true
            }
        });
        ready
    }
}

/// Bounded restart budget for `notify` watcher recovery (max 5 restarts, never for ENOSPC/EMFILE).
#[derive(Debug, Clone)]
pub struct WatcherRestartBudget {
    max_restarts: u32,
    restarts: u32,
}

impl WatcherRestartBudget {
    pub const DEFAULT_MAX_RESTARTS: u32 = 5;

    #[must_use]
    pub fn new(max_restarts: u32) -> Self {
        Self {
            max_restarts,
            restarts: 0,
        }
    }

    /// Return `true` if a restart is permitted for the given error code/message and increment count.
    pub fn try_consume(&mut self, error_message: &str) -> bool {
        let upper = error_message.to_uppercase();
        if upper.contains("ENOSPC") || upper.contains("EMFILE") {
            return false;
        }
        if self.restarts >= self.max_restarts {
            return false;
        }
        self.restarts += 1;
        true
    }

    #[must_use]
    pub fn count(&self) -> u32 {
        self.restarts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesce_drops_create_then_delete_and_turns_delete_create_into_update() {
        let events = vec![
            RawFsEvent {
                path: PathBuf::from("a.rs"),
                kind: FsEventKind::Created,
                is_dir: false,
            },
            RawFsEvent {
                path: PathBuf::from("a.rs"),
                kind: FsEventKind::Deleted,
                is_dir: false,
            },
            RawFsEvent {
                path: PathBuf::from("b.rs"),
                kind: FsEventKind::Deleted,
                is_dir: false,
            },
            RawFsEvent {
                path: PathBuf::from("b.rs"),
                kind: FsEventKind::Created,
                is_dir: false,
            },
        ];
        let out = coalesce_events(&events);
        assert_eq!(
            out,
            vec![CoalescedFsEvent {
                path: PathBuf::from("b.rs"),
                kind: FsEventKind::Updated,
            }]
        );
    }

    #[test]
    fn coalesce_collapses_child_deletes_under_deleted_dir() {
        let events = vec![
            RawFsEvent {
                path: PathBuf::from("src/sub"),
                kind: FsEventKind::Deleted,
                is_dir: true,
            },
            RawFsEvent {
                path: PathBuf::from("src/sub/file.rs"),
                kind: FsEventKind::Deleted,
                is_dir: false,
            },
        ];
        let out = coalesce_events(&events);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].path, PathBuf::from("src/sub"));
    }

    #[test]
    fn restart_budget_rejects_enospc_and_enforces_cap() {
        let mut budget = WatcherRestartBudget::new(2);
        assert!(!budget.try_consume("inotify ENOSPC watch limit reached"));
        assert!(!budget.try_consume("EMFILE too many open files"));
        assert!(budget.try_consume("transient io error"));
        assert!(budget.try_consume("transient io error"));
        assert!(!budget.try_consume("transient io error"));
    }
}
