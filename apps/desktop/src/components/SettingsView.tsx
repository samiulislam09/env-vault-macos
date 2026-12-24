import React, { useEffect, useState } from "react";
import { useVaultStore } from "../stores/vault-store";
import { api } from "../lib/tauri";
import { Settings, Shield, HardDrive, Download, Upload, CheckCircle2, AlertTriangle, FolderOpen, Sun, Moon, Monitor, Palette, Timer, ClipboardX, Fingerprint, KeyRound, RefreshCw } from "lucide-react";
import {
  AUTO_LOCK_OPTIONS,
  CLIPBOARD_CLEAR_OPTIONS,
  updateSecurityPrefs,
  useSecurityPrefs,
} from "../lib/security-prefs";
import type { BiometricStatus } from "../lib/types";
import { useTheme, type ThemePreference } from "../lib/theme";
import { ConfirmModal } from "./ConfirmModal";
import { RecoveryKeyModal } from "./RecoveryKeyModal";

export const SettingsView: React.FC = () => {
  const vaultPath = useVaultStore((s) => s.vaultPath);
  const checkStatus = useVaultStore((s) => s.checkStatus);
  const lockVault = useVaultStore((s) => s.lockVault);
  const { preference: themePref, setPreference: setThemePref } = useTheme();
  const securityPrefs = useSecurityPrefs();

  // ---- Master password & recovery key ----
  const [pwCurrent, setPwCurrent] = useState("");
  const [pwNew, setPwNew] = useState("");
  const [pwConfirm, setPwConfirm] = useState("");
  const [pwBusy, setPwBusy] = useState(false);
  const [pwError, setPwError] = useState<string | null>(null);
  const [rkPassword, setRkPassword] = useState("");
  const [rkBusy, setRkBusy] = useState(false);
  const [rkError, setRkError] = useState<string | null>(null);
  const [issuedKey, setIssuedKey] = useState<{ key: string; title: string } | null>(null);

  const friendly = (err: any) => {
    const msg = err?.message ?? String(err);
    return /Authentication failed/i.test(msg) ? "Current password is incorrect." : msg;
  };

  const handleChangePassword = async (e: React.FormEvent) => {
    e.preventDefault();
    setPwError(null);
    if (pwNew.length < 8) return setPwError("New password must be at least 8 characters.");
    if (pwNew !== pwConfirm) return setPwError("New passwords don't match.");
    try {
      setPwBusy(true);
      const res = await api.changeMasterPassword(pwCurrent, pwNew);
      setPwCurrent("");
      setPwNew("");
      setPwConfirm("");
      setIssuedKey({ key: res.recoveryKey, title: "Password changed" });
    } catch (err: any) {
      setPwError(friendly(err));
    } finally {
      setPwBusy(false);
    }
  };

  const handleRegenerateKey = async (e: React.FormEvent) => {
    e.preventDefault();
    setRkError(null);
    try {
      setRkBusy(true);
      const res = await api.regenerateRecoveryKey(rkPassword);
      setRkPassword("");
      setIssuedKey({ key: res.recoveryKey, title: "New recovery key" });
    } catch (err: any) {
      setRkError(friendly(err));
    } finally {
      setRkBusy(false);
    }
  };

  // ---- Touch ID ----
  const [bio, setBio] = useState<BiometricStatus | null>(null);
  const [bioBusy, setBioBusy] = useState(false);
  const [bioError, setBioError] = useState<string | null>(null);
  useEffect(() => {
    api.biometricStatus().then(setBio).catch(() => setBio({ available: false, enabled: false }));
  }, []);
  const toggleTouchId = async () => {
    if (!bio) return;
    setBioError(null);
    setBioBusy(true);
    try {
      if (bio.enabled) await api.disableBiometricUnlock();
      else await api.enableBiometricUnlock();
      setBio(await api.biometricStatus());
    } catch (err: any) {
      const msg = err?.message ?? String(err);
      if (!/cancel/i.test(msg)) setBioError(msg);
    } finally {
      setBioBusy(false);
    }
  };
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

      {/* Security */}
      <div className="bg-surface border border-line rounded-xl p-5 space-y-5">
        <h2 className="text-sm font-semibold text-fg flex items-center gap-2">
          <Shield className="w-4 h-4 text-indigo-400" />
          <span>Security</span>
        </h2>

        <div className="flex items-start justify-between gap-4">
          <div>
            <div className="text-xs font-medium text-fg flex items-center gap-1.5">
              <Timer className="w-3.5 h-3.5 text-zinc-400" /> Auto-lock
            </div>
            <p className="text-[11px] text-zinc-500 mt-0.5">
              Lock after this long without activity. Time the Mac spends asleep counts.
            </p>
          </div>
          <select
            value={securityPrefs.autoLockMinutes}
            onChange={(e) => updateSecurityPrefs({ autoLockMinutes: Number(e.target.value) })}
            className="shrink-0 bg-sunken border border-line-strong rounded-lg px-2.5 py-1.5 text-xs text-fg focus:outline-none focus:border-indigo-500"
            aria-label="Auto-lock after"
          >
            {AUTO_LOCK_OPTIONS.map((m) => (
              <option key={m} value={m}>
                {m === 0 ? "Never" : m === 60 ? "1 hour" : `${m} minute${m === 1 ? "" : "s"}`}
              </option>
            ))}
          </select>
        </div>

        <div className="flex items-start justify-between gap-4">
          <div>
            <div className="text-xs font-medium text-fg flex items-center gap-1.5">
              <ClipboardX className="w-3.5 h-3.5 text-zinc-400" /> Clear copied secrets
            </div>
            <p className="text-[11px] text-zinc-500 mt-0.5">
              Wipe the clipboard after a copy, unless you've copied something else since. Copies
              are also hidden from clipboard-history apps.
            </p>
          </div>
          <select
            value={securityPrefs.clipboardClearSeconds}
            onChange={(e) => updateSecurityPrefs({ clipboardClearSeconds: Number(e.target.value) })}
            className="shrink-0 bg-sunken border border-line-strong rounded-lg px-2.5 py-1.5 text-xs text-fg focus:outline-none focus:border-indigo-500"
            aria-label="Clear clipboard after"
          >
            {CLIPBOARD_CLEAR_OPTIONS.map((sec) => (
              <option key={sec} value={sec}>
                {sec === 0 ? "Never" : sec >= 60 ? `${sec / 60} minute${sec === 60 ? "" : "s"}` : `${sec} seconds`}
              </option>
            ))}
          </select>
        </div>

        {bio?.available && (
          <div className="pt-4 border-t border-line">
            <div className="flex items-start justify-between gap-4">
              <div>
                <div className="text-xs font-medium text-fg flex items-center gap-1.5">
                  <Fingerprint className="w-3.5 h-3.5 text-zinc-400" /> Unlock with Touch ID
                </div>
                <p className="text-[11px] text-zinc-500 mt-0.5 max-w-md">
                  Keeps the vault key in your macOS login Keychain and releases it only after Touch
                  ID. Your master password is still needed if Touch ID is turned off or the vault is
                  restored.
                </p>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={bio.enabled}
                aria-label="Unlock with Touch ID"
                disabled={bioBusy}
                onClick={toggleTouchId}
                className={`shrink-0 relative w-9 h-5 rounded-full transition disabled:opacity-50 ${
                  bio.enabled ? "bg-indigo-600" : "bg-zinc-700"
                }`}
              >
                <span
                  className={`absolute top-0.5 left-0.5 w-4 h-4 rounded-full bg-white shadow transition-transform ${
                    bio.enabled ? "translate-x-4" : ""
                  }`}
                />
              </button>
            </div>
            {bioError && <p className="mt-2 text-[11px] text-rose-400">{bioError}</p>}
          </div>
        )}
      </div>

      {/* Master password & recovery key */}
      <div className="bg-surface border border-line rounded-xl p-5 space-y-5">
        <h2 className="text-sm font-semibold text-fg flex items-center gap-2">
          <KeyRound className="w-4 h-4 text-amber-400" />
          <span>Master Password &amp; Recovery Key</span>
        </h2>

        <form onSubmit={handleChangePassword} className="space-y-2.5">
          <div className="text-xs font-medium text-fg">Change master password</div>
          <p className="text-[11px] text-zinc-500">
            Also rotates the vault's encryption key, re-encrypts all data and issues a new recovery
            key. Backups made before the change still open with the old password.
          </p>
          <input type="password" autoComplete="current-password" placeholder="Current password" value={pwCurrent} onChange={(e) => setPwCurrent(e.target.value)} className="w-full bg-sunken border border-line-strong rounded-lg px-3 py-2 text-xs text-fg placeholder-zinc-500 focus:outline-none focus:border-indigo-500" />
          <div className="grid grid-cols-2 gap-2">
            <input type="password" autoComplete="new-password" placeholder="New password (8+ characters)" value={pwNew} onChange={(e) => setPwNew(e.target.value)} className="w-full bg-sunken border border-line-strong rounded-lg px-3 py-2 text-xs text-fg placeholder-zinc-500 focus:outline-none focus:border-indigo-500" />
            <input type="password" autoComplete="new-password" placeholder="Confirm new password" value={pwConfirm} onChange={(e) => setPwConfirm(e.target.value)} className="w-full bg-sunken border border-line-strong rounded-lg px-3 py-2 text-xs text-fg placeholder-zinc-500 focus:outline-none focus:border-indigo-500" />
          </div>
          {pwError && <p className="text-[11px] text-rose-400">{pwError}</p>}
          <button
            type="submit"
            disabled={pwBusy || !pwCurrent || !pwNew || !pwConfirm}
            className="flex items-center gap-2 px-4 py-2 bg-indigo-600 hover:bg-indigo-500 disabled:opacity-50 text-white rounded-lg text-xs font-medium transition"
          >
            <KeyRound className="w-3.5 h-3.5" />
            <span>{pwBusy ? "Re-encrypting vault..." : "Change Password"}</span>
          </button>
        </form>

        <form onSubmit={handleRegenerateKey} className="space-y-2.5 pt-4 border-t border-line">
          <div className="text-xs font-medium text-fg">Regenerate recovery key</div>
          <p className="text-[11px] text-zinc-500">
            Use this if your recovery key was lost or exposed. The old key stops working immediately.
          </p>
          <div className="flex gap-2">
            <input type="password" autoComplete="current-password" placeholder="Current password" value={rkPassword} onChange={(e) => setRkPassword(e.target.value)} className="w-full bg-sunken border border-line-strong rounded-lg px-3 py-2 text-xs text-fg placeholder-zinc-500 focus:outline-none focus:border-indigo-500" />
            <button
              type="submit"
              disabled={rkBusy || !rkPassword}
              className="shrink-0 flex items-center gap-2 px-4 py-2 bg-zinc-800 hover:bg-zinc-700 disabled:opacity-50 text-zinc-200 border border-zinc-700 rounded-lg text-xs font-medium transition"
            >
              <RefreshCw className="w-3.5 h-3.5" />
              <span>{rkBusy ? "Generating..." : "Regenerate"}</span>
            </button>
          </div>
          {rkError && <p className="text-[11px] text-rose-400">{rkError}</p>}
        </form>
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

      <RecoveryKeyModal
        recoveryKey={issuedKey?.key ?? null}
        title={issuedKey?.title ?? ""}
        onDone={() => setIssuedKey(null)}
      />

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
