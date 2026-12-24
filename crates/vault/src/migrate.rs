//! Vault schema versioning and migrations.
//!
//! `Manifest::version` is the vault's schema version. When a future release
//! changes what records contain (beyond adding optional fields, which named
//! encoding already handles), bump `SCHEMA_VERSION` and register a migration
//! from the previous version in `MIGRATIONS`.
//!
//! On open:
//! - a vault from a *newer* LocalVault is refused with an "update the app"
//!   error (so an old app can never damage it);
//! - an *older* vault is migrated: first a raw snapshot of the encrypted files
//!   is copied to `backups/pre-migration-v<from>-<timestamp>/`, then every
//!   step runs inside one crash-safe transaction together with the manifest's
//!   new version number.
//!
//! Migrations write to the vault, so callers must hold the vault lock.

use localvault_core::{LvError, LvResult};
use localvault_storage::{restrict_dir_permissions, Transaction, VaultPaths};
use std::fs;
use std::path::PathBuf;

use crate::manifest::Manifest;
use crate::state::UnlockedVault;

/// Schema version written by this build.
pub const SCHEMA_VERSION: u32 = 1;

/// What a migration step can touch: the decrypted vault (for its key and
/// paths), the manifest being upgraded, and the transaction to queue writes on.
pub struct MigrationCtx<'a> {
    pub vault: &'a UnlockedVault,
    pub manifest: &'a mut Manifest,
    pub tx: &'a mut Transaction,
}

/// Upgrades the schema from `from` to `from + 1`.
pub type Migration = fn(&mut MigrationCtx) -> LvResult<()>;

/// Registered migrations, keyed by the version they upgrade *from*.
/// Example for a future v2: `(1, migrate_v1_to_v2)`.
const MIGRATIONS: &[(u32, Migration)] = &[];

/// Refuse vaults written by a newer LocalVault. Cheap; safe without the lock.
pub fn check_schema_supported(manifest: &Manifest) -> LvResult<()> {
    if manifest.version > SCHEMA_VERSION {
        return Err(LvError::NewerVersion(format!("vault schema {}", manifest.version)));
    }
    Ok(())
}

/// Whether opening this vault requires a migration.
pub fn needs_migration(vault: &UnlockedVault) -> bool {
    vault.manifest.version < SCHEMA_VERSION
}

/// Migrate to `SCHEMA_VERSION` if needed. Returns the version migrated from.
/// The caller must hold the vault lock.
pub fn migrate_if_needed(vault: &mut UnlockedVault) -> LvResult<Option<u32>> {
    migrate_with(vault, SCHEMA_VERSION, MIGRATIONS)
}

fn migrate_with(
    vault: &mut UnlockedVault,
    target: u32,
    migrations: &[(u32, Migration)],
) -> LvResult<Option<u32>> {
    let from = vault.manifest.version;
    if from > target {
        return Err(LvError::NewerVersion(format!("vault schema {from}")));
    }
    if from == target {
        return Ok(None);
    }

    // Check the whole chain exists before touching anything.
    for v in from..target {
        if !migrations.iter().any(|(f, _)| *f == v) {
            return Err(LvError::InvalidFormat(format!(
                "No migration available from vault schema {v} to {}",
                v + 1
            )));
        }
    }

    snapshot(&vault.paths, from)?;

    let mut manifest = vault.manifest.clone();
    let mut tx = Transaction::new(&vault.paths);
    for v in from..target {
        let step = migrations.iter().find(|(f, _)| *f == v).map(|(_, m)| *m).unwrap();
        let mut ctx = MigrationCtx { vault, manifest: &mut manifest, tx: &mut tx };
        step(&mut ctx)?;
        manifest.version = v + 1;
    }
    tx.write(vault.paths.manifest_file(), manifest.encrypt(&vault.vek)?);
    tx.commit()?;

    vault.manifest = manifest;
    Ok(Some(from))
}

