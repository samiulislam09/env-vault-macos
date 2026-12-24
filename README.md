<p align="center">
  <img src="logo.png" alt="LocalVault Logo" width="120" height="120" style="border-radius: 24px;" />
</p>

# LocalVault

<p align="center">
  <strong>Local-First, Offline, Fully Encrypted Secrets & Environment Variable Manager for Developers</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Platform-macOS%20%7C%20Windows-black?style=flat-square" alt="Platform" />
  <img src="https://img.shields.io/badge/Framework-Tauri%202%20%2B%20Rust-orange?style=flat-square&logo=rust" alt="Tauri 2" />
  <img src="https://img.shields.io/badge/Frontend-React%2019%20%2B%20Tailwind%20CSS-blue?style=flat-square&logo=react" alt="React 19" />
  <img src="https://img.shields.io/badge/Crypto-Argon2id%20%2B%20XChaCha20--Poly1305-emerald?style=flat-square" alt="Crypto" />
  <img src="https://img.shields.io/badge/Storage-Zero%20Database%20(Filesystem%20Only)-purple?style=flat-square" alt="Zero Database" />
  <img src="https://img.shields.io/badge/License-MIT-green?style=flat-square" alt="License" />
</p>

---

## Overview

**LocalVault** is a desktop application and companion CLI for developers who manage many projects across many environments (Development, Staging, Production, GPU Server, Testing).

Inspired by the developer ergonomics of **Infisical**, **Doppler**, and **1Password**, LocalVault replaces scattered, unversioned `.env` files with one encrypted vault on your own machine — with no cloud dependency, remote backend, telemetry, or database.

### Core Guarantees

- **Zero Database**: No SQLite, PostgreSQL, MySQL, MongoDB, or Redis. The local filesystem is the only persistent store.
- **Full Encryption at Rest**: Every piece of persistent vault data — variable keys, secret values, descriptions, tags, project metadata, environment names, and the manifest — is encrypted and authenticated with **XChaCha20-Poly1305 AEAD**.
- **Memory-Hard KDF**: The master password is stretched with **Argon2id** (OWASP / RFC 9106 recommended parameters).
- **Secrets Stay in Rust**: Listing projects and environments never sends secret values to the UI. Values are decrypted only for an explicit reveal, copy, or export — and single-variable copies go straight from the vault to the clipboard without passing through the UI at all.
- **Crash-Safe Storage**: Multi-file changes are committed through a write-ahead journal, so a crash or power loss never leaves the vault half-updated.
- **Offline & Local-First**: Works 100% offline. No accounts, no subscriptions, no network calls.
- **Unified GUI & CLI**: Native desktop app for macOS and Windows plus a companion CLI (`localvault`) for injecting secrets into processes.

---

## Feature Tour

### ⚡ Quick Command Palette (`⌘K` / `Ctrl+K`)
A Raycast/Spotlight-style palette to search projects, jump between environments, add variables, paste `.env` files, run security audits, switch theme, or lock the vault.

### 📋 Single Variables & Full `.env` Paste
Add variables one by one, or switch to **Paste Full .env** to add many `KEY=VALUE` lines at once. LocalVault parses multiline values, escaped quotes and comments, detects conflicts in real time, and lets you choose *Overwrite* or *Keep existing* for duplicates.

### 🧩 Starter Templates & Environment Management
- **Starter templates** for new environments: Next.js, Node.js, Python, and AI/LLM projects.
- **Customizable starter environment** name when creating a project.
- **Inline rename**: double-click an environment tab (or click its ✏️) to rename it. Names must be unique within a project.
- **Clone** any environment (e.g. `Development` → `Staging`) with all its variables.

### 🛡️ Security Health & Leak Audit
Run an in-memory scan of any environment to flag:
- **Trivial defaults** (`password`, `123456`, `admin`, `secret`, `changeme`).
- **Plaintext `http://` URLs** in production environments.
- **Sandbox/test keys** (`sk_test_…`, `pk_test_…`) in production environments.
- **Unfilled placeholders** (`TODO`, `FIXME`, `<your-key>`).
- **Short secrets**, plus an overall **health score** (0–100) based on the findings.

### 🚀 Quick Copy Formats
Copy the active environment as:
- 🐳 **Docker flags**: `-e PORT="3000" -e DATABASE_URL="postgres://..."`
- 🐚 **Shell exports**: `export PORT="3000"`
- 📦 **JSON object**: `{ "PORT": "3000", ... }`
- 📄 **`.env` file**

Values are escaped correctly for each format (including `$`, backticks and quotes in shell output).

### 🌍 Export All Environments
Export every project at once from the dashboard, as a multi-environment `.env` bundle, a structured JSON bundle, or a Bash/Zsh loader script — copied to the clipboard or saved to a file you pick. Errors are shown in the dialog, and saved files are readable only by you.

### ⚖️ Side-by-Side Environment Diff
Compare any two environments (e.g. *Development* vs *Production*) to spot missing keys, mismatched values or empty properties — without ever sending the values to the UI.

