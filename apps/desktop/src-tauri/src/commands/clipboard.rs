//! Clipboard writes for secrets.
//!
//! All copies go through Rust instead of `navigator.clipboard` so that:
//! - single-variable copies never pass the plaintext through the webview,
//! - copies are hidden from clipboard-history apps (macOS concealed type,
//!   Windows history/cloud exclusion),
//! - the clipboard is cleared automatically after a delay, but only if it
//!   still holds what LocalVault put there (we never wipe something the user
//!   copied afterwards).

use localvault_core::{EnvId, LvError, VarId};
use localvault_environments::EnvironmentRecord;
use localvault_vault::VaultState;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tauri::State;
use zeroize::Zeroizing;

/// Incremented on every copy; a pending clear only runs if no newer copy happened.
static COPY_GENERATION: AtomicU64 = AtomicU64::new(0);

/// Upper bound for the auto-clear delay (1 hour).
const MAX_CLEAR_SECS: u64 = 3600;

fn fingerprint(text: &str) -> u64 {
    // Equality check only; we keep a hash rather than the plaintext.
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

fn write_secret(text: &str) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| format!("Clipboard unavailable: {e}"))?;
    let set = cb.set();
    #[cfg(target_os = "macos")]
    let set = {
        use arboard::SetExtApple;
        set.exclude_from_history()
    };
    #[cfg(target_os = "windows")]
    let set = {
        use arboard::SetExtWindows;
        set.exclude_from_history().exclude_from_cloud()
    };
    set.text(text).map_err(|e| format!("Could not copy to clipboard: {e}"))
}

/// Copy `text`, then clear it after `clear_after_secs` (0 / None = never).
fn copy_and_schedule_clear(text: &str, clear_after_secs: Option<u64>) -> Result<(), String> {
    write_secret(text)?;
    let generation = COPY_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;

    let secs = clear_after_secs.unwrap_or(0).min(MAX_CLEAR_SECS);
    if secs == 0 {
        return Ok(());
    }

    let expected = fingerprint(text);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(secs));
        if COPY_GENERATION.load(Ordering::SeqCst) != generation {
            return; // a newer copy owns the clipboard (and its own timer)
        }
        if let Ok(mut cb) = arboard::Clipboard::new() {
            let still_ours = cb
                .get_text()
                .map(|current| fingerprint(&Zeroizing::new(current)) == expected)
                .unwrap_or(false);
            if still_ours {
                let _ = cb.clear();
            }
        }
    });
    Ok(())
}

/// Copy arbitrary text the frontend already holds (export bundles, quick-copy formats).
#[tauri::command]
pub async fn copy_text_cmd(text: String, clear_after_secs: Option<u64>) -> Result<(), String> {
    let text = Zeroizing::new(text);
    tokio::task::spawn_blocking(move || copy_and_schedule_clear(&text, clear_after_secs))
        .await
        .map_err(|e| e.to_string())?
}

/// Copy one variable's value straight from the vault; the plaintext never
/// reaches the webview.
#[tauri::command]
pub async fn copy_variable_value_cmd(
    env_id: String,
    var_id: String,
    clear_after_secs: Option<u64>,
    state: State<'_, VaultState>,
) -> Result<(), String> {
    let eid = EnvId::parse(&env_id).map_err(|e| e.to_string())?;
    let vid = VarId::parse(&var_id).map_err(|e| e.to_string())?;

    let value = state
        .with_unlocked(|vault| {
            let entry = vault
                .manifest
                .environments
                .iter()
                .find(|e| e.id == eid)
                .ok_or_else(|| LvError::EnvironmentNotFound(env_id.clone()))?;
            let env = EnvironmentRecord::load(&entry.record_id, &vault.vek, &vault.paths)?;
            env.variables
                .into_iter()
                .find(|v| v.id == vid)
                .map(|v| Zeroizing::new(v.value))
                .ok_or_else(|| LvError::VariableNotFound(var_id.clone()))
        })
        .map_err(|e| e.to_string())?;

    tokio::task::spawn_blocking(move || copy_and_schedule_clear(&value, clear_after_secs))
        .await
        .map_err(|e| e.to_string())?
}
