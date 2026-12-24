import React, { useEffect, useRef, useState } from "react";
import { api } from "../lib/tauri";
import { useVaultStore } from "../stores/vault-store";
import { KeyRound, ArrowRight, ShieldAlert, Fingerprint } from "lucide-react";

// Auto-prompt Touch ID only once per app launch, not after every (auto-)lock.
let promptedThisLaunch = false;

export const VaultUnlock: React.FC = () => {
  const [password, setPassword] = useState("");
  const [recoveryKey, setRecoveryKey] = useState("");
  const [useRecovery, setUseRecovery] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);

  const unlockVault = useVaultStore((s) => s.unlockVault);
  const unlockWithRecovery = useVaultStore((s) => s.unlockWithRecovery);
  const unlockWithBiometric = useVaultStore((s) => s.unlockWithBiometric);
  const [touchIdEnabled, setTouchIdEnabled] = useState(false);
  const [touchIdBusy, setTouchIdBusy] = useState(false);
  const mounted = useRef(true);

  const handleTouchId = async () => {
    setError(null);
    setTouchIdBusy(true);
    try {
      await unlockWithBiometric();
    } catch (err: any) {
      const msg = err?.message ?? String(err);
      if (mounted.current && !/cancel/i.test(msg)) setError(msg);
      // The backend turns Touch ID off if the vault changed; reflect that.
      api.biometricStatus().then((s) => mounted.current && setTouchIdEnabled(s.enabled)).catch(() => {});
    } finally {
      if (mounted.current) setTouchIdBusy(false);
    }
  };

  useEffect(() => {
    mounted.current = true;
    api
      .biometricStatus()
      .then((s) => {
        if (!mounted.current) return;
        setTouchIdEnabled(s.enabled);
        if (s.enabled && !promptedThisLaunch) {
          promptedThisLaunch = true;
          handleTouchId();
        }
      })
      .catch(() => {});
    return () => {
      mounted.current = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleUnlock = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    setLoading(true);

    try {
      if (useRecovery) {
        await unlockWithRecovery(recoveryKey.trim());
      } else {
        await unlockVault(password);
      }
    } catch (err: any) {
      setError(useRecovery ? "Invalid recovery key" : "Authentication failed — wrong password");
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="flex flex-col items-center justify-center min-h-screen px-6 py-12">
      <div className="w-full max-w-sm bg-surface border border-line rounded-xl p-8 shadow-2xl">
        <div className="flex flex-col items-center text-center mb-6">
          <img
            src="/logo.png"
            alt="LocalVault"
            className="w-16 h-16 rounded-2xl mb-4 shadow-xl border border-indigo-500/30 object-contain"
          />
          <h1 className="text-xl font-bold tracking-tight text-fg">LocalVault Locked</h1>
          <p className="text-xs text-zinc-400 mt-1">
            Enter your credentials to decrypt the vault.
          </p>
        </div>

        {error && (
          <div className="p-3 bg-rose-500/10 border border-rose-500/20 rounded-lg text-rose-300 text-xs mb-4 flex items-center gap-2">
            <ShieldAlert className="w-4 h-4 shrink-0 text-rose-400" />
            <span>{error}</span>
          </div>
        )}

        <form onSubmit={handleUnlock} className="space-y-4">
          {!useRecovery ? (
            <div>
              <label className="block text-xs font-medium text-zinc-300 mb-1.5">
                Master Password
              </label>
              <input
                type="password"
                required
                autoFocus
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                placeholder="••••••••••••"
                className="w-full bg-app border border-line-strong rounded-lg px-3.5 py-2.5 text-sm text-fg placeholder-zinc-500 focus:outline-none focus:border-indigo-500 transition"
              />
            </div>
          ) : (
            <div>
              <label className="block text-xs font-medium text-zinc-300 mb-1.5">
                Emergency Recovery Key
              </label>
              <textarea
                required
                autoFocus
                rows={3}
                value={recoveryKey}
                onChange={(e) => setRecoveryKey(e.target.value)}
                placeholder="ABCDE-FGHIJ-KLMNO-..."
                className="w-full bg-app border border-line-strong rounded-lg p-3 font-mono text-xs text-fg placeholder-zinc-500 focus:outline-none focus:border-indigo-500 transition"
              />
            </div>
          )}

          <button
            type="submit"
            disabled={loading}
            className="w-full flex items-center justify-center gap-2 py-2.5 px-4 bg-indigo-600 hover:bg-indigo-500 disabled:opacity-50 text-white text-sm font-medium rounded-lg transition shadow-lg shadow-indigo-600/20"
          >
            <span>{loading ? "Decrypting..." : "Unlock Vault"}</span>
            <ArrowRight className="w-4 h-4" />
          </button>
        </form>

        {touchIdEnabled && !useRecovery && (
          <button
            type="button"
            onClick={handleTouchId}
            disabled={touchIdBusy}
            className="mt-3 w-full flex items-center justify-center gap-2 py-2.5 px-4 bg-zinc-800 hover:bg-zinc-700 disabled:opacity-50 text-fg text-sm font-medium rounded-lg border border-zinc-700 transition"
          >
            <Fingerprint className="w-4 h-4 text-indigo-400" />
            <span>{touchIdBusy ? "Waiting for Touch ID..." : "Unlock with Touch ID"}</span>
          </button>
        )}

        <div className="mt-5 text-center">
          <button
            type="button"
            onClick={() => {
              setUseRecovery(!useRecovery);
              setError(null);
            }}
            className="text-xs text-zinc-400 hover:text-indigo-400 transition inline-flex items-center gap-1.5"
          >
            <KeyRound className="w-3.5 h-3.5" />
            <span>{useRecovery ? "Use Master Password" : "Forgot Password? Use Recovery Key"}</span>
          </button>
        </div>
      </div>
    </div>
  );
};
