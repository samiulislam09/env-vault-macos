import { useSyncExternalStore } from "react";

/**
 * Per-device security preferences (not secrets, so localStorage is fine).
 * 0 means "never" for both settings.
 */
export interface SecurityPrefs {
  /** Lock the vault after this many minutes without user activity. */
  autoLockMinutes: number;
  /** Clear copied secrets from the clipboard after this many seconds. */
  clipboardClearSeconds: number;
}

export const AUTO_LOCK_OPTIONS = [0, 1, 5, 15, 30, 60] as const;
export const CLIPBOARD_CLEAR_OPTIONS = [0, 15, 30, 60, 120] as const;

const DEFAULTS: SecurityPrefs = { autoLockMinutes: 15, clipboardClearSeconds: 30 };
const STORAGE_KEY = "localvault.security";

function load(): SecurityPrefs {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) {
      const p = JSON.parse(raw);
      return {
        autoLockMinutes: Number.isFinite(p.autoLockMinutes) ? p.autoLockMinutes : DEFAULTS.autoLockMinutes,
        clipboardClearSeconds: Number.isFinite(p.clipboardClearSeconds)
          ? p.clipboardClearSeconds
          : DEFAULTS.clipboardClearSeconds,
      };
    }
  } catch {
    // unreadable storage: fall back to defaults
  }
  return { ...DEFAULTS };
}

let prefs: SecurityPrefs = load();
const listeners = new Set<() => void>();

export function getSecurityPrefs(): SecurityPrefs {
  return prefs;
}

export function updateSecurityPrefs(patch: Partial<SecurityPrefs>) {
  prefs = { ...prefs, ...patch };
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(prefs));
  } catch {
    // non-fatal: setting just won't persist
  }
  listeners.forEach((l) => l());
}

export function useSecurityPrefs(): SecurityPrefs {
  return useSyncExternalStore(
    (cb) => {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
    () => prefs
  );
}
