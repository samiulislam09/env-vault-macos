use localvault_core::LvResult;
use localvault_storage::Transaction;
use localvault_vault::{Manifest, UnlockedVault};

/// Run a vault mutation that touches several files as one crash-safe unit.
///
/// `f` edits a *copy* of the manifest and queues record writes/deletes on the
/// transaction. The updated manifest is written last, everything is committed
/// together, and only then is the in-memory manifest replaced — so a failed
/// save never leaves the UI showing state that isn't on disk.
pub(crate) fn transact<R>(
    vault: &mut UnlockedVault,
    f: impl FnOnce(&UnlockedVault, &mut Manifest, &mut Transaction) -> LvResult<R>,
) -> LvResult<R> {
    let mut manifest = vault.manifest.clone();
    let mut tx = Transaction::new(&vault.paths);
    let out = f(vault, &mut manifest, &mut tx)?;
    tx.write(vault.paths.manifest_file(), manifest.encrypt(&vault.vek)?);
    tx.commit()?;
    vault.manifest = manifest;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::transact;
    use localvault_core::{EnvId, LvError, ProjectId, RecordId};
    use localvault_crypto::KdfParams;
    use localvault_environments::EnvironmentRecord;
    use localvault_storage::VaultPaths;
    use localvault_vault::{create_vault, unlock_vault, EnvironmentEntry};

    const PW: &str = "master-password-123";

    fn new_vault() -> (tempfile::TempDir, VaultPaths) {
        let dir = tempfile::tempdir().unwrap();
        let paths = VaultPaths::new(dir.path().to_path_buf());
        create_vault(&paths, PW, Some(KdfParams::test_params())).unwrap();
        (dir, paths)
    }

    #[test]
    fn committed_changes_are_on_disk_after_reopen() {
        let (_d, paths) = new_vault();
        let mut vault = unlock_vault(&paths, PW).unwrap();
        let (env_id, record_id, project_id) = (EnvId::new(), RecordId::new(), ProjectId::new());

        transact(&mut vault, |v, manifest, tx| {
            let env = EnvironmentRecord::new(env_id, project_id, "Production".into(), None, None, true, true);
            env.save_in(tx, &record_id, &v.vek, &v.paths)?;
            manifest.environments.push(EnvironmentEntry { id: env_id, project_id, record_id, version: 1 });
            Ok(())
        })
        .unwrap();
        assert_eq!(vault.manifest.environments.len(), 1);

        let reopened = unlock_vault(&paths, PW).unwrap();
        assert_eq!(reopened.manifest.environments.len(), 1);
        let env = EnvironmentRecord::load(&record_id, &reopened.vek, &paths).unwrap();
        assert_eq!(env.name, "Production");
    }

    #[test]
    fn failed_mutation_leaves_disk_and_memory_unchanged() {
        let (_d, paths) = new_vault();
        let mut vault = unlock_vault(&paths, PW).unwrap();
        let manifest_before = std::fs::read(paths.manifest_file()).unwrap();
        let record_id = RecordId::new();

        let result: Result<(), LvError> = transact(&mut vault, |v, manifest, tx| {
            let env = EnvironmentRecord::new(EnvId::new(), ProjectId::new(), "X".into(), None, None, false, false);
            env.save_in(tx, &record_id, &v.vek, &v.paths)?;
            manifest.environments.push(EnvironmentEntry {
                id: EnvId::new(), project_id: ProjectId::new(), record_id, version: 1,
            });
            Err(LvError::Validation("simulated failure".into()))
        });

        assert!(result.is_err());
        assert!(vault.manifest.environments.is_empty(), "memory must not change");
        assert_eq!(std::fs::read(paths.manifest_file()).unwrap(), manifest_before);
        assert!(!paths.record_file(&record_id).exists(), "no record written");
    }
}
