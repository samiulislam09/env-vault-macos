import { invoke } from "@tauri-apps/api/core";
import type {
  BackupSummary,
  BiometricStatus,
  BackupVerification,
  ComparisonResult,
  EnvironmentRecord,
  ImportPreview,
  ProjectRecord,
  RevealedVariable,
  UnlockResponse,
  VariableSummary,
  VaultCreated,
  VaultStatusResponse,
  WorkspaceRecord,
} from "./types";

export const api = {
  // Vault commands
  getVaultStatus: () => invoke<VaultStatusResponse>("vault_status"),
  createVault: (password: string) =>
    invoke<VaultCreated>("create_vault_cmd", { password }),
  unlockVault: (password: string) =>
    invoke<UnlockResponse>("unlock_vault_cmd", { password }),
  unlockWithRecovery: (recoveryKey: string) =>
    invoke<UnlockResponse>("unlock_with_recovery_cmd", {
      recoveryKey,
    }),
  lockVault: () => invoke<void>("lock_vault_cmd"),

  changeMasterPassword: (currentPassword: string, newPassword: string) =>
    invoke<{ recoveryKey: string }>("change_master_password_cmd", { currentPassword, newPassword }),
  regenerateRecoveryKey: (currentPassword: string) =>
    invoke<{ recoveryKey: string }>("regenerate_recovery_key_cmd", { currentPassword }),

  // Touch ID (macOS)
  biometricStatus: () => invoke<BiometricStatus>("biometric_status_cmd"),
  enableBiometricUnlock: () => invoke<void>("enable_biometric_unlock_cmd"),
  disableBiometricUnlock: () => invoke<void>("disable_biometric_unlock_cmd"),
  unlockWithBiometric: () => invoke<void>("unlock_with_biometric_cmd"),

  // Workspace commands
  listWorkspaces: () => invoke<WorkspaceRecord[]>("list_workspaces_cmd"),
  createWorkspace: (name: string, description?: string) =>
    invoke<WorkspaceRecord>("create_workspace_cmd", { name, description }),

  // Project commands
  listProjects: (workspaceId?: string) =>
    invoke<ProjectRecord[]>("list_projects_cmd", { workspaceId }),
  createProject: (input: {
    workspaceId?: string;
    name: string;
    description?: string;
    icon?: string;
    rootDirectory?: string;
  }) => invoke<ProjectRecord>("create_project_cmd", { input }),
  deleteProject: (projectId: string) =>
    invoke<void>("delete_project_cmd", {
      projectId,
      project_id: projectId,
    }),

  // Environment commands
  listEnvironments: (projectId: string) =>
    invoke<EnvironmentRecord[]>("list_environments_cmd", {
      projectId,
      project_id: projectId,
    }),
  createEnvironment: (input: {
    projectId: string;
    name: string;
    color?: string;
    icon?: string;
    isDefault: boolean;
    isProduction: boolean;
    templateId?: string;
  }) => invoke<EnvironmentRecord>("create_environment_cmd", { input }),
  duplicateEnvironment: (sourceEnvId: string, name: string, isProduction: boolean) =>
    invoke<EnvironmentRecord>("duplicate_environment_cmd", {
      input: { sourceEnvId, name, isProduction },
    }),
  updateEnvironment: (input: {
    envId: string;
    name: string;
    isProduction: boolean;
  }) => invoke<EnvironmentRecord>("update_environment_cmd", { input }),
  deleteEnvironment: (envId: string) =>
    invoke<void>("delete_environment_cmd", {
      envId,
      env_id: envId,
    }),

  // Variable commands
  listVariables: (envId: string) =>
    invoke<VariableSummary[]>("list_variables_cmd", {
      envId,
      env_id: envId,
    }),
  revealVariableValue: (envId: string, varId: string) =>
    invoke<string>("reveal_variable_value_cmd", {
      envId,
      env_id: envId,
      varId,
      var_id: varId,
    }),
  /** Copy text via the OS clipboard (hidden from clipboard history, auto-cleared). */
  copyText: (text: string, clearAfterSecs?: number) =>
    invoke<void>("copy_text_cmd", { text, clearAfterSecs }),
  /** Copy one variable's value without sending it to the webview. */
  copyVariableValue: (envId: string, varId: string, clearAfterSecs?: number) =>
    invoke<void>("copy_variable_value_cmd", { envId, varId, clearAfterSecs }),
  /** Decrypts every value in one environment. Only for explicit export/copy actions. */
  revealEnvironmentValues: (envId: string) =>
    invoke<RevealedVariable[]>("reveal_environment_values_cmd", { envId }),
  createVariable: (input: {
    envId: string;
    key: string;
    value: string;
    varType: string;
    description?: string;
    tags: string[];
  }) => invoke<VariableSummary>("create_variable_cmd", { input }),
  updateVariable: (input: {
    envId: string;
    varId: string;
    key: string;
    value?: string;
    varType: string;
    description?: string;
    tags: string[];
  }) => invoke<void>("update_variable_cmd", { input }),
  deleteVariable: (envId: string, varId: string) =>
    invoke<void>("delete_variable_cmd", {
      envId,
      env_id: envId,
      varId,
      var_id: varId,
    }),
  compareEnvironments: (envAId: string, envBId: string) =>
    invoke<ComparisonResult>("compare_environments_cmd", {
      envAId,
      envBId,
    }),

  // Import / Export
  previewImport: (envId: string, fileContent: string, format: string) =>
    invoke<ImportPreview>("preview_import_cmd", {
      envId,
      fileContent,
      format,
    }),
  executeImport: (
    envId: string,
    fileContent: string,
    format: string,
    strategy: string
  ) =>
    invoke<number>("execute_import_cmd", {
      input: {
        envId,
        fileContent,
        format,
        strategy,
      },
    }),
  exportEnvironment: (
    envId: string,
    destPath: string,
    format: string,
    confirmed: boolean
  ) =>
    invoke<void>("export_environment_cmd", {
      envId,
      env_id: envId,
      destPath,
      dest_path: destPath,
      format,
      confirmed,
    }),
  getDownloadsDir: () => invoke<string>("get_downloads_dir_cmd"),
  pickExportPath: (defaultDir?: string, defaultFilename?: string) =>
    invoke<string | null>("pick_export_path_cmd", {
      defaultDir,
      default_dir: defaultDir,
      defaultFilename,
      default_filename: defaultFilename,
    }),
  pickBackupFile: () => invoke<string | null>("pick_backup_file_cmd"),
  writeExportedFile: (destPath: string, content: string) =>
    invoke<string>("write_exported_file_cmd", {
      destPath,
      dest_path: destPath,
      content,
    }),

  // Backups
  createBackup: (passphrase: string, destPath?: string) =>
    invoke<BackupSummary>("create_backup_cmd", { passphrase, destPath }),
  verifyBackup: (backupPath: string, passphrase: string) =>
    invoke<BackupVerification>("verify_backup_cmd", { backupPath, passphrase }),
  restoreBackup: (backupPath: string, passphrase: string) =>
    invoke<number>("restore_backup_cmd", { backupPath, passphrase }),
};
