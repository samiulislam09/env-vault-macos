import React, { useState } from "react";
import { useVaultStore } from "../stores/vault-store";
import { api } from "../lib/tauri";
import { Settings, Shield, HardDrive, Download, Upload, CheckCircle2, AlertTriangle, FolderOpen, Sun, Moon, Monitor, Palette } from "lucide-react";
import { useTheme, type ThemePreference } from "../lib/theme";
import { ConfirmModal } from "./ConfirmModal";

export const SettingsView: React.FC = () => {
  const vaultPath = useVaultStore((s) => s.vaultPath);
  const checkStatus = useVaultStore((s) => s.checkStatus);
  const lockVault = useVaultStore((s) => s.lockVault);
  const { preference: themePref, setPreference: setThemePref } = useTheme();
  const [backupPassphrase, setBackupPassphrase] = useState("");
  const [backupSuccess, setBackupSuccess] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleCreateBackup = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    setBackupSuccess(null);
    if (!backupPassphrase) return;

    try {
      setLoading(true);
      const res = await api.createBackup(backupPassphrase);
      setBackupSuccess(`Backup saved: ${res.filePath} (${res.fileSizeBytes} bytes)`);
      setBackupPassphrase("");
    } catch (err: any) {
      setError(err.toString());
    } finally {
      setLoading(false);
    }
  };

  // ---- Restore / verify ----
  const [restorePath, setRestorePath] = useState("");
  const [restorePassphrase, setRestorePassphrase] = useState("");
  const [restoreMessage, setRestoreMessage] = useState<string | null>(null);
  const [restoreError, setRestoreError] = useState<string | null>(null);
  const [restoreBusy, setRestoreBusy] = useState(false);
  const [confirmRestoreOpen, setConfirmRestoreOpen] = useState(false);

  const handlePickBackup = async () => {
    try {
      const picked = await api.pickBackupFile();
      if (picked) setRestorePath(picked);
    } catch (err: any) {
      setRestoreError(err.toString());
    }
  };

  const handleVerify = async () => {
    setRestoreError(null);
    setRestoreMessage(null);
    if (!restorePath || !restorePassphrase) return;
    try {
      setRestoreBusy(true);
      const res = await api.verifyBackup(restorePath, restorePassphrase);
      if (res.isValid) {
        setRestoreMessage(
          `Backup is valid: ${res.fileCount} files, created ${new Date(res.createdAt * 1000).toLocaleString()}`
        );
      } else {
        setRestoreError("Backup failed verification.");
      }
    } catch (err: any) {
      setRestoreError(err.toString());
    } finally {
      setRestoreBusy(false);
    }
  };

  const handleRestore = async () => {
    setRestoreError(null);
    setRestoreMessage(null);
    try {
      setRestoreBusy(true);
      // Verify first so a wrong passphrase never touches the current vault.
      const check = await api.verifyBackup(restorePath, restorePassphrase);
      if (!check.isValid) throw new Error("Backup failed verification.");
      await api.restoreBackup(restorePath, restorePassphrase);
      setConfirmRestoreOpen(false);
      // The backend locks the vault during restore; clear UI state and
      // send the user to the unlock screen for the restored vault.
      await lockVault();
      await checkStatus();
    } catch (err: any) {
      setConfirmRestoreOpen(false);
      setRestoreError(err.toString());
    } finally {
      setRestoreBusy(false);
    }
  };

  return (
    <div className="flex-1 overflow-y-auto p-8 max-w-3xl space-y-6">
      <div>
        <h1 className="text-xl font-bold tracking-tight text-fg flex items-center gap-2">
          <Settings className="w-5 h-5 text-indigo-400" />
          <span>Vault Settings</span>
        </h1>
        <p className="text-xs text-zinc-400 mt-1">
          Cryptographic security and backup management.
        </p>
      </div>

      {/* Vault Info */}
      <div className="bg-surface border border-line rounded-xl p-5 space-y-4">
        <h2 className="text-sm font-semibold text-fg flex items-center gap-2">
          <Shield className="w-4 h-4 text-emerald-400" />
          <span>Security Architecture</span>
        </h2>
        <div className="grid grid-cols-2 gap-3 text-xs">
          <div className="p-3 bg-app rounded-lg border border-zinc-800">
            <span className="text-zinc-500 block text-[11px]">Primary Cipher</span>
            <span className="text-fg font-mono font-medium">XChaCha20-Poly1305</span>
          </div>
          <div className="p-3 bg-app rounded-lg border border-zinc-800">
            <span className="text-zinc-500 block text-[11px]">Key Derivation</span>
            <span className="text-fg font-mono font-medium">Argon2id (Memory-Hard)</span>
          </div>
          <div className="p-3 bg-app rounded-lg border border-zinc-800">
            <span className="text-zinc-500 block text-[11px]">Persistence Engine</span>
            <span className="text-fg font-mono font-medium">Encrypted Filesystem (No DB)</span>
          </div>
          <div className="p-3 bg-app rounded-lg border border-zinc-800">
            <span className="text-zinc-500 block text-[11px]">Atomic Write Strategy</span>
            <span className="text-fg font-mono font-medium">Write-Ahead Journal + Fsync</span>
          </div>
        </div>
      </div>

      {/* Appearance */}
      <div className="bg-surface border border-line rounded-xl p-5">
        <h2 className="text-sm font-semibold text-fg flex items-center gap-2 mb-2">
          <Palette className="w-4 h-4 text-violet-400" />
          <span>Appearance</span>
        </h2>
        <p className="text-xs text-zinc-400 mb-4">
          Choose a theme, or follow your operating system setting.
        </p>
        <div className="grid grid-cols-3 gap-2" role="radiogroup" aria-label="Theme">
          {(
            [
              { value: "system", label: "System", icon: Monitor },
              { value: "light", label: "Light", icon: Sun },
              { value: "dark", label: "Dark", icon: Moon },
            ] as { value: ThemePreference; label: string; icon: typeof Sun }[]
          ).map(({ value, label, icon: Icon }) => (
            <button
              key={value}
              type="button"
              role="radio"
              aria-checked={themePref === value}
              onClick={() => setThemePref(value)}
              className={`flex items-center justify-center gap-1.5 py-2 px-3 rounded-lg text-xs font-medium border transition ${
                themePref === value
                  ? "bg-indigo-600/15 border-indigo-500/40 text-indigo-300"
                  : "bg-sunken border-line-strong text-zinc-400 hover:text-fg"
              }`}
            >
              <Icon className="w-3.5 h-3.5" />
              <span>{label}</span>
            </button>
          ))}
        </div>
      </div>

      {/* Encrypted Backup */}
      <div className="bg-surface border border-line rounded-xl p-5">
        <h2 className="text-sm font-semibold text-fg flex items-center gap-2 mb-2">
          <Download className="w-4 h-4 text-indigo-400" />
          <span>Create Encrypted Backup</span>
        </h2>
        <p className="text-xs text-zinc-400 mb-4">
          Export an authenticated, encrypted archive (.lvbackup) of all projects and environments.
        </p>

        {error && (
          <div className="p-3 bg-rose-500/10 border border-rose-500/20 rounded-lg text-rose-300 text-xs mb-4">
            {error}
          </div>
        )}

        {backupSuccess && (
          <div className="p-3 bg-emerald-500/10 border border-emerald-500/20 rounded-lg text-emerald-300 text-xs mb-4 flex items-center gap-2">
            <CheckCircle2 className="w-4 h-4 text-emerald-400 shrink-0" />
            <span className="font-mono truncate">{backupSuccess}</span>
          </div>
        )}

        <form onSubmit={handleCreateBackup} className="space-y-3">
          <div>
            <label className="block text-xs font-medium text-zinc-300 mb-1">
              Backup Passphrase
            </label>
            <input
              type="password"
              required
              value={backupPassphrase}
              onChange={(e) => setBackupPassphrase(e.target.value)}
              placeholder="Enter strong passphrase for backup encryption"
              className="w-full bg-app border border-line-strong rounded-lg px-3 py-2 text-xs text-fg placeholder-zinc-500 focus:outline-none focus:border-indigo-500"
            />
          </div>

          <button
            type="submit"
            disabled={loading || !backupPassphrase}
            className="flex items-center gap-2 px-4 py-2 bg-indigo-600 hover:bg-indigo-500 disabled:opacity-50 text-white rounded-lg text-xs font-medium transition"
          >
            <Download className="w-3.5 h-3.5" />
            <span>{loading ? "Encrypting Backup..." : "Generate .lvbackup Archive"}</span>
          </button>
        </form>
      </div>

      {/* Restore / Verify Backup */}
      <div className="bg-surface border border-line rounded-xl p-5">
        <h2 className="text-sm font-semibold text-fg flex items-center gap-2 mb-2">
          <Upload className="w-4 h-4 text-amber-400" />
          <span>Verify or Restore Backup</span>
        </h2>
        <p className="text-xs text-zinc-400 mb-4">
          Restoring replaces the current vault with the backup's contents. You will need the
          master password that was in use when the backup was made.
        </p>

        {restoreError && (
          <div className="p-3 bg-rose-500/10 border border-rose-500/20 rounded-lg text-rose-300 text-xs mb-4 flex items-center gap-2">
            <AlertTriangle className="w-4 h-4 shrink-0" />
            <span>{restoreError}</span>
          </div>
        )}

        {restoreMessage && (
          <div className="p-3 bg-emerald-500/10 border border-emerald-500/20 rounded-lg text-emerald-300 text-xs mb-4 flex items-center gap-2">
            <CheckCircle2 className="w-4 h-4 text-emerald-400 shrink-0" />
            <span>{restoreMessage}</span>
          </div>
        )}

        <div className="space-y-3">
          <div>
            <label className="block text-xs font-medium text-zinc-300 mb-1">Backup File</label>
            <div className="flex gap-2">
              <input
                type="text"
                value={restorePath}
                onChange={(e) => setRestorePath(e.target.value)}
                placeholder="/path/to/backup.lvbackup"
                className="flex-1 bg-app border border-line-strong rounded-lg px-3 py-2 text-xs text-fg font-mono placeholder-zinc-500 focus:outline-none focus:border-indigo-500"
              />
              <button
                type="button"
                onClick={handlePickBackup}
                className="flex items-center gap-1.5 px-3 py-2 bg-zinc-800 hover:bg-zinc-700 text-fg rounded-lg text-xs font-medium transition"
              >
                <FolderOpen className="w-3.5 h-3.5" />
                <span>Browse</span>
              </button>
            </div>
          </div>
          <div>
            <label className="block text-xs font-medium text-zinc-300 mb-1">Backup Passphrase</label>
            <input
              type="password"
              value={restorePassphrase}
              onChange={(e) => setRestorePassphrase(e.target.value)}
              placeholder="Passphrase used when the backup was created"
              className="w-full bg-app border border-line-strong rounded-lg px-3 py-2 text-xs text-fg placeholder-zinc-500 focus:outline-none focus:border-indigo-500"
            />
          </div>
          <div className="flex gap-2">
            <button
              type="button"
              onClick={handleVerify}
              disabled={restoreBusy || !restorePath || !restorePassphrase}
              className="flex items-center gap-2 px-4 py-2 bg-zinc-800 hover:bg-zinc-700 disabled:opacity-50 text-fg rounded-lg text-xs font-medium transition"
            >
              <CheckCircle2 className="w-3.5 h-3.5" />
              <span>Verify</span>
            </button>
            <button
              type="button"
              onClick={() => setConfirmRestoreOpen(true)}
              disabled={restoreBusy || !restorePath || !restorePassphrase}
              className="flex items-center gap-2 px-4 py-2 bg-amber-600 hover:bg-amber-500 disabled:opacity-50 text-white rounded-lg text-xs font-medium transition"
            >
              <Upload className="w-3.5 h-3.5" />
              <span>Restore</span>
            </button>
          </div>
        </div>
      </div>

      {vaultPath && (
        <div className="bg-surface border border-line rounded-xl p-5">
          <h2 className="text-sm font-semibold text-fg flex items-center gap-2 mb-2">
            <HardDrive className="w-4 h-4 text-zinc-400" />
            <span>Vault Location</span>
          </h2>
          <p className="text-xs text-zinc-300 font-mono break-all">{vaultPath}</p>
        </div>
      )}

      <ConfirmModal
        isOpen={confirmRestoreOpen}
        title="Restore backup?"
        message="This overwrites your current vault with the backup and locks LocalVault. Anything added since the backup was made will be lost."
        confirmLabel="Restore"
        isLoading={restoreBusy}
        onConfirm={handleRestore}
        onClose={() => setConfirmRestoreOpen(false)}
      />
    </div>
  );
};
