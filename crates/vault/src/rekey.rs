//! Changing the master password and regenerating the recovery key.
//!
//! Both operations require the *current* master password, even though the
//! vault is already unlocked, so someone at an unattended unlocked machine
//! can't lock the owner out.
//!
//! `change_master_password` also **rotates the vault encryption key (VEK)**
//! and re-encrypts the manifest and every record in one crash-safe
//! transaction. Merely re-wrapping the old VEK would leave anyone who had the
//! old password and an old copy of the vault able to derive the key and read
//! future data. A fresh recovery key is issued at the same time, because the
//! old one wraps the old VEK.

use localvault_core::{LvError, LvResult, RecordId, RecordType, MIN_PASSWORD_LENGTH};
use localvault_crypto::{
    decrypt_blob, derive_kek, encrypt_blob, generate_salt,
    keys::{create_verify_blob, generate_vek, verify_password, wrap_key},
    recovery::{decode_recovery_key, generate_recovery_key},
    KdfParams,
};
use localvault_storage::Transaction;
use std::collections::HashSet;
use std::fs;
use zeroize::Zeroizing;

use crate::header::VaultHeader;
use crate::state::UnlockedVault;

/// Result of a successful password change.
pub struct PasswordChanged {
    /// The new recovery key; show it to the user once.
    pub recovery_key: String,
}

/// Same AAD layout every record type uses: [format=1][type][record id].
fn record_aad(record_id: &RecordId) -> Vec<u8> {
    let mut aad = Vec::with_capacity(18);
    aad.push(1);
    aad.push(RecordType::Record.as_u8());
    aad.extend_from_slice(record_id.as_bytes());
    aad
}

/// Check `password` against the header without touching the vault.
pub fn verify_master_password(header: &VaultHeader, password: &str) -> LvResult<()> {
    let kek = derive_kek(password.as_bytes(), &header.salt, &header.kdf_params())?;
    let verify_aad = format!("vault:verify:{}", header.vault_id.to_string_repr());
    if verify_password(
        &kek,
        &header.password_verify_nonce,
        &header.password_verify_blob,
        verify_aad.as_bytes(),
    ) {
        Ok(())
    } else {
        Err(LvError::AuthFailed)
    }
}

fn validate_new_password(current: &str, new: &str) -> LvResult<()> {
    if new.chars().count() < MIN_PASSWORD_LENGTH {
        return Err(LvError::PasswordTooShort { min: MIN_PASSWORD_LENGTH });
    }
    if new == current {
        return Err(LvError::Validation(
            "The new password must be different from the current one".into(),
        ));
    }
    Ok(())
}

/// Wrap `vek` under `password` into `header` (new salt, given KDF params).
fn set_password_wrap(
    header: &mut VaultHeader,
    vek: &[u8; 32],
    password: &str,
    params: &KdfParams,
) -> LvResult<()> {
    let id = header.vault_id.to_string_repr();
    let salt = generate_salt();
    let kek = derive_kek(password.as_bytes(), &salt, params)?;
    let (wrap_nonce, wrapped) = wrap_key(vek, &kek, format!("vault:key-wrap:{id}").as_bytes())?;
    let (verify_nonce, verify_blob) = create_verify_blob(&kek, format!("vault:verify:{id}").as_bytes())?;

    header.salt = salt;
    header.kdf_m_cost = params.m_cost;
    header.kdf_t_cost = params.t_cost;
    header.kdf_p_cost = params.p_cost;
    header.wrapped_vek_nonce = wrap_nonce;
    header.wrapped_vek = wrapped;
    header.password_verify_nonce = verify_nonce;
    header.password_verify_blob = verify_blob;
    Ok(())
}