### 🔐 Locking, Clipboard & Touch ID
- **Panic lock** (`⌘L`): instantly wipes the vault key from memory and locks the UI.
- **Auto-lock** after a configurable idle time (default 15 minutes). Time the Mac spends asleep counts, so it locks on wake if the limit passed.
- **Auto-clearing clipboard**: copied secrets are removed after a configurable delay (default 30 seconds) — unless you've copied something else since — and are hidden from clipboard-history apps.
- **Touch ID unlock** (macOS, opt-in). See [Touch ID security model](#touch-id-security-model).

### 🔑 Password & Recovery Key Management
- **Change master password**: verifies your current password, then **rotates the vault encryption key** and re-encrypts all data in one crash-safe step, and issues a new recovery key.
- **Regenerate recovery key** if it was lost or exposed; the old key stops working immediately.

### 💾 Encrypted Backup & Restore
Create passphrase-protected `.lvbackup` archives, verify them, and restore them from Settings. A restore replaces the vault exactly and atomically.

### 🎨 Light & Dark Themes
Light theme by default, with Dark and System (follow macOS) available from the sidebar, the command palette, or **Settings → Appearance**.

---

## Cryptographic Architecture

LocalVault uses a layered key hierarchy, so changing the password or recovery key never requires exposing the data key:

```
     Master Password                       Recovery Key
            │                                   │
            ▼                                   ▼
  Argon2id (memory-hard)              Argon2id (memory-hard)
            │                                   │
            ▼                                   ▼
  Key Encryption Key (KEK)            Recovery KEK
            │                                   │
            └──────────► unwraps ◄──────────────┘
                            │
                            ▼
            Vault Data Encryption Key (VEK)
                  [zeroized in memory]
                            │
          ┌─────────────────┴─────────────────┐
          ▼                                   ▼
  Encrypted Manifest                  Encrypted Records
   (manifest.enc)                    (records/<id>.enc)
```

### Cryptographic Standards
- **KDF**: Argon2id (64 MiB memory, 3 iterations, 4 lanes).
- **AEAD**: XChaCha20-Poly1305 with a fresh 192-bit random nonce for every write.
- **AAD**: Every record is cryptographically bound to its record ID and format version.
- **Zeroization**: Keys are held in `Zeroizing<T>` so memory is scrubbed when dropped.
- **Recovery Key**: 256 bits of secure randomness, encoded as Base32 (RFC 4648).
- **Key Rotation**: Changing the master password generates a new VEK and re-encrypts the manifest and every record.

### Touch ID Security Model
When enabled, the vault key is stored in your **macOS login Keychain** (protected by your Mac login password) and LocalVault releases it only after a successful Touch ID check. Note that Touch ID is enforced by LocalVault itself rather than by the Keychain item: Keychain items bound to biometrics require a Developer-ID–signed app. Touch ID unlock turns itself off automatically if the vault is restored or replaced, and your master password always still works.

---

## Data Integrity

- **Atomic file writes**: every file is written to a temporary file, `fsync`ed, then atomically renamed into place.
- **Crash-safe transactions**: changes spanning several files (creating or deleting projects and environments, vault creation, key rotation, restores) are staged, committed through a write-ahead journal, then applied. On the next start, interrupted transactions are finished or discarded — never left half-done.
- **One writer at a time**: launching LocalVault again focuses the open window, and every process that writes the vault (the app, `localvault init`) holds an exclusive OS lock on `vault.lock`. The OS releases it automatically if a process crashes.
- **Versioned format & migrations**: data is stored with named fields so new fields can be added safely. Future format changes run as migrations — after an automatic snapshot of the encrypted files — and a vault saved by a newer LocalVault is refused with an "update the app" message instead of being misread.

---

## File-Based Storage Layout

LocalVault keeps its data in the OS application data folder:

| OS | Location |
|:---|:---|
| macOS | `~/Library/Application Support/com.localvault.app/` |
| Windows | `%APPDATA%\LocalVault\` |
| Linux | `$XDG_DATA_HOME/localvault/` (default `~/.local/share/localvault/`) |

```
<data dir>/
│
├── vault/
│   ├── vault.header              # Format version, KDF salts/params, wrapped VEKs, password verifier
│   ├── manifest.enc              # Encrypted index of workspaces, projects, environments and record IDs
│   ├── records/                  # Encrypted records (UUID file names, no plaintext metadata)
│   │   ├── 4f8b2c1a-….enc        # e.g. an EnvironmentRecord (all variables of one environment)
│   │   └── 9c3e7d2b-….enc        # e.g. a ProjectRecord
│   ├── journal/                  # Write-ahead journal for in-flight transactions (normally empty)
│   └── vault.lock                # Cross-process write lock
│
├── backups/                      # Encrypted .lvbackup archives and pre-migration snapshots
├── config/                       # Non-sensitive settings (e.g. whether Touch ID unlock is on)
└── logs/                         # Reserved; nothing is logged today
```

- **Restrictive permissions**: on macOS/Linux, directories are created `0o700` and files `0o600`. On Windows the vault relies on the per-user ACL of `%APPDATA%`.
- **Plaintext exports** written by the app are created readable only by you (`0o600`).

---

## Repository Structure

LocalVault is a Cargo workspace plus a TypeScript frontend:

```
.
├── apps/
│   ├── desktop/                  # Tauri 2 desktop app (Vite, React 19, Tailwind CSS v4, Zustand)
│   └── cli/                      # Companion CLI (`localvault`)
│
├── crates/
│   ├── core/                     # Shared types, IDs (VaultId, ProjectId, EnvId, VarId), errors
│   ├── crypto/                   # Argon2id, XChaCha20-Poly1305, recovery keys, key wrapping
│   ├── storage/                  # Paths, atomic writes, transactions/journal, vault lock, permissions
│   ├── vault/                    # Vault lifecycle: create, unlock, key rotation, migrations, manifest
│   ├── projects/                 # Workspace and project records
│   ├── environments/             # Environment records, cloning, starter templates
│   ├── variables/                # Variable model, key validation, comparison engine
│   ├── io/                       # .env and JSON parsing/formatting, import preview
│   └── backup/                   # Encrypted backup archives and restore
│
├── Cargo.toml                    # Rust workspace manifest
└── package.json                  # Root convenience scripts
```

---

## Getting Started

### Prerequisites

- **Rust**: `1.89+` (`rustup update stable`)
- **Node.js**: `20.19+` or `22.12+`
- **Package manager**: `yarn` (or `npm`)
- **Operating system**: macOS (Apple Silicon or Intel) or Windows 10/11

---

### Running the Desktop App (Dev Mode)

From the project root:

```bash
# Option 1: convenience script from the root
yarn desktop

# Option 2: run directly from apps/desktop
cd apps/desktop
yarn tauri dev
```

1. The dev server starts at `http://localhost:1420`.
2. The native LocalVault window opens.
3. On first run, create your vault and **save your recovery key**.

> **Note:** dev builds use the same vault as an installed copy. To experiment safely, build the app and run it with a throwaway home directory, e.g. `HOME=/tmp/lv-test ./target/release/localvault-desktop` (macOS).

---

### Building Release Bundles

```bash
cd apps/desktop
yarn tauri build
```

This is a Cargo workspace, so bundles land in the **root** `target/` directory:
- macOS: `target/release/bundle/dmg/LocalVault_0.1.0_<arch>.dmg` and `target/release/bundle/macos/LocalVault.app`
- Windows (build on Windows): `target/release/bundle/nsis/LocalVault_0.1.0_x64-setup.exe` and `target/release/bundle/msi/`

Release builds are currently unsigned, so macOS will warn on first launch (right-click → **Open**).

---

### Using the Companion CLI (`localvault`)

A standalone Rust binary that works without the desktop app.

#### Build & Install

```bash
# Build a release binary
cargo build --release -p localvault-cli

# Install to ~/.cargo/bin/localvault
cargo install --path apps/cli
```

#### Commands

```bash
# Create a new encrypted vault
localvault init

# Show where the vault lives and whether it exists
localvault status

# List projects and environments
localvault list
localvault list --project "SeloraX"

# Print a single secret value
localvault get DATABASE_URL --project "SeloraX" --env "Production"

# Export an environment to stdout (plaintext: redirect carefully)
localvault export --project "SeloraX" --env "Development" --format dotenv > .env.local
localvault export --project "SeloraX" --env "Development" --format json

# Run a command with the environment's variables injected
localvault run --project "SeloraX" --env "Development" -- yarn dev
```

- `--project` and `--env` accept a name (case-insensitive) or an ID from `localvault list`; ambiguous names are rejected.
- `--vault-path <dir>` points at a non-default vault.
- The master password prompt is hidden when typed in a terminal.

> **Process injection**: `localvault run` passes decrypted variables directly to the child process's environment, so no plaintext `.env` file is written to disk.

---

## Running Automated Tests

```bash
# All Rust unit and integration tests (crypto, storage, crash recovery,
# locking, key rotation, migrations, backup/restore, CLI-facing logic)
cargo test --workspace

# Frontend type-check and production build
cd apps/desktop && yarn build
```

---

## Keyboard Shortcuts

| Shortcut | Action |
|:---|:---|
| **`⌘K` / `Ctrl+K`** | Open the command palette |
| **`⌘L` / `Ctrl+L`** | Lock LocalVault immediately |
| **`Esc`** | Close the active dialog or palette / cancel a rename |
| **`↑` / `↓`** | Move through palette items |
| **`Enter`** | Run the selected palette item / save a rename |
| **Double-click a tab** | Rename the environment |

---

## Security Best Practices

1. **Keep your master password safe.** There is no remote reset service.
2. **Store your recovery key safely.** It is the only way back in if you forget your master password. If it may have been exposed, regenerate it in **Settings**.
3. **Change your password if you suspect it leaked.** Changing it also rotates the vault key, so an old password plus an old copy of the vault can't read new data.
4. **Keep auto-lock and clipboard clearing on.**
5. **Handle plaintext exports with care.** Exported `.env` and JSON files are unencrypted — never commit them to version control.
6. **Back up regularly** with encrypted `.lvbackup` archives, stored somewhere other than this Mac.

---

## License

This project is licensed under the [MIT License](LICENSE).
