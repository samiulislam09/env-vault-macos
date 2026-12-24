pub mod create;
pub mod header;
pub mod manifest;
pub mod migrate;
pub mod state;
pub mod rekey;
pub mod unlock;

pub use create::{create_vault, VaultCreated};
pub use header::VaultHeader;
pub use manifest::{EnvironmentEntry, Manifest, ProjectEntry, WorkspaceEntry};
pub use state::{UnlockedVault, VaultState};
pub use migrate::{check_schema_supported, migrate_if_needed, needs_migration, SCHEMA_VERSION};
pub use rekey::{change_master_password, regenerate_recovery_key, verify_master_password, PasswordChanged};
pub use unlock::{unlock_vault, unlock_with_recovery, unlock_with_vek};
