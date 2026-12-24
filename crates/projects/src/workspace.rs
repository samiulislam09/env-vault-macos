use localvault_core::{
    now_timestamp, LvError, LvResult, ProjectId, RecordId, RecordType, WorkspaceId,
};
use localvault_crypto::{decrypt_blob, encrypt_blob};
use localvault_storage::{atomic_write, Transaction, VaultPaths};
use serde::{Deserialize, Serialize};
use std::fs;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceRecord {
    pub id: WorkspaceId,
    pub name: String,
    pub description: Option<String>,
    pub project_ids: Vec<ProjectId>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl WorkspaceRecord {
    pub fn new(id: WorkspaceId, name: String, description: Option<String>) -> Self {
        let now = now_timestamp();
        Self {
            id,
            name,
            description,
            project_ids: Vec::new(),
            created_at: now,
            updated_at: now,
        }
    }

    pub fn aad(record_id: &RecordId) -> Vec<u8> {
        let mut aad = Vec::with_capacity(18);
        aad.push(1); // format version
        aad.push(RecordType::Record.as_u8());
        aad.extend_from_slice(record_id.as_bytes());
        aad
    }

    /// Encrypt this record into the on-disk blob format.
    pub fn encrypt(&self, record_id: &RecordId, vek: &[u8; 32]) -> LvResult<Vec<u8>> {
        let plaintext = rmp_serde::to_vec_named(self)
            .map_err(|e| LvError::Serialization(format!("Workspace serialization failed: {e}")))?;

        let aad = Self::aad(record_id);
        let blob = encrypt_blob(vek, RecordType::Record, &plaintext, &aad)?;
        Ok(blob)
    }

    /// Write this record on its own (single-file atomic write).
    pub fn save(
        &self,
        record_id: &RecordId,
        vek: &[u8; 32],
        paths: &VaultPaths,
    ) -> LvResult<()> {
        atomic_write(&paths.record_file(record_id), &self.encrypt(record_id, vek)?)
    }

    /// Queue this record's write in a multi-file transaction.
    pub fn save_in(
        &self,
        tx: &mut Transaction,
        record_id: &RecordId,
        vek: &[u8; 32],
        paths: &VaultPaths,
    ) -> LvResult<()> {
        tx.write(paths.record_file(record_id), self.encrypt(record_id, vek)?);
        Ok(())
    }

    pub fn load(
        record_id: &RecordId,
        vek: &[u8; 32],
        paths: &VaultPaths,
    ) -> LvResult<Self> {
        let blob_bytes = fs::read(paths.record_file(record_id)).map_err(LvError::Io)?;
        let aad = Self::aad(record_id);
        let plaintext = decrypt_blob(vek, RecordType::Record, &blob_bytes, &aad)?;

        rmp_serde::from_slice(&plaintext)
            .map_err(|e| LvError::Deserialization(format!("Workspace deserialization failed: {e}")))
    }
}
