use localvault_core::{
    EnvId, ExportFormat, ImportFormat, ImportStrategy, LvError, VarType,
};
use localvault_environments::EnvironmentRecord;
use localvault_io::{
    format_dotenv, format_json_vars, generate_import_preview, parse_dotenv, parse_json_vars,
    ImportPreview,
};
use localvault_variables::Variable;
use localvault_vault::VaultState;
use serde::Deserialize;
use std::fs;
use tauri::State;

#[tauri::command]
pub async fn preview_import_cmd(
    env_id: String,
    file_content: String,
    format: ImportFormat,
    state: State<'_, VaultState>,
) -> Result<ImportPreview, String> {
    let eid = EnvId::parse(&env_id).map_err(|e| e.to_string())?;

    let keys = match format {
        ImportFormat::DotEnv => {
            let entries = parse_dotenv(&file_content).map_err(|e| e.to_string())?;
            entries.into_iter().map(|e| e.key).collect::<Vec<_>>()
        }
        ImportFormat::Json => {
            let entries = parse_json_vars(&file_content).map_err(|e| e.to_string())?;
            entries.into_iter().map(|(k, _)| k).collect::<Vec<_>>()
        }
    };

    state.with_unlocked(|vault| {
        let entry = vault
            .manifest
            .environments
            .iter()
            .find(|e| e.id == eid)
            .ok_or_else(|| LvError::EnvironmentNotFound(env_id.clone()))?;

        let env = EnvironmentRecord::load(&entry.record_id, &vault.vek, &vault.paths)?;
        let preview = generate_import_preview(&keys, &env.variables)?;
        Ok(preview)
    }).map_err(|e| e.to_string())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecuteImportInput {
    #[serde(alias = "env_id")]
    pub env_id: String,
    #[serde(alias = "file_content")]
    pub file_content: String,
    pub format: ImportFormat,
    pub strategy: ImportStrategy,
}

#[tauri::command]
pub async fn execute_import_cmd(
    input: ExecuteImportInput,
    state: State<'_, VaultState>,
) -> Result<usize, String> {
    let eid = EnvId::parse(&input.env_id).map_err(|e| e.to_string())?;

    let parsed_pairs: Vec<(String, String)> = match input.format {
        ImportFormat::DotEnv => {
            let entries = parse_dotenv(&input.file_content).map_err(|e| e.to_string())?;
            entries.into_iter().map(|e| (e.key, e.value)).collect()
        }
        ImportFormat::Json => {
            parse_json_vars(&input.file_content).map_err(|e| e.to_string())?
        }
    };

    state.with_unlocked(|vault| {
        let entry = vault
            .manifest
            .environments
            .iter()
            .find(|e| e.id == eid)
            .ok_or_else(|| LvError::EnvironmentNotFound(input.env_id.clone()))?;

        let mut env = EnvironmentRecord::load(&entry.record_id, &vault.vek, &vault.paths)?;
        let mut imported_count = 0;

        for (k, v) in parsed_pairs {
            if let Some(existing_idx) = env.variables.iter().position(|ev| ev.key == k) {
                match input.strategy {
                    ImportStrategy::Overwrite => {
                        env.variables[existing_idx].value = v;
                        env.variables[existing_idx].updated_at = localvault_core::now_timestamp();
                        imported_count += 1;
                    }
                    ImportStrategy::Skip => {}
                    ImportStrategy::Error => {
                        return Err(LvError::DuplicateKey(k));
                    }
                }
            } else {
                env.variables.push(Variable::new(
                    k,
                    v,
                    VarType::Secret,
                    None,
                    vec!["imported".to_string()],
                ));
                imported_count += 1;
            }
        }

        env.save(&entry.record_id, &vault.vek, &vault.paths)?;
        Ok(imported_count)
    }).map_err(|e| e.to_string())
}

/// The current user's home directory (`HOME` on Unix, `USERPROFILE` on Windows).
pub(crate) fn home_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|h| !h.is_empty())
        .map(std::path::PathBuf::from)
}

fn downloads_dir() -> Option<std::path::PathBuf> {
    home_dir().map(|h| h.join("Downloads")).filter(|d| d.exists())
}

pub(crate) fn resolve_filesystem_path(raw: &str) -> std::path::PathBuf {
    if raw == "~" {
        if let Some(home) = home_dir() {
            return home;
        }
    } else if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        if let Some(home) = home_dir() {
            return home.join(rest);
        }
    }
    std::path::PathBuf::from(raw)
}

#[tauri::command]
pub async fn get_downloads_dir_cmd() -> Result<String, String> {
    if let Some(downloads) = downloads_dir() {
        return Ok(downloads.to_string_lossy().to_string());
    }
    Ok(std::env::current_dir().unwrap_or_default().to_string_lossy().to_string())
}

