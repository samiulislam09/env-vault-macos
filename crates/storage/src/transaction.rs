//! Crash-safe multi-file transactions (redo log).
//!
//! A single file is updated atomically by `atomic_write` (temp file + fsync +
//! rename). Many vault operations, however, touch several files: e.g. creating
//! an environment writes its record, the project record and the manifest. A
//! crash between those writes would leave the vault inconsistent.
//!
//! `Transaction` makes such a group all-or-nothing:
//!
//! 1. **Stage**: every new file is written (encrypted bytes, fsynced) into
//!    `journal/<tx-id>/`. Nothing in the live vault changes yet.
//! 2. **Commit point**: `journal/<tx-id>.journal` is written atomically. It
//!    lists every write (staged file → target) and delete. Before this file
//!    exists the transaction never happened; after it exists it *will* happen.
//! 3. **Apply**: staged files are renamed over their targets, deletes are
//!    performed, directories are fsynced.
//! 4. **Clean up**: the journal entry and staging directory are removed.
//!
//! `recover` (run before every unlock) finishes committed transactions that
//! were interrupted during step 3/4 (re-applying is idempotent) and discards
//! staging directories that never reached the commit point.
//!
//! Journal entries contain only file names (UUIDs), never secrets.

use localvault_core::{LvError, LvResult};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

use crate::atomic::atomic_write;
use crate::paths::VaultPaths;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Op {
    /// Paths are relative to the vault directory.
    Write { staged: String, target: String },
    Delete { target: String },
}

#[derive(Debug, Serialize, Deserialize)]
struct JournalEntry {
    version: u32,
    id: String,
    ops: Vec<Op>,
}

const JOURNAL_VERSION: u32 = 1;

enum Pending {
    Write { target: PathBuf, bytes: Vec<u8> },
    Delete { target: PathBuf },
}

/// A group of file writes/deletes inside the vault directory that is applied
/// atomically with respect to crashes. Build it up, then `commit()`.
pub struct Transaction {
    paths: VaultPaths,
    pending: Vec<Pending>,
}

impl Transaction {
    pub fn new(paths: &VaultPaths) -> Self {
        Self { paths: paths.clone(), pending: Vec::new() }
    }

    /// Queue writing `bytes` to `target` (must be inside the vault directory).
    pub fn write(&mut self, target: impl Into<PathBuf>, bytes: Vec<u8>) -> &mut Self {
        self.pending.push(Pending::Write { target: target.into(), bytes });
        self
    }

    /// Queue deleting `target` (missing files are fine).
    pub fn delete(&mut self, target: impl Into<PathBuf>) -> &mut Self {
        self.pending.push(Pending::Delete { target: target.into() });
        self
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Stage, commit and apply. On error before the commit point nothing in
    /// the vault has changed; after it, `recover` will finish the job.
    pub fn commit(self) -> LvResult<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let vault_dir = self.paths.vault_dir();
        let journal_dir = self.paths.journal_dir();
        fs::create_dir_all(&journal_dir).map_err(LvError::Io)?;

        let id = Uuid::new_v4().to_string();
        let stage_dir = journal_dir.join(&id);
        fs::create_dir_all(&stage_dir).map_err(LvError::Io)?;

        // 1. Stage
        let mut ops = Vec::with_capacity(self.pending.len());
        let staged = (|| -> LvResult<()> {
            for (i, p) in self.pending.iter().enumerate() {
                match p {
                    Pending::Write { target, bytes } => {
                        let staged = stage_dir.join(format!("{i}.stage"));
                        atomic_write(&staged, bytes)?;
                        ops.push(Op::Write {
                            staged: rel(&vault_dir, &staged)?,
                            target: rel(&vault_dir, target)?,
                        });
                    }
                    Pending::Delete { target } => {
                        ops.push(Op::Delete { target: rel(&vault_dir, target)? });
                    }
                }
            }
            Ok(())
        })();
        if let Err(e) = staged {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err(e);
        }

        // 2. Commit point
        let entry = JournalEntry { version: JOURNAL_VERSION, id: id.clone(), ops };
        let entry_bytes = serde_json::to_vec(&entry)
            .map_err(|e| LvError::Serialization(format!("Journal serialization failed: {e}")))?;
        let entry_path = journal_dir.join(format!("{id}.journal"));
        if let Err(e) = atomic_write(&entry_path, &entry_bytes) {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err(e);
        }

        // 3 + 4. Apply and clean up
        apply(&vault_dir, &entry)?;
        finish(&journal_dir, &id);
        Ok(())
    }
}

