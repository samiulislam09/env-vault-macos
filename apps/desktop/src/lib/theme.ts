import { useSyncExternalStore } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";

export type ThemePreference = "system" | "light" | "dark";
export type ResolvedTheme = "light" | "dark";

// Per-device UI preference. Keep in sync with public/theme-init.js.
const STORAGE_KEY = "localvault.theme";
/** Theme used until the user picks one. Keep in sync with public/theme-init.js. */
export const DEFAULT_PREFERENCE: ThemePreference = "light";
const media = () => window.matchMedia?.("(prefers-color-scheme: light)");

function readPreference(): ThemePreference {
  try {
    const v = localStorage.getItem(STORAGE_KEY);
    if (v === "light" || v === "dark" || v === "system") return v;
  } catch {
    // storage unavailable: use the default
  }
  return DEFAULT_PREFERENCE;
}

let preference: ThemePreference = readPreference();
const listeners = new Set<() => void>();

function resolve(pref: ThemePreference): ResolvedTheme {
  if (pref === "system") return media()?.matches ? "light" : "dark";
  return pref;
}

function apply() {
  document.documentElement.dataset.theme = resolve(preference);
  // Match the native title bar / window chrome. `null` follows the OS.
  getCurrentWindow()
    .setTheme(preference === "system" ? null : preference)
    .catch(() => {
      // Not running inside Tauri (e.g. plain `vite` preview): ignore.
    });
  listeners.forEach((l) => l());
}

export function setThemePreference(pref: ThemePreference) {
  preference = pref;
  try {
    localStorage.setItem(STORAGE_KEY, pref);
  } catch {
    // non-fatal: theme just won't persist
  }
  apply();
}

/** Flip between light and dark (leaves "system" mode). */
export function toggleTheme() {
  setThemePreference(resolve(preference) === "dark" ? "light" : "dark");
}

/** Call once at startup. */
export function initTheme() {
  apply();
  media()?.addEventListener("change", () => {
    if (preference === "system") apply();
  });
}

function subscribe(cb: () => void) {
  listeners.add(cb);
  return () => listeners.delete(cb);
}

// Snapshot includes the resolved theme so "system" mode re-renders on OS changes.
const snapshot = () => `${preference}:${resolve(preference)}`;

export function useTheme() {
  const [pref, resolved] = useSyncExternalStore(subscribe, snapshot).split(":") as [
    ThemePreference,
    ResolvedTheme,
  ];
  return { preference: pref, resolved, setPreference: setThemePreference, toggle: toggleTheme };
}
