pub mod commands;

use commands::*;
use localvault_vault::VaultState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Must be registered first: a second launch exits immediately and
        // focuses this window instead, so only one process writes the vault.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .manage(VaultState::new())
        .manage(AppVaultLock::default())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            vault_status,
            create_vault_cmd,
            unlock_vault_cmd,
            unlock_with_recovery_cmd,
            lock_vault_cmd,
            change_master_password_cmd,
            regenerate_recovery_key_cmd,
            biometric_status_cmd,
            enable_biometric_unlock_cmd,
            disable_biometric_unlock_cmd,
            unlock_with_biometric_cmd,
            list_workspaces_cmd,
            create_workspace_cmd,
            list_projects_cmd,
            create_project_cmd,
            delete_project_cmd,
            list_environments_cmd,
            create_environment_cmd,
            update_environment_cmd,
            duplicate_environment_cmd,
            delete_environment_cmd,
            list_variables_cmd,
            reveal_variable_value_cmd,
            reveal_environment_values_cmd,
            copy_text_cmd,
            copy_variable_value_cmd,
            create_variable_cmd,
            update_variable_cmd,
            delete_variable_cmd,
            compare_environments_cmd,
            preview_import_cmd,
            execute_import_cmd,
            export_environment_cmd,
            get_downloads_dir_cmd,
            pick_export_path_cmd,
            pick_backup_file_cmd,
            write_exported_file_cmd,
            create_backup_cmd,
            verify_backup_cmd,
            restore_backup_cmd,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