/// Wrap `vek` under a brand-new recovery key; returns that key.
fn set_recovery_wrap(header: &mut VaultHeader, vek: &[u8; 32], params: &KdfParams) -> LvResult<String> {
    let recovery_key = generate_recovery_key();
    let recovery_bytes = Zeroizing::new(
        decode_recovery_key(&recovery_key)
            .ok_or_else(|| LvError::KeyDerivationFailed("Failed to encode recovery key".into()))?,
    );
    let salt = generate_salt();
    let kek = derive_kek(&recovery_bytes, &salt, params)?;
    let aad = format!("vault:recovery-wrap:{}", header.vault_id.to_string_repr());
    let (nonce, wrapped) = wrap_key(vek, &kek, aad.as_bytes())?;

    header.recovery_salt = salt;
    header.recovery_m_cost = params.m_cost;
    header.recovery_t_cost = params.t_cost;
    header.recovery_p_cost = params.p_cost;
    header.recovery_wrapped_vek_nonce = nonce;
    header.recovery_wrapped_vek = wrapped;
    Ok(recovery_key)
}

/// Change the master password, rotate the vault key and re-encrypt
/// everything. On success `vault` is updated in place (new key and header)
/// and the new recovery key is returned.
///
/// `kdf_params`: `None` uses current recommended parameters, which also
/// upgrades vaults created with weaker settings.
pub fn change_master_password(
    vault: &mut UnlockedVault,
    current_password: &str,
    new_password: &str,
    kdf_params: Option<KdfParams>,
) -> LvResult<PasswordChanged> {
    verify_master_password(&vault.header, current_password)?;
    validate_new_password(current_password, new_password)?;
    let params = kdf_params.unwrap_or_else(KdfParams::default_params);
    let paths = vault.paths.clone();

    let new_vek = generate_vek();
    let mut header = vault.header.clone();
    set_password_wrap(&mut header, &new_vek, new_password, &params)?;
    let recovery_key = set_recovery_wrap(&mut header, &new_vek, &params)?;

    let mut tx = Transaction::new(&paths);
    tx.write(paths.header_file(), header.to_bytes()?);
    tx.write(paths.manifest_file(), vault.manifest.encrypt(&new_vek)?);

    // Re-encrypt every record the manifest references.
    let referenced: Vec<RecordId> = vault
        .manifest
        .workspaces
        .iter()
        .map(|w| w.record_id)
        .chain(vault.manifest.projects.iter().map(|p| p.record_id))
        .chain(vault.manifest.environments.iter().map(|e| e.record_id))
        .collect();
    let mut keep = HashSet::new();
    for record_id in referenced {
        let path = paths.record_file(&record_id);
        let blob = match fs::read(&path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(LvError::Io(e)),
        };
        let aad = record_aad(&record_id);
        let plaintext = decrypt_blob(&vault.vek, RecordType::Record, &blob, &aad)?;
        tx.write(path.clone(), encrypt_blob(&new_vek, RecordType::Record, &plaintext, &aad)?);
        keep.insert(path);
    }
    // Anything else in records/ is unreadable leftovers under the old key.
    if paths.records_dir().exists() {
        for entry in fs::read_dir(paths.records_dir()).map_err(LvError::Io)? {
            let path = entry.map_err(LvError::Io)?.path();
            if path.is_file() && !keep.contains(&path) {
                tx.delete(path);
            }
        }
    }
    tx.commit()?;

    vault.vek = new_vek;
    vault.header = header;
    Ok(PasswordChanged { recovery_key })
}