/// Path of `p` relative to the vault dir; rejects anything outside it.
fn rel(vault_dir: &Path, p: &Path) -> LvResult<String> {
    let r = p.strip_prefix(vault_dir).map_err(|_| {
        LvError::InvalidPath(format!("{} is outside the vault directory", p.display()))
    })?;
    safe_rel(r.to_string_lossy().as_ref())
}

/// Accept only plain relative paths (no `..`, no absolute paths).
fn safe_rel(r: &str) -> LvResult<String> {
    let path = Path::new(r);
    if r.is_empty()
        || path.is_absolute()
        || path.components().any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return Err(LvError::InvalidPath(format!("unsafe journal path: {r}")));
    }
    Ok(r.replace('\\', "/"))
}

/// Idempotent: safe to run again after a crash part-way through.
fn apply(vault_dir: &Path, entry: &JournalEntry) -> LvResult<()> {
    let mut touched_dirs: Vec<PathBuf> = Vec::new();
    for op in &entry.ops {
        match op {
            Op::Write { staged, target } => {
                let staged = vault_dir.join(safe_rel(staged)?);
                let target = vault_dir.join(safe_rel(target)?);
                if staged.exists() {
                    if let Some(parent) = target.parent() {
                        fs::create_dir_all(parent).map_err(LvError::Io)?;
                        touched_dirs.push(parent.to_path_buf());
                    }
                    fs::rename(&staged, &target).map_err(|e| {
                        LvError::AtomicWriteFailed(format!(
                            "Failed to apply {}: {e}",
                            target.display()
                        ))
                    })?;
                }
                // staged missing => this write was already applied before a crash
            }
            Op::Delete { target } => {
                let target = vault_dir.join(safe_rel(target)?);
                match fs::remove_file(&target) {
                    Ok(()) => {
                        if let Some(parent) = target.parent() {
                            touched_dirs.push(parent.to_path_buf());
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(LvError::Io(e)),
                }
            }
        }
    }
    touched_dirs.sort();
    touched_dirs.dedup();
    for d in touched_dirs {
        sync_dir(&d);
    }
    Ok(())
}

fn finish(journal_dir: &Path, id: &str) {
    let _ = fs::remove_file(journal_dir.join(format!("{id}.journal")));
    let _ = fs::remove_dir_all(journal_dir.join(id));
    sync_dir(journal_dir);
}

fn sync_dir(dir: &Path) {
    #[cfg(unix)]
    if let Ok(f) = fs::File::open(dir) {
        let _ = f.sync_all();
    }
    #[cfg(not(unix))]
    let _ = dir;
}

/// Finish interrupted committed transactions and discard uncommitted ones.
/// Returns how many committed transactions were completed.
pub fn recover(paths: &VaultPaths) -> LvResult<usize> {
    let journal_dir = paths.journal_dir();
    if !journal_dir.exists() {
        return Ok(0);
    }
    let vault_dir = paths.vault_dir();

    let mut entries: Vec<PathBuf> = Vec::new();
    let mut stage_dirs: Vec<PathBuf> = Vec::new();
    for item in fs::read_dir(&journal_dir).map_err(LvError::Io)? {
        let path = item.map_err(LvError::Io)?.path();
        if path.extension().and_then(|e| e.to_str()) == Some("journal") {
            entries.push(path);
        } else if path.is_dir() {
            stage_dirs.push(path);
        } else {
            // stray temp files from an interrupted atomic_write
            let _ = fs::remove_file(&path);
        }
    }

    let mut completed = 0;
    let mut committed_ids = std::collections::HashSet::new();
    for path in entries {
        let bytes = fs::read(&path).map_err(LvError::Io)?;
        let entry: JournalEntry = serde_json::from_slice(&bytes).map_err(|e| {
            LvError::Serialization(format!(
                "Unreadable journal entry {} ({e}); refusing to open the vault until it is inspected",
                path.display()
            ))
        })?;
        if entry.version > JOURNAL_VERSION {
            return Err(LvError::Serialization(
                "Vault journal was written by a newer LocalVault; please update the app".into(),
            ));
        }
        apply(&vault_dir, &entry)?;
        committed_ids.insert(entry.id.clone());
        finish(&journal_dir, &entry.id);
        completed += 1;
    }

    // Staging dirs with no journal entry never reached the commit point.
    for d in stage_dirs {
        let id = d.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if !committed_ids.contains(&id) {
            let _ = fs::remove_dir_all(&d);
        }
    }
    Ok(completed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn setup() -> (tempfile::TempDir, VaultPaths) {
        let dir = tempdir().unwrap();
        let paths = VaultPaths::new(dir.path().to_path_buf());
        paths.initialize_directories().unwrap();
        (dir, paths)
    }

    #[test]
    fn commit_applies_writes_and_deletes() {
        let (_d, paths) = setup();
        let a = paths.records_dir().join("a.enc");
        let b = paths.records_dir().join("b.enc");
        fs::write(&b, b"old").unwrap();

        let mut tx = Transaction::new(&paths);
        tx.write(&a, b"new-a".to_vec()).delete(&b).write(paths.manifest_file(), b"m".to_vec());
        tx.commit().unwrap();

        assert_eq!(fs::read(&a).unwrap(), b"new-a");
        assert!(!b.exists());
        assert_eq!(fs::read(paths.manifest_file()).unwrap(), b"m");
        // nothing left behind
        assert_eq!(fs::read_dir(paths.journal_dir()).unwrap().count(), 0);
    }

    #[test]
    fn crash_after_commit_point_is_rolled_forward() {
        let (_d, paths) = setup();
        let rec = paths.records_dir().join("r.enc");
        let old = paths.records_dir().join("old.enc");
        fs::write(&old, b"x").unwrap();

        // Simulate: staged + journal written, then crash before apply.
        let id = "11111111-1111-4111-8111-111111111111";
        let stage = paths.journal_dir().join(id);
        fs::create_dir_all(&stage).unwrap();
        fs::write(stage.join("0.stage"), b"record").unwrap();
        fs::write(stage.join("1.stage"), b"manifest").unwrap();
        let entry = JournalEntry {
            version: 1,
            id: id.into(),
            ops: vec![
                Op::Write { staged: format!("journal/{id}/0.stage"), target: "records/r.enc".into() },
                Op::Delete { target: "records/old.enc".into() },
                Op::Write { staged: format!("journal/{id}/1.stage"), target: "manifest.enc".into() },
            ],
        };
        fs::write(paths.journal_dir().join(format!("{id}.journal")), serde_json::to_vec(&entry).unwrap()).unwrap();

        assert_eq!(recover(&paths).unwrap(), 1);
        assert_eq!(fs::read(&rec).unwrap(), b"record");
        assert!(!old.exists());
        assert_eq!(fs::read(paths.manifest_file()).unwrap(), b"manifest");
        assert_eq!(fs::read_dir(paths.journal_dir()).unwrap().count(), 0);
    }

    #[test]
    fn crash_mid_apply_is_completed_idempotently() {
        let (_d, paths) = setup();
        let id = "22222222-2222-4222-8222-222222222222";
        let stage = paths.journal_dir().join(id);
        fs::create_dir_all(&stage).unwrap();
        // first write already applied (staged file gone), second still staged
        fs::write(paths.records_dir().join("a.enc"), b"A").unwrap();
        fs::write(stage.join("1.stage"), b"B").unwrap();
        let entry = JournalEntry {
            version: 1,
            id: id.into(),
            ops: vec![
                Op::Write { staged: format!("journal/{id}/0.stage"), target: "records/a.enc".into() },
                Op::Write { staged: format!("journal/{id}/1.stage"), target: "records/b.enc".into() },
            ],
        };
        fs::write(paths.journal_dir().join(format!("{id}.journal")), serde_json::to_vec(&entry).unwrap()).unwrap();

        recover(&paths).unwrap();
        assert_eq!(fs::read(paths.records_dir().join("a.enc")).unwrap(), b"A");
        assert_eq!(fs::read(paths.records_dir().join("b.enc")).unwrap(), b"B");
    }

    #[test]
    fn crash_before_commit_point_changes_nothing() {
        let (_d, paths) = setup();
        fs::write(paths.manifest_file(), b"original").unwrap();
        let stage = paths.journal_dir().join("33333333-3333-4333-8333-333333333333");
        fs::create_dir_all(&stage).unwrap();
        fs::write(stage.join("0.stage"), b"half-written").unwrap();

        assert_eq!(recover(&paths).unwrap(), 0);
        assert_eq!(fs::read(paths.manifest_file()).unwrap(), b"original");
        assert!(!stage.exists());
    }

    #[test]
    fn rejects_paths_outside_vault() {
        let (_d, paths) = setup();
        let mut tx = Transaction::new(&paths);
        tx.write(std::env::temp_dir().join("evil.txt"), b"x".to_vec());
        assert!(tx.commit().is_err());

        let entry = JournalEntry {
            version: 1,
            id: "44444444-4444-4444-8444-444444444444".into(),
            ops: vec![Op::Delete { target: "../../etc/hosts".into() }],
        };
        assert!(apply(&paths.vault_dir(), &entry).is_err());
    }
}
