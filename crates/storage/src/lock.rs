//! Cross-process vault lock.
//!
//! Any process that writes to the vault (the desktop app while it has the
//! vault open, `localvault init`, crash recovery) must hold an exclusive OS
//! lock on `vault/vault.lock`. The OS releases it automatically if the
//! process exits or crashes, so a stale lock can't block the user forever.
//!
//! Readers don't need it: every file is replaced atomically, so a reader
//! always sees a complete old or new version.

use localvault_core::{LvError, LvResult};
use std::fs::{self, File, OpenOptions, TryLockError};

use crate::paths::VaultPaths;
use crate::permissions::{restrict_dir_permissions, restrict_file_permissions};

/// Holds the exclusive vault lock until dropped.
#[derive(Debug)]
pub struct VaultLock {
    _file: File,
}

impl VaultLock {
    /// Take the lock without waiting. `Ok(None)` means another process (or
    /// another handle in this process) already holds it.
    pub fn try_acquire(paths: &VaultPaths) -> LvResult<Option<VaultLock>> {
        let dir = paths.vault_dir();
        if !dir.exists() {
            fs::create_dir_all(&dir).map_err(LvError::Io)?;
            restrict_dir_permissions(&dir)?;
        }
        let path = paths.lock_file();
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(LvError::Io)?;
        let _ = restrict_file_permissions(&path);

        match file.try_lock() {
            Ok(()) => Ok(Some(VaultLock { _file: file })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(LvError::Io(e)),
        }
    }
}

/// Run crash recovery only if nobody else holds the vault lock right now.
/// (If another LocalVault process has the vault open, it owns recovery.)
pub fn recover_if_unlocked(paths: &VaultPaths) -> LvResult<()> {
    if !paths.vault_dir().exists() {
        return Ok(());
    }
    if let Some(_lock) = VaultLock::try_acquire(paths)? {
        crate::transaction::recover(paths)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn second_holder_is_refused_until_first_releases() {
        let dir = tempdir().unwrap();
        let paths = VaultPaths::new(dir.path().to_path_buf());

        let first = VaultLock::try_acquire(&paths).unwrap();
        assert!(first.is_some());
        assert!(VaultLock::try_acquire(&paths).unwrap().is_none(), "must be exclusive");

        drop(first);
        assert!(VaultLock::try_acquire(&paths).unwrap().is_some(), "released on drop");
    }
}