/// Issue a new recovery key (the old one stops working). The vault key and
/// master password are unchanged. Returns the new key; show it once.
pub fn regenerate_recovery_key(
    vault: &mut UnlockedVault,
    current_password: &str,
    kdf_params: Option<KdfParams>,
) -> LvResult<String> {
    verify_master_password(&vault.header, current_password)?;
    let params = kdf_params.unwrap_or_else(|| vault.header.recovery_kdf_params());

    let mut header = vault.header.clone();
    let recovery_key = set_recovery_wrap(&mut header, &vault.vek, &params)?;

    let mut tx = Transaction::new(&vault.paths);
    tx.write(vault.paths.header_file(), header.to_bytes()?);
    tx.commit()?;

    vault.header = header;
    Ok(recovery_key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::create::create_vault;
    use crate::unlock::{unlock_vault, unlock_with_recovery};
    use localvault_storage::VaultPaths;
    use tempfile::tempdir;

    const OLD: &str = "old-password-123";
    const NEW: &str = "new-password-456";

    fn setup() -> (tempfile::TempDir, VaultPaths, String) {
        let dir = tempdir().unwrap();
        let paths = VaultPaths::new(dir.path().to_path_buf());
        let created = create_vault(&paths, OLD, Some(KdfParams::test_params())).unwrap();
        (dir, paths, created.recovery_key)
    }

    /// Write a raw record and reference it from the manifest.
    fn add_record(vault: &mut UnlockedVault, payload: &[u8]) -> RecordId {
        let record_id = RecordId::new();
        let blob = encrypt_blob(&vault.vek, RecordType::Record, payload, &record_aad(&record_id)).unwrap();
        fs::write(vault.paths.record_file(&record_id), blob).unwrap();
        vault.manifest.environments.push(crate::manifest::EnvironmentEntry {
            id: localvault_core::EnvId::new(),
            project_id: localvault_core::ProjectId::new(),
            record_id,
            version: 1,
        });
        fs::write(vault.paths.manifest_file(), vault.manifest.encrypt(&vault.vek).unwrap()).unwrap();
        record_id
    }

    #[test]
    fn change_password_rotates_key_and_keeps_data() {
        let (_d, paths, old_recovery) = setup();
        let mut vault = unlock_vault(&paths, OLD).unwrap();
        let rid = add_record(&mut vault, b"secret payload");
        let old_vek = *vault.vek;

        let changed =
            change_master_password(&mut vault, OLD, NEW, Some(KdfParams::test_params())).unwrap();
        assert_ne!(*vault.vek, old_vek, "vault key must rotate");

        // Old credentials no longer work; new ones do.
        assert!(matches!(unlock_vault(&paths, OLD), Err(LvError::AuthFailed)));
        assert!(unlock_with_recovery(&paths, &old_recovery).is_err());
        let reopened = unlock_vault(&paths, NEW).unwrap();
        assert!(unlock_with_recovery(&paths, &changed.recovery_key).is_ok());

        // Data survives, re-encrypted under the new key.
        let blob = fs::read(paths.record_file(&rid)).unwrap();
        let plain = decrypt_blob(&reopened.vek, RecordType::Record, &blob, &record_aad(&rid)).unwrap();
        assert_eq!(&plain[..], b"secret payload");
        assert!(decrypt_blob(&old_vek, RecordType::Record, &blob, &record_aad(&rid)).is_err());
    }

    #[test]
    fn change_password_requires_correct_current_password() {
        let (_d, paths, _) = setup();
        let mut vault = unlock_vault(&paths, OLD).unwrap();
        let header_before = fs::read(paths.header_file()).unwrap();
        let r = change_master_password(&mut vault, "wrong-password", NEW, Some(KdfParams::test_params()));
        assert!(matches!(r, Err(LvError::AuthFailed)));
        assert_eq!(fs::read(paths.header_file()).unwrap(), header_before);
    }

    #[test]
    fn change_password_validates_new_password() {
        let (_d, paths, _) = setup();
        let mut vault = unlock_vault(&paths, OLD).unwrap();
        assert!(matches!(
            change_master_password(&mut vault, OLD, "short", None),
            Err(LvError::PasswordTooShort { .. })
        ));
        assert!(matches!(
            change_master_password(&mut vault, OLD, OLD, None),
            Err(LvError::Validation(_))
        ));
    }

    #[test]
    fn regenerate_recovery_key_invalidates_old_key_only() {
        let (_d, paths, old_recovery) = setup();
        let mut vault = unlock_vault(&paths, OLD).unwrap();
        let new_key =
            regenerate_recovery_key(&mut vault, OLD, Some(KdfParams::test_params())).unwrap();

        assert!(unlock_with_recovery(&paths, &old_recovery).is_err());
        assert!(unlock_with_recovery(&paths, &new_key).is_ok());
        assert!(unlock_vault(&paths, OLD).is_ok(), "password unchanged");
        assert!(regenerate_recovery_key(&mut vault, "wrong-password", None).is_err());
    }
}
