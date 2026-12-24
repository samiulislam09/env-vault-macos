use localvault_core::{
    now_timestamp, LvError, LvResult, RecordType,
};
use localvault_crypto::{
    decrypt_blob, derive_kek, encrypt_blob, generate_salt, KdfParams,
};
use localvault_storage::{atomic_write, recover_if_unlocked, Transaction, VaultPaths};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupFile {
    pub relative_path: String,
    pub content: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupArchive {
    pub version: u32,
    pub created_at: i64,
    pub files: Vec<BackupFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupSummary {
    pub file_path: PathBuf,
    pub file_size_bytes: u64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupVerification {
    pub is_valid: bool,
    pub file_count: usize,
    pub created_at: i64,
}

/// Create an authenticated encrypted backup archive of the entire vault.
pub fn create_encrypted_backup(
    paths: &VaultPaths,
    passphrase: &str,
    destination: Option<PathBuf>,
    kdf_params: Option<KdfParams>,
) -> LvResult<BackupSummary> {
    if !paths.vault_exists() {
        return Err(LvError::VaultNotFound);
    }

    let mut files = Vec::new();

    // 1. Read vault.header
    let header_bytes = fs::read(paths.header_file()).map_err(LvError::Io)?;
    files.push(BackupFile {
        relative_path: "vault.header".to_string(),
        content: header_bytes,
    });

    // 2. Read manifest.enc
    let manifest_bytes = fs::read(paths.manifest_file()).map_err(LvError::Io)?;
    files.push(BackupFile {
        relative_path: "manifest.enc".to_string(),
        content: manifest_bytes,
    });

    // 3. Read all records in records/
    if paths.records_dir().exists() {
        for entry in fs::read_dir(paths.records_dir()).map_err(LvError::Io)? {
            let entry = entry.map_err(LvError::Io)?;
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("enc") {
                let fname = path.file_name().unwrap().to_string_lossy().to_string();
                let content = fs::read(&path).map_err(LvError::Io)?;
                files.push(BackupFile {
                    relative_path: format!("records/{}", fname),
                    content,
                });
            }
        }
    }

    let archive = BackupArchive {
        version: 1,
        created_at: now_timestamp(),
        files,
    };

    let backup_path = destination.unwrap_or_else(|| {
        let timestamp_str = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
        paths.backups_dir().join(format!("{}.lvbackup", timestamp_str))
    });

    write_encrypted_archive(&archive, passphrase, &backup_path, kdf_params)?;
    let metadata = fs::metadata(&backup_path).map_err(LvError::Io)?;

    Ok(BackupSummary {
        file_path: backup_path,
        file_size_bytes: metadata.len(),
        created_at: archive.created_at,
    })
}

/// Serialize, encrypt and atomically write an archive to `backup_path`.
fn write_encrypted_archive(
    archive: &BackupArchive,
    passphrase: &str,
    backup_path: &Path,
    kdf_params: Option<KdfParams>,
) -> LvResult<()> {
    let archive_bytes = rmp_serde::to_vec_named(archive)
        .map_err(|e| LvError::Serialization(format!("Backup archive serialization failed: {e}")))?;

    // Derive backup key from passphrase + salt
    let salt = generate_salt();
    let params = kdf_params.unwrap_or_else(KdfParams::default_params);
    let backup_key = derive_kek(passphrase.as_bytes(), &salt, &params)?;

    // Encrypt archive as RecordType::Backup with salt prepended
    let aad = b"localvault:backup:v1";
    let encrypted_blob = encrypt_blob(&backup_key, RecordType::Backup, &archive_bytes, aad)?;

    // Pack salt + KDF params + encrypted blob
    let mut final_backup_data = Vec::with_capacity(32 + 12 + encrypted_blob.len());
    final_backup_data.extend_from_slice(&salt);
    final_backup_data.extend_from_slice(&params.m_cost.to_le_bytes());
    final_backup_data.extend_from_slice(&params.t_cost.to_le_bytes());
    final_backup_data.extend_from_slice(&params.p_cost.to_le_bytes());
    final_backup_data.extend_from_slice(&encrypted_blob);

    atomic_write(backup_path, &final_backup_data)
}

/// Verify an encrypted backup file with the provided passphrase.
pub fn verify_encrypted_backup(
    backup_path: &Path,
    passphrase: &str,
) -> LvResult<BackupVerification> {
    let archive = decrypt_backup_archive(backup_path, passphrase)?;

    Ok(BackupVerification {
        is_valid: true,
        file_count: archive.files.len(),
        created_at: archive.created_at,
    })
}

/// Restore a vault from an encrypted backup archive.
pub fn restore_encrypted_backup(
    backup_path: &Path,
    passphrase: &str,
    target_paths: &VaultPaths,
) -> LvResult<usize> {
    let archive = decrypt_backup_archive(backup_path, passphrase)?;

    target_paths.initialize_directories()?;
    recover_if_unlocked(target_paths)?;

    // Replace the vault exactly, as one crash-safe transaction: write every
    // file from the backup and delete records that aren't in it.
    let mut tx = Transaction::new(target_paths);
    let mut keep = std::collections::HashSet::new();
    let mut restored_count = 0;
    for file in archive.files {
        // Reject absolute paths and `..` components so a crafted archive
        // can never write outside the vault directory.
        let rel = Path::new(&file.relative_path);
        if rel.is_absolute()
            || rel
                .components()
                .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            return Err(LvError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("unsafe path in backup archive: {}", file.relative_path),
            )));
        }
        let dest = target_paths.vault_dir().join(rel);
        keep.insert(dest.clone());
        tx.write(dest, file.content);
        restored_count += 1;
    }
    if target_paths.records_dir().exists() {
        for entry in fs::read_dir(target_paths.records_dir()).map_err(LvError::Io)? {
            let path = entry.map_err(LvError::Io)?.path();
            if path.is_file() && !keep.contains(&path) {
                tx.delete(path);
            }
        }
    }
    tx.commit()?;

    Ok(restored_count)
}

