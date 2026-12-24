/**
 * Copy text that is still being generated asynchronously.
 *
 * WebKit (the macOS Tauri webview) only allows clipboard writes while the
 * click's user activation is live. Awaiting slow work first and *then*
 * calling `navigator.clipboard.writeText` fails with NotAllowedError.
 * Handing a Promise to `ClipboardItem` synchronously inside the click
 * handler keeps the activation, and the browser waits for the text.
 *
 * Call this synchronously from the click handler (before any `await`).
 */
export async function copyAsyncText(textPromise: Promise<string>): Promise<void> {
  if (typeof ClipboardItem !== "undefined" && navigator.clipboard?.write) {
    const blobPromise = textPromise.then((t) => new Blob([t], { type: "text/plain" }));
    try {
      await navigator.clipboard.write([new ClipboardItem({ "text/plain": blobPromise })]);
      return;
    } catch (err) {
      // If generating the text itself failed, surface that error.
      await textPromise;
      // Otherwise fall through to writeText (works in Chromium-based webviews).
      console.warn("ClipboardItem write failed, retrying with writeText:", err);
    }
  }
  await navigator.clipboard.writeText(await textPromise);
}
