//! Touch ID unlock (macOS).
//!
//! Security model (opt-in convenience feature):
//! - Enabling stores the vault encryption key (VEK) as a generic password in
//!   the user's *login* keychain (encrypted with their macOS login password;
//!   other apps trigger a macOS access prompt).
//! - Unlocking first requires a successful Touch ID check via
//!   LocalAuthentication, and only then reads the key from the keychain.
//! - Touch ID is enforced by LocalVault, not by the keychain item itself:
//!   biometry-bound keychain items require a Developer-ID–signed app with a
//!   keychain entitlement. Once the app is signed, this can be upgraded to a
//!   `kSecAccessControlBiometryCurrentSet` item without changing the UI.
//! - A small marker file in the vault's config dir records that it's enabled
//!   (no secrets in it). Restoring/replacing the vault resets the feature.

use localvault_storage::{atomic_write, VaultPaths};
use localvault_vault::{VaultHeader, VaultState};
use serde::{Deserialize, Serialize};
use std::fs;
use tauri::State;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BiometricStatus {
    /// Touch ID hardware present and enrolled.
    pub available: bool,
    /// Touch ID unlock is turned on for this vault.
    pub enabled: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct BiometricMarker {
    vault_id: String,
}

fn vault_paths() -> Result<VaultPaths, String> {
    Ok(VaultPaths::new(
        VaultPaths::default_vault_dir().map_err(|e| e.to_string())?,
    ))
}

fn marker_path(paths: &VaultPaths) -> std::path::PathBuf {
    paths.config_dir().join("biometric-unlock.json")
}

/// Vault ID from the (plaintext) header, without unlocking.
fn current_vault_id(paths: &VaultPaths) -> Result<String, String> {
    let bytes = fs::read(paths.header_file()).map_err(|e| e.to_string())?;
    let header = VaultHeader::from_bytes(&bytes).map_err(|e| e.to_string())?;
    Ok(header.vault_id.to_string_repr())
}

fn marker_matches(paths: &VaultPaths) -> bool {
    let Ok(vault_id) = current_vault_id(paths) else { return false };
    fs::read(marker_path(paths))
        .ok()
        .and_then(|b| serde_json::from_slice::<BiometricMarker>(&b).ok())
        .is_some_and(|m| m.vault_id == vault_id)
}

/// Remove the stored key and marker. Safe to call when nothing is stored.
pub(crate) fn reset_biometric(paths: &VaultPaths) {
    if let Ok(b) = fs::read(marker_path(paths)) {
        if let Ok(m) = serde_json::from_slice::<BiometricMarker>(&b) {
            platform::delete_key(&m.vault_id);
        }
    }
    if let Ok(id) = current_vault_id(paths) {
        platform::delete_key(&id);
    }
    let _ = fs::remove_file(marker_path(paths));
}

/// After the vault key rotates, keep an enabled Touch ID unlock working by
/// replacing the stored key (no prompt: the user just proved the password).
pub(crate) fn refresh_biometric_key(paths: &VaultPaths, vault_id: &str, vek: &[u8; 32]) {
    if marker_matches(paths) && platform::store_key(vault_id, vek).is_err() {
        reset_biometric(paths);
    }
}

#[tauri::command]
pub async fn biometric_status_cmd() -> Result<BiometricStatus, String> {
    let paths = vault_paths()?;
    let available = tokio::task::spawn_blocking(platform::available)
        .await
        .map_err(|e| e.to_string())?;
    Ok(BiometricStatus { available, enabled: available && marker_matches(&paths) })
}

#[tauri::command]
pub async fn enable_biometric_unlock_cmd(state: State<'_, VaultState>) -> Result<(), String> {
    let (vault_id, vek, paths) = state
        .with_unlocked(|v| {
            Ok((v.header.vault_id.to_string_repr(), zeroize::Zeroizing::new(*v.vek), v.paths.clone()))
        })
        .map_err(|e| e.to_string())?;

    tokio::task::spawn_blocking(move || -> Result<(), String> {
        platform::authenticate("turn on Touch ID unlock for LocalVault")?;
        platform::store_key(&vault_id, &vek)?;
        let marker = serde_json::to_vec(&BiometricMarker { vault_id }).map_err(|e| e.to_string())?;
        atomic_write(&marker_path(&paths), &marker).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn disable_biometric_unlock_cmd() -> Result<(), String> {
    let paths = vault_paths()?;
    tokio::task::spawn_blocking(move || reset_biometric(&paths))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn unlock_with_biometric_cmd(
    state: State<'_, VaultState>,
    app_lock: State<'_, super::app_lock::AppVaultLock>,
) -> Result<(), String> {
    let paths = vault_paths()?;
    app_lock.ensure(&paths)?;
    if !marker_matches(&paths) {
        return Err("Touch ID unlock is not turned on for this vault.".into());
    }
    let vault_id = current_vault_id(&paths)?;

    let unlocked = tokio::task::spawn_blocking(move || -> Result<_, String> {
        platform::authenticate("unlock LocalVault")?;
        let vek = platform::load_key(&vault_id)?;
        let unlocked = localvault_vault::unlock_with_vek(&paths, vek).map_err(|e| {
            if matches!(e, localvault_core::LvError::NewerVersion(_)) {
                return e.to_string();
            }
            // Stored key no longer matches (vault restored or replaced).
            reset_biometric(&paths);
            "The vault changed since Touch ID was set up, so Touch ID unlock was turned off. \
             Unlock with your master password and turn it on again in Settings."
                .to_string()
        })?;
        let mut unlocked = unlocked;
        localvault_vault::migrate_if_needed(&mut unlocked).map_err(|e| e.to_string())?;
        Ok(unlocked)
    })
    .await
    .map_err(|e| e.to_string())??;

    state.set_unlocked(unlocked).map_err(|e| e.to_string())
}

#[cfg(target_os = "macos")]
mod platform {
    use block2::RcBlock;
    use objc2::runtime::Bool;
    use objc2_foundation::{NSError, NSString};
    use objc2_local_authentication::{LAContext, LAPolicy};
    use std::sync::{mpsc, Mutex};
    use zeroize::Zeroizing;

    const SERVICE: &str = "io.localvault.desktop.touchid";
    /// LAErrorUserCancel / LAErrorUserFallback / LAErrorSystemCancel / LAErrorAppCancel
    const CANCEL_CODES: [isize; 4] = [-2, -3, -4, -9];

    pub fn available() -> bool {
        unsafe {
            LAContext::new()
                .canEvaluatePolicy_error(LAPolicy::DeviceOwnerAuthenticationWithBiometrics)
                .is_ok()
        }
    }

    /// Show the system Touch ID sheet and block until the user responds.
    /// `reason` completes the sentence "LocalVault is trying to …".
    pub fn authenticate(reason: &str) -> Result<(), String> {
        let (tx, rx) = mpsc::channel::<Result<(), String>>();
        let tx = Mutex::new(Some(tx));
        let reply = RcBlock::new(move |ok: Bool, err: *mut NSError| {
            let result = if ok.as_bool() {
                Ok(())
            } else if err.is_null() {
                Err("Touch ID failed.".to_string())
            } else {
                let err = unsafe { &*err };
                if CANCEL_CODES.contains(&err.code()) {
                    Err("Touch ID was cancelled.".to_string())
                } else {
                    Err(format!("Touch ID failed: {}", err.localizedDescription()))
                }
            };
            if let Some(tx) = tx.lock().ok().and_then(|mut t| t.take()) {
                let _ = tx.send(result);
            }
        });

        let ctx = unsafe { LAContext::new() };
        unsafe {
            ctx.setLocalizedFallbackTitle(Some(&NSString::from_str("Use Master Password")));
            ctx.evaluatePolicy_localizedReason_reply(
                LAPolicy::DeviceOwnerAuthenticationWithBiometrics,
                &NSString::from_str(reason),
                &reply,
            );
        }
        rx.recv().map_err(|_| "Touch ID did not respond.".to_string())?
    }

    pub fn store_key(vault_id: &str, vek: &[u8; 32]) -> Result<(), String> {
        let _ = security_framework::passwords::delete_generic_password(SERVICE, vault_id);
        security_framework::passwords::set_generic_password(SERVICE, vault_id, vek)
            .map_err(|e| format!("Could not save to the macOS Keychain: {e}"))
    }

    pub fn load_key(vault_id: &str) -> Result<Zeroizing<[u8; 32]>, String> {
        let bytes = Zeroizing::new(
            security_framework::passwords::get_generic_password(SERVICE, vault_id)
                .map_err(|e| format!("Could not read the key from the macOS Keychain: {e}"))?,
        );
        let arr: [u8; 32] = bytes
            .as_slice()
            .try_into()
            .map_err(|_| "Stored Touch ID key is corrupted.".to_string())?;
        Ok(Zeroizing::new(arr))
    }

    pub fn delete_key(vault_id: &str) {
        let _ = security_framework::passwords::delete_generic_password(SERVICE, vault_id);
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    use zeroize::Zeroizing;

    const UNSUPPORTED: &str = "Touch ID unlock is only available on macOS.";

    pub fn available() -> bool {
        false
    }
    pub fn authenticate(_reason: &str) -> Result<(), String> {
        Err(UNSUPPORTED.into())
    }
    pub fn store_key(_vault_id: &str, _vek: &[u8; 32]) -> Result<(), String> {
        Err(UNSUPPORTED.into())
    }
    pub fn load_key(_vault_id: &str) -> Result<Zeroizing<[u8; 32]>, String> {
        Err(UNSUPPORTED.into())
    }
    pub fn delete_key(_vault_id: &str) {}
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    /// Calls into LocalAuthentication without prompting; proves the FFI binding links and runs.
    #[test]
    fn availability_check_runs() {
        let available = super::platform::available();
        println!("Touch ID available on this machine: {available}");
    }
}
