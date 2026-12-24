use clap::{Parser, Subcommand};
use localvault_core::{LvError, LvResult};
use localvault_environments::EnvironmentRecord;
use localvault_io::{format_dotenv, format_json_vars};
use localvault_projects::ProjectRecord;
use localvault_storage::VaultPaths;
use localvault_vault::{create_vault, unlock_vault, UnlockedVault};
use std::io::{self, IsTerminal, Write};
use std::process::Command;

#[derive(Parser)]
#[command(name = "localvault")]
#[command(author, version)]
#[command(about = "Local-first, encrypted secrets & environment manager", long_about = None)]
struct Cli {
    #[arg(short, long, help = "Custom vault directory path")]
    vault_path: Option<String>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    #[command(about = "Initialize a new encrypted LocalVault")]
    Init,

    #[command(about = "Check current vault status")]
    Status,

    #[command(about = "List projects and their environments")]
    List {
        #[arg(short, long, help = "Only show this project (name or ID)")]
        project: Option<String>,
    },

    #[command(about = "Print a single variable's value")]
    Get {
        #[arg(help = "Variable key, e.g. DATABASE_URL")]
        key: String,

        #[arg(short, long, help = "Project name or ID")]
        project: String,

        #[arg(short, long, help = "Environment name or ID")]
        env: String,
    },

    #[command(about = "Execute a command with decrypted environment variables injected into child process")]
    Run {
        #[arg(short, long, help = "Project name or ID")]
        project: String,

        #[arg(short, long, help = "Environment name or ID (e.g. development, staging, production)")]
        env: String,

        #[arg(last = true, required = true, help = "Command and arguments to execute")]
        command: Vec<String>,
    },

    #[command(about = "Export an environment's variables to stdout (plaintext!)")]
    Export {
        #[arg(short, long, help = "Project name or ID")]
        project: String,

        #[arg(short, long, help = "Environment name or ID")]
        env: String,

        #[arg(short, long, default_value = "dotenv", value_parser = ["dotenv", "json"])]
        format: String,
    },
}

/// Read a password without echoing it when attached to a terminal.
/// Falls back to a plain line read when stdin is piped (scripts / CI).
fn prompt_password(prompt: &str) -> LvResult<String> {
    if io::stdin().is_terminal() {
        rpassword::prompt_password(format!("{prompt}: ")).map_err(LvError::Io)
    } else {
        eprint!("{prompt}: ");
        io::stderr().flush().map_err(LvError::Io)?;
        let mut input = String::new();
        io::stdin().read_line(&mut input).map_err(LvError::Io)?;
        Ok(input.trim_end_matches(['\r', '\n']).to_string())
    }
}

fn fail(msg: impl AsRef<str>) -> ! {
    eprintln!("Error: {}", msg.as_ref());
    std::process::exit(1);
}

fn open_vault(paths: &VaultPaths) -> LvResult<UnlockedVault> {
    if !paths.vault_exists() {
        fail("Vault not found. Run 'localvault init' first.");
    }
    let password = prompt_password("Enter master password")?;
    let mut vault = unlock_vault(paths, &password)?;
    if localvault_vault::needs_migration(&vault) {
        // Upgrading writes to the vault, so it needs the lock.
        match localvault_storage::VaultLock::try_acquire(paths)? {
            Some(_lock) => {
                if let Some(from) = localvault_vault::migrate_if_needed(&mut vault)? {
                    eprintln!("Upgraded vault from schema v{from} (snapshot saved in backups/).");
                }
            }
            None => fail(
                "This vault needs a one-time upgrade, but LocalVault is open. Close the app and try again.",
            ),
        }
    }
    Ok(vault)
}

fn matches(name: &str, id: &str, query: &str) -> bool {
    name.eq_ignore_ascii_case(query) || id.eq_ignore_ascii_case(query)
}

/// All projects in the vault, in manifest order.
fn load_projects(vault: &UnlockedVault) -> Vec<ProjectRecord> {
    vault
        .manifest
        .projects
        .iter()
        .filter_map(|p| ProjectRecord::load(&p.record_id, &vault.vek, &vault.paths).ok())
        .collect()
}

fn find_project(vault: &UnlockedVault, query: &str) -> ProjectRecord {
    let found: Vec<_> = load_projects(vault)
        .into_iter()
        .filter(|p| matches(&p.name, &p.id.to_string_repr(), query))
        .collect();
    match found.len() {
        0 => fail(format!("Project '{query}' not found. Try 'localvault list'.")),
        1 => found.into_iter().next().unwrap(),
        _ => fail(format!("Several projects are named '{query}'. Pass the project ID instead.")),
    }
}

fn load_environments(vault: &UnlockedVault, project: &ProjectRecord) -> Vec<EnvironmentRecord> {
    vault
        .manifest
        .environments
        .iter()
        .filter(|e| e.project_id == project.id)
        .filter_map(|e| EnvironmentRecord::load(&e.record_id, &vault.vek, &vault.paths).ok())
        .collect()
}