/// Copy the encrypted vault files aside before migrating. They stay
/// encrypted; restoring is copying them back into `vault/`.
fn snapshot(paths: &VaultPaths, from: u32) -> LvResult<PathBuf> {
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%SZ");
    let dest = paths.backups_dir().join(format!("pre-migration-v{from}-{stamp}"));
    let dest_records = dest.join("records");
    fs::create_dir_all(&dest_records).map_err(LvError::Io)?;
    restrict_dir_permissions(&dest)?;
    restrict_dir_permissions(&dest_records)?;

    fs::copy(paths.header_file(), dest.join("vault.header")).map_err(LvError::Io)?;
    fs::copy(paths.manifest_file(), dest.join("manifest.enc")).map_err(LvError::Io)?;
    if paths.records_dir().exists() {
        for entry in fs::read_dir(paths.records_dir()).map_err(LvError::Io)? {
            let p = entry.map_err(LvError::Io)?.path();
            if p.is_file() {
                if let Some(name) = p.file_name() {
                    fs::copy(&p, dest_records.join(name)).map_err(LvError::Io)?;
                }
            }
        }
    }
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::create::create_vault;
    use crate::unlock::unlock_vault;
    use localvault_crypto::KdfParams;
    use tempfile::tempdir;

    const PW: &str = "master-password-123";

    fn setup() -> (tempfile::TempDir, VaultPaths) {
        let dir = tempdir().unwrap();
        let paths = VaultPaths::new(dir.path().to_path_buf());
        create_vault(&paths, PW, Some(KdfParams::test_params())).unwrap();
        (dir, paths)
    }

    fn add_marker_workspace(ctx: &mut MigrationCtx) -> LvResult<()> {
        // A stand-in data change: record that the step ran.
        ctx.manifest.record_count += 100;
        Ok(())
    }

    #[test]
    fn current_vault_needs_nothing() {
        let (_d, paths) = setup();
        let mut vault = unlock_vault(&paths, PW).unwrap();
        assert!(!needs_migration(&vault));
        assert_eq!(migrate_if_needed(&mut vault).unwrap(), None);
        assert!(!paths.backups_dir().join("x").exists());
    }

    #[test]
    fn runs_chain_snapshots_and_persists_version() {
        let (_d, paths) = setup();
        let mut vault = unlock_vault(&paths, PW).unwrap();
        let before = vault.manifest.record_count;

        let steps: &[(u32, Migration)] = &[(1, add_marker_workspace), (2, add_marker_workspace)];
        assert_eq!(migrate_with(&mut vault, 3, steps).unwrap(), Some(1));
        assert_eq!(vault.manifest.version, 3);
        assert_eq!(vault.manifest.record_count, before + 200);

        // Persisted (read the manifest directly: this build only knows
        // schema 1, so a normal unlock would rightly refuse test-only v3).
        let on_disk = Manifest::decrypt(
            &fs::read(paths.manifest_file()).unwrap(),
            &vault.vek,
            &vault.header.vault_id,
        )
        .unwrap();
        assert_eq!(on_disk.version, 3);
        assert!(matches!(unlock_vault(&paths, PW), Err(LvError::NewerVersion(_))));

        // A snapshot of the pre-migration files exists.
        let snaps: Vec<_> = fs::read_dir(paths.backups_dir())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with("pre-migration-v1-"))
            .collect();
        assert_eq!(snaps.len(), 1);
        assert!(snaps[0].path().join("vault.header").exists());
        assert!(snaps[0].path().join("manifest.enc").exists());
    }

    #[test]
    fn missing_step_changes_nothing() {
        let (_d, paths) = setup();
        let mut vault = unlock_vault(&paths, PW).unwrap();
        let manifest_before = fs::read(paths.manifest_file()).unwrap();
        let steps: &[(u32, Migration)] = &[(1, add_marker_workspace)]; // no 2 -> 3
        assert!(migrate_with(&mut vault, 3, steps).is_err());
        assert_eq!(vault.manifest.version, 1);
        assert_eq!(fs::read(paths.manifest_file()).unwrap(), manifest_before);
    }

    #[test]
    fn failing_step_rolls_back() {
        fn boom(_: &mut MigrationCtx) -> LvResult<()> {
            Err(LvError::Validation("boom".into()))
        }
        let (_d, paths) = setup();
        let mut vault = unlock_vault(&paths, PW).unwrap();
        let manifest_before = fs::read(paths.manifest_file()).unwrap();
        assert!(migrate_with(&mut vault, 2, &[(1, boom)]).is_err());
        assert_eq!(vault.manifest.version, 1);
        assert_eq!(fs::read(paths.manifest_file()).unwrap(), manifest_before);
    }

    #[test]
    fn newer_vault_is_refused() {
        let (_d, paths) = setup();
        let mut vault = unlock_vault(&paths, PW).unwrap();
        vault.manifest.version = SCHEMA_VERSION + 1;
        assert!(matches!(check_schema_supported(&vault.manifest), Err(LvError::NewerVersion(_))));
        assert!(matches!(migrate_if_needed(&mut vault), Err(LvError::NewerVersion(_))));
    }
}
