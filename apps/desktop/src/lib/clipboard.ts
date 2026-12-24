import { api } from "./tauri";
import { getSecurityPrefs } from "./security-prefs";

/**
 * All secret copies go through Rust (see src-tauri/src/commands/clipboard.rs):
 * hidden from clipboard-history apps and auto-cleared after the delay set in
 * Settings → Security. Native writes also avoid WebKit's user-gesture limits.
 */
const clearDelay = () => getSecurityPrefs().clipboardClearSeconds || undefined;

/** Copy text the UI already has (export bundles, quick-copy formats, recovery key). */
export function copySecretText(text: string): Promise<void> {
  return api.copyText(text, clearDelay());
}

/** Copy a single variable's value; the plaintext never enters the webview. */
export function copyVariableValue(envId: string, varId: string): Promise<void> {
  return api.copyVariableValue(envId, varId, clearDelay());
}