/// Resolve an environment strictly within the given project.
fn find_environment(vault: &UnlockedVault, project_query: &str, env_query: &str) -> EnvironmentRecord {
    let project = find_project(vault, project_query);
    let found: Vec<_> = load_environments(vault, &project)
        .into_iter()
        .filter(|e| matches(&e.name, &e.id.to_string_repr(), env_query))
        .collect();
    match found.len() {
        0 => fail(format!("Environment '{env_query}' not found in project '{}'", project.name)),
        1 => found.into_iter().next().unwrap(),
        _ => fail(format!(
            "Several environments in '{}' are named '{env_query}'. Pass the environment ID instead.",
            project.name
        )),
    }
}

fn resolve_paths(custom: Option<String>) -> LvResult<VaultPaths> {
    if let Some(p) = custom {
        Ok(VaultPaths::new(std::path::PathBuf::from(p)))
    } else {
        let default_dir = VaultPaths::default_vault_dir()?;
        Ok(VaultPaths::new(default_dir))
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let paths = resolve_paths(cli.vault_path)?;

    match cli.command {
        Commands::Init => {
            if paths.vault_exists() {
                eprintln!("Error: Vault already exists at {}", paths.root_dir.display());
                std::process::exit(1);
            }

            // Hold the vault lock so the desktop app can't write at the same time.
            let _lock = match localvault_storage::VaultLock::try_acquire(&paths)? {
                Some(lock) => lock,
                None => fail("The vault is in use by another LocalVault process (the app or another `localvault` command). Close it and try again."),
            };

            println!("Creating new LocalVault at {}", paths.root_dir.display());
            let password = prompt_password("Set master password (min 8 chars)")?;
            let confirm = prompt_password("Confirm master password")?;

            if password != confirm {
                eprintln!("Error: Passwords do not match.");
                std::process::exit(1);
            }

            let created = create_vault(&paths, &password, None)?;
            println!("\n✅ Vault created successfully!");
            println!("Vault ID: {}", created.vault_id);
            println!("\n⚠️  IMPORTANT: Save your recovery key in a secure location!");
            println!("Recovery Key:\n{}", created.recovery_key);
            println!("\nThis key is displayed ONCE and cannot be recovered.");
        }

        Commands::Status => {
            let exists = paths.vault_exists();
            println!("LocalVault Storage: {}", paths.root_dir.display());
            println!("Vault Exists: {}", if exists { "Yes" } else { "No" });
        }

        Commands::List { project } => {
            let vault = open_vault(&paths)?;
            let projects = match project {
                Some(q) => vec![find_project(&vault, &q)],
                None => load_projects(&vault),
            };
            if projects.is_empty() {
                println!("No projects yet.");
            }
            for p in &projects {
                println!("{}  ({})", p.name, p.id.to_string_repr());
                let envs = load_environments(&vault, p);
                if envs.is_empty() {
                    println!("    (no environments)");
                }
                for e in envs {
                    println!(
                        "    - {}{}  [{} vars]  ({})",
                        e.name,
                        if e.is_production { " (production)" } else { "" },
                        e.variables.len(),
                        e.id.to_string_repr()
                    );
                }
            }
        }

        Commands::Get { key, project, env } => {
            let vault = open_vault(&paths)?;
            let env_record = find_environment(&vault, &project, &env);
            match env_record.variables.iter().find(|v| v.key == key) {
                Some(v) => println!("{}", v.value),
                None => fail(format!("Variable '{key}' not found in '{}'", env_record.name)),
            }
        }

        Commands::Run { project, env, command } => {
            let vault = open_vault(&paths)?;
            let env_record = find_environment(&vault, &project, &env);

            eprintln!(
                "Injecting {} variables from [{}] into: {}",
                env_record.variables.len(),
                env_record.name,
                command.join(" ")
            );

            let mut cmd = Command::new(&command[0]);
            cmd.args(&command[1..]);

            // Runtime Injection: inject variables into child process environment
            for var in &env_record.variables {
                cmd.env(&var.key, &var.value);
            }

            let status = cmd.status()?;
            std::process::exit(status.code().unwrap_or(1));
        }

        Commands::Export { project, env, format } => {
            let vault = open_vault(&paths)?;
            let env_record = find_environment(&vault, &project, &env);
            if io::stdout().is_terminal() {
                eprintln!("Warning: printing plaintext secrets. Redirect to a file you will not commit.");
            }
            let out = match format.as_str() {
                "json" => format_json_vars(&env_record.variables)?,
                _ => format_dotenv(&env_record.variables),
            };
            print!("{out}");
            if !out.ends_with('\n') {
                println!();
            }
        }
    }

    Ok(())
}
