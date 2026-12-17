//! Atomic config/file writes preserving symlinks (R9) and hot-exit crash-safe backups (R8).

use crate::error::EditorError;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Atomically write `bytes` to `target`:
/// - For symlinks: writes in-place so the symlink is preserved (R9 from `rokartur/rscode`).
/// - For regular/new files: writes to a sibling temporary file and renames over `target`.
pub fn atomic_write_preserving_symlink(target: &Path, bytes: &[u8]) -> Result<(), EditorError> {
    if let Ok(meta) = fs::symlink_metadata(target)
        && meta.file_type().is_symlink()
    {
        fs::write(target, bytes).map_err(EditorError::Io)?;
        return Ok(());
    }

    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(EditorError::Io)?;

    let file_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("buffer");
    let tmp_path = parent.join(format!(".{file_name}.omnes-tmp-{}", std::process::id()));
    fs::write(&tmp_path, bytes).map_err(EditorError::Io)?;

    // On Windows, fs::rename fails if target exists; remove-then-rename fallback handles it cleanly.
    if let Err(rename_err) = fs::rename(&tmp_path, target) {
        if target.exists() {
            let _ = fs::remove_file(target);
            fs::rename(&tmp_path, target).map_err(|e| {
                let _ = fs::remove_file(&tmp_path);
                EditorError::Io(std::io::Error::new(
                    e.kind(),
                    format!("atomic rename failed: {e} (initial: {rename_err})"),
                ))
            })?;
        } else {
            let _ = fs::remove_file(&tmp_path);
            return Err(EditorError::Io(rename_err));
        }
    }
    Ok(())
}

/// Persisted snapshot of an unsaved dirty buffer for hot-exit crash recovery (R8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BufferBackup {
    pub path: String,
    pub base_rev: u64,
    pub content: String,
    pub byte_len: usize,
}

/// Manages hot-exit backup files in a dedicated backup directory.
pub struct HotExitBackupStore {
    root: PathBuf,
}

impl HotExitBackupStore {
    #[must_use]
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    fn slot_path(&self, buffer_path: &Path) -> PathBuf {
        let mut hash: u64 = 0xcbf29ce484222325;
        for b in buffer_path.to_string_lossy().as_bytes() {
            hash ^= u64::from(*b);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        self.root.join(format!("backup_{hash:016x}.json"))
    }

    /// Persist a dirty buffer snapshot atomically.
    pub fn save_backup(
        &self,
        buffer_path: &Path,
        base_rev: u64,
        content: &str,
    ) -> Result<PathBuf, EditorError> {
        let backup = BufferBackup {
            path: buffer_path.to_string_lossy().into_owned(),
            base_rev,
            content: content.to_string(),
            byte_len: content.len(),
        };
        let encoded = serde_json::to_vec(&backup)
            .map_err(|e| EditorError::Io(std::io::Error::other(e.to_string())))?;
        let slot = self.slot_path(buffer_path);
        atomic_write_preserving_symlink(&slot, &encoded)?;
        Ok(slot)
    }

    /// Load an existing backup for `buffer_path`, verifying byte-length integrity.
    pub fn load_backup(&self, buffer_path: &Path) -> Result<Option<BufferBackup>, EditorError> {
        let slot = self.slot_path(buffer_path);
        if !slot.exists() {
            return Ok(None);
        }
        let raw = fs::read(&slot).map_err(EditorError::Io)?;
        let backup: BufferBackup = serde_json::from_slice(&raw)
            .map_err(|e| EditorError::Io(std::io::Error::new(std::io::ErrorKind::InvalidData, e)))?;
        if backup.byte_len != backup.content.len() {
            return Err(EditorError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "backup integrity check failed",
            )));
        }
        Ok(Some(backup))
    }

    /// Discard a backup after the buffer is cleanly saved or closed.
    pub fn discard_backup(&self, buffer_path: &Path) -> Result<(), EditorError> {
        let slot = self.slot_path(buffer_path);
        if slot.exists() {
            fs::remove_file(&slot).map_err(EditorError::Io)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn atomic_write_creates_and_overwrites_cleanly() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("settings.json");
        atomic_write_preserving_symlink(&file, b"{\"v\":1}").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "{\"v\":1}");
        atomic_write_preserving_symlink(&file, b"{\"v\":2}").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "{\"v\":2}");
    }

    #[test]
    fn hot_exit_backup_round_trips_and_discards() {
        let dir = tempdir().unwrap();
        let store = HotExitBackupStore::new(dir.path().join("backups"));
        let buf = PathBuf::from("src/main.rs");

        store.save_backup(&buf, 3, "fn main() {}\n").unwrap();
        let restored = store.load_backup(&buf).unwrap().expect("backup present");
        assert_eq!(restored.base_rev, 3);
        assert_eq!(restored.content, "fn main() {}\n");

        store.discard_backup(&buf).unwrap();
        assert!(store.load_backup(&buf).unwrap().is_none());
    }
}