fn decrypt_backup_archive(backup_path: &Path, passphrase: &str) -> LvResult<BackupArchive> {
    let data = fs::read(backup_path).map_err(LvError::Io)?;

    if data.len() < 32 + 12 + 38 {
        return Err(LvError::InvalidFormat("Backup file too small".to_string()));
    }

    let mut salt = [0u8; 32];
    salt.copy_from_slice(&data[0..32]);

    let m_cost = u32::from_le_bytes(data[32..36].try_into().unwrap());
    let t_cost = u32::from_le_bytes(data[36..40].try_into().unwrap());
    let p_cost = u32::from_le_bytes(data[40..44].try_into().unwrap());

    let params = KdfParams {
        m_cost,
        t_cost,
        p_cost,
    };

    let backup_key = derive_kek(passphrase.as_bytes(), &salt, &params)?;

    let aad = b"localvault:backup:v1";
    let blob_bytes = &data[44..];
    let decrypted_bytes = decrypt_blob(&backup_key, RecordType::Backup, blob_bytes, aad)
        .map_err(|_| LvError::AuthFailed)?;

    rmp_serde::from_slice(&decrypted_bytes)
        .map_err(|e| LvError::Deserialization(format!("Failed to parse backup archive: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use localvault_vault::create_vault;
    use tempfile::tempdir;

    #[test]
    fn test_backup_and_restore_roundtrip() {
        let src_dir = tempdir().unwrap();
        let src_paths = VaultPaths::new(src_dir.path().to_path_buf());
        create_vault(&src_paths, "vault-password-123", Some(KdfParams::test_params())).unwrap();

        let backup_dir = tempdir().unwrap();
        let backup_file = backup_dir.path().join("test.lvbackup");
        let passphrase = "backup-passphrase-xyz";

        // 1. Create backup
        let summary = create_encrypted_backup(
            &src_paths,
            passphrase,
            Some(backup_file.clone()),
            Some(KdfParams::test_params()),
        )
        .unwrap();
        assert!(summary.file_size_bytes > 0);

        // 2. Verify backup
        let verification = verify_encrypted_backup(&backup_file, passphrase).unwrap();
        assert!(verification.is_valid);
        assert!(verification.file_count >= 2); // header and manifest

        // 3. Restore to a new location
        let dest_dir = tempdir().unwrap();
        let dest_paths = VaultPaths::new(dest_dir.path().to_path_buf());
        let restored = restore_encrypted_backup(&backup_file, passphrase, &dest_paths).unwrap();
        assert!(restored >= 2);
        assert!(dest_paths.header_file().exists());
        assert!(dest_paths.manifest_file().exists());
    }

    #[test]
    fn test_restore_rejects_path_traversal() {
        let backup_dir = tempdir().unwrap();
        let backup_file = backup_dir.path().join("evil.lvbackup");
        let passphrase = "backup-passphrase-xyz";
        let archive = BackupArchive {
            version: 1,
            created_at: now_timestamp(),
            files: vec![BackupFile {
                relative_path: "../escaped.txt".to_string(),
                content: b"pwned".to_vec(),
            }],
        };
        write_encrypted_archive(&archive, passphrase, &backup_file, Some(KdfParams::test_params()))
            .unwrap();

        let dest_dir = tempdir().unwrap();
        let dest_paths = VaultPaths::new(dest_dir.path().join("root"));
        assert!(restore_encrypted_backup(&backup_file, passphrase, &dest_paths).is_err());
        assert!(!dest_dir.path().join("root").join("escaped.txt").exists());
    }

    #[test]
    fn test_restore_replaces_vault_exactly() {
        let src_dir = tempdir().unwrap();
        let src_paths = VaultPaths::new(src_dir.path().to_path_buf());
        create_vault(&src_paths, "vault-password-123", Some(KdfParams::test_params())).unwrap();
        let backup_dir = tempdir().unwrap();
        let backup_file = backup_dir.path().join("b.lvbackup");
        create_encrypted_backup(&src_paths, "pw-backup-1", Some(backup_file.clone()), Some(KdfParams::test_params())).unwrap();

        // Target is a *different* vault with a record the backup doesn't have.
        let dest_dir = tempdir().unwrap();
        let dest_paths = VaultPaths::new(dest_dir.path().to_path_buf());
        create_vault(&dest_paths, "other-password-456", Some(KdfParams::test_params())).unwrap();
        let stray = dest_paths.records_dir().join("00000000-0000-4000-8000-000000000000.enc");
        std::fs::write(&stray, b"old vault data").unwrap();

        restore_encrypted_backup(&backup_file, "pw-backup-1", &dest_paths).unwrap();

        assert!(!stray.exists(), "records not in the backup must be removed");
        assert_eq!(
            std::fs::read(dest_paths.header_file()).unwrap(),
            std::fs::read(src_paths.header_file()).unwrap()
        );
        assert_eq!(std::fs::read_dir(dest_paths.journal_dir()).unwrap().count(), 0);
    }
}