#[tauri::command]
pub async fn pick_export_path_cmd(
    default_dir: Option<String>,
    default_filename: Option<String>,
) -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(move || {
        let mut dialog = rfd::FileDialog::new();

        let initial_dir = match default_dir {
            Some(d) if !d.is_empty() => Some(resolve_filesystem_path(&d)),
            _ => downloads_dir(),
        };

        if let Some(ref dir) = initial_dir {
            if dir.exists() {
                dialog = dialog.set_directory(dir);
            }
        }

        if let Some(ref name) = default_filename {
            dialog = dialog.set_file_name(name);
        }

        let path = dialog.save_file();
        Ok(path.map(|p| p.to_string_lossy().to_string()))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn pick_backup_file_cmd() -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(move || {
        let mut dialog = rfd::FileDialog::new().add_filter("LocalVault backup", &["lvbackup"]);
        if let Some(dir) = downloads_dir() {
            dialog = dialog.set_directory(dir);
        }
        Ok(dialog.pick_file().map(|p| p.to_string_lossy().to_string()))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Write a plaintext export file, readable only by the current user on Unix.
fn write_plaintext_export(path: &std::path::Path, content: &[u8]) -> Result<(), String> {
    use std::io::Write;

    let describe = |e: std::io::Error| -> String {
        let hint = match e.kind() {
            std::io::ErrorKind::PermissionDenied => {
                if cfg!(target_os = "macos") {
                    " macOS blocked access to this folder. Allow LocalVault under System Settings → Privacy & Security → Files and Folders, or pick another folder."
                } else {
                    " You don't have permission to write there. Pick another folder."
                }
            }
            std::io::ErrorKind::NotFound => " The folder doesn't exist.",
            _ => "",
        };
        format!("Could not write {}: {e}.{hint}", path.display())
    };

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(describe)?;
        }
    }

    let mut opts = fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path).map_err(describe)?;
    #[cfg(unix)]
    {
        // `mode` only applies to newly created files; tighten existing ones too.
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o600)).map_err(describe)?;
    }
    file.write_all(content).map_err(describe)?;
    file.sync_all().map_err(describe)?;
    Ok(())
}

/// Returns the absolute path that was written.
#[tauri::command]
pub async fn write_exported_file_cmd(
    dest_path: String,
    content: String,
) -> Result<String, String> {
    let resolved = resolve_filesystem_path(&dest_path);
    tokio::task::spawn_blocking(move || {
        write_plaintext_export(&resolved, content.as_bytes())?;
        Ok(resolved.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn export_environment_cmd(
    env_id: String,
    dest_path: String,
    format: ExportFormat,
    confirmed: bool,
    state: State<'_, VaultState>,
) -> Result<(), String> {
    if !confirmed {
        return Err(LvError::ExportNotConfirmed.to_string());
    }

    let eid = EnvId::parse(&env_id).map_err(|e| e.to_string())?;
    let resolved = resolve_filesystem_path(&dest_path);

    let content = state.with_unlocked(|vault| {
        let entry = vault
            .manifest
            .environments
            .iter()
            .find(|e| e.id == eid)
            .ok_or_else(|| LvError::EnvironmentNotFound(env_id.clone()))?;

        let env = EnvironmentRecord::load(&entry.record_id, &vault.vek, &vault.paths)?;

        Ok(match format {
            ExportFormat::DotEnv => format_dotenv(&env.variables),
            ExportFormat::Json => format_json_vars(&env.variables)?,
        })
    }).map_err(|e| e.to_string())?;

    write_plaintext_export(&resolved, content.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_deserialize_execute_import_input() {
        let json = r#"{
            "envId": "01934988-82ef-7d43-98fe-622879579344",
            "fileContent": "FOO=BAR\nBAZ=QUX",
            "format": "dotenv",
            "strategy": "overwrite"
        }"#;
        let res: Result<ExecuteImportInput, _> = serde_json::from_str(json);
        assert!(res.is_ok(), "Failed to deserialize: {:?}", res.err());
    }
}



#[cfg(all(test, unix))]
mod export_file_tests {
    use super::write_plaintext_export;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn export_file_is_owner_only_even_when_overwriting() {
        let dir = std::env::temp_dir().join(format!("lv-export-test-{}", std::process::id()));
        let path = dir.join("nested").join("out.env");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "old").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();

        write_plaintext_export(&path, b"A=1\n").unwrap();

        assert_eq!(std::fs::read_to_string(&path).unwrap(), "A=1\n");
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn export_error_names_the_path() {
        let err = write_plaintext_export(std::path::Path::new("/dev/null/x/out.env"), b"x").unwrap_err();
        assert!(err.contains("/dev/null/x/out.env"), "{err}");
    }
}
