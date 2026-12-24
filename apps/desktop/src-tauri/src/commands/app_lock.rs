use localvault_storage::{recover_transactions, VaultLock, VaultPaths};
use std::sync::Mutex;

/// The desktop app's hold on the cross-process vault lock. Taken the first
/// time the vault is opened and kept for the life of the process, so no other
/// LocalVault process (another build, `localvault init`, …) can write while
/// this window can.
#[derive(Default)]
pub struct AppVaultLock(Mutex<Option<VaultLock>>);

pub const VAULT_BUSY: &str = "This vault is already open in another LocalVault window or process. \
Close it (or wait for the `localvault` command to finish) and try again.";

impl AppVaultLock {
    /// Take the lock if we don't have it yet, then finish/discard any
    /// interrupted transaction (safe: we are now the only writer).
    pub fn ensure(&self, paths: &VaultPaths) -> Result<(), String> {
        let mut guard = self.0.lock().map_err(|_| "Vault lock state poisoned".to_string())?;
        if guard.is_none() {
            match VaultLock::try_acquire(paths).map_err(|e| e.to_string())? {
                Some(lock) => *guard = Some(lock),
                None => return Err(VAULT_BUSY.to_string()),
            }
        }
        recover_transactions(paths).map_err(|e| e.to_string())?;
        Ok(())
    }
}
