use localvault_storage::VaultPaths;
use localvault_vault::{
    create_vault, unlock_vault, unlock_with_recovery, VaultCreated, VaultState,
};
use serde::{Deserialize, Serialize};
use tauri::State;

use super::app_lock::AppVaultLock;

#[derive(Debug, Serialize, Deserialize)]
pub struct VaultStatusResponse {
    pub exists: bool,
    pub is_unlocked: bool,
    pub vault_path: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct UnlockResponse {
    pub vault_id: String,
    pub workspace_count: usize,
    pub project_count: usize,
    pub environment_count: usize,
}

#[tauri::command]
pub async fn vault_status(
    state: State<'_, VaultState>,
    app_lock: State<'_, AppVaultLock>,
) -> Result<VaultStatusResponse, String> {
    let paths = VaultPaths::new(VaultPaths::default_vault_dir().map_err(|e| e.to_string())?);
    if paths.vault_dir().exists() {
        // Become the vault's writer and finish/discard any write interrupted
        // by a crash before reporting whether a vault exists.
        app_lock.ensure(&paths)?;
    }
    let exists = paths.vault_exists();
    let is_unlocked = state.is_unlocked();

    Ok(VaultStatusResponse {
        exists,
        is_unlocked,
        vault_path: paths.root_dir.to_string_lossy().to_string(),
    })
}

#[tauri::command]
pub async fn create_vault_cmd(
    password: String,
    state: State<'_, VaultState>,
    app_lock: State<'_, AppVaultLock>,
) -> Result<VaultCreated, String> {
    let paths = VaultPaths::new(VaultPaths::default_vault_dir().map_err(|e| e.to_string())?);
    app_lock.ensure(&paths)?;
    let created = create_vault(&paths, &password, None).map_err(|e| e.to_string())?;

    // Auto-unlock upon creation
    let unlocked = unlock_vault(&paths, &password).map_err(|e| e.to_string())?;
    state.set_unlocked(unlocked).map_err(|e| e.to_string())?;

    Ok(created)
}

#[tauri::command]
pub async fn unlock_vault_cmd(
    password: String,
    state: State<'_, VaultState>,
    app_lock: State<'_, AppVaultLock>,
) -> Result<UnlockResponse, String> {
    let paths = VaultPaths::new(VaultPaths::default_vault_dir().map_err(|e| e.to_string())?);
    app_lock.ensure(&paths)?;
    let mut unlocked = unlock_vault(&paths, &password).map_err(|e| e.to_string())?;
    localvault_vault::migrate_if_needed(&mut unlocked).map_err(|e| e.to_string())?;

    let resp = UnlockResponse {
        vault_id: unlocked.header.vault_id.to_string_repr(),
        workspace_count: unlocked.manifest.workspaces.len(),
        project_count: unlocked.manifest.projects.len(),
        environment_count: unlocked.manifest.environments.len(),
    };

    state.set_unlocked(unlocked).map_err(|e| e.to_string())?;
    Ok(resp)
}

#[tauri::command]
pub async fn unlock_with_recovery_cmd(
    recovery_key: String,
    state: State<'_, VaultState>,
    app_lock: State<'_, AppVaultLock>,
) -> Result<UnlockResponse, String> {
    let paths = VaultPaths::new(VaultPaths::default_vault_dir().map_err(|e| e.to_string())?);
    app_lock.ensure(&paths)?;
    let mut unlocked = unlock_with_recovery(&paths, &recovery_key).map_err(|e| e.to_string())?;
    localvault_vault::migrate_if_needed(&mut unlocked).map_err(|e| e.to_string())?;

    let resp = UnlockResponse {
        vault_id: unlocked.header.vault_id.to_string_repr(),
        workspace_count: unlocked.manifest.workspaces.len(),
        project_count: unlocked.manifest.projects.len(),
        environment_count: unlocked.manifest.environments.len(),
    };

    state.set_unlocked(unlocked).map_err(|e| e.to_string())?;
    Ok(resp)
}

#[tauri::command]
pub async fn lock_vault_cmd(state: State<'_, VaultState>) -> Result<(), String> {
    state.lock().map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewRecoveryKey {
    pub recovery_key: String,
}

/// Change the master password. Rotates the vault key, re-encrypts all data
/// and issues a new recovery key (the old one stops working).
#[tauri::command]
pub async fn change_master_password_cmd(
    current_password: String,
    new_password: String,
    state: State<'_, VaultState>,
) -> Result<NewRecoveryKey, String> {
    let current = zeroize::Zeroizing::new(current_password);
    let new = zeroize::Zeroizing::new(new_password);
    state
        .with_unlocked_mut(|vault| {
            let changed = localvault_vault::change_master_password(vault, &current, &new, None)?;
            super::biometric::refresh_biometric_key(
                &vault.paths,
                &vault.header.vault_id.to_string_repr(),
                &vault.vek,
            );
            Ok(NewRecoveryKey { recovery_key: changed.recovery_key })
        })
        .map_err(|e| e.to_string())
}

/// Issue a new recovery key; the previous one stops working.
#[tauri::command]
pub async fn regenerate_recovery_key_cmd(
    current_password: String,
    state: State<'_, VaultState>,
) -> Result<NewRecoveryKey, String> {
    let current = zeroize::Zeroizing::new(current_password);
    state
        .with_unlocked_mut(|vault| {
            let recovery_key = localvault_vault::regenerate_recovery_key(vault, &current, None)?;
            Ok(NewRecoveryKey { recovery_key })
        })
        .map_err(|e| e.to_string())
}
