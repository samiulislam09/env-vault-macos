import React, { useState } from "react";
import { KeyRound, Copy, Check, AlertTriangle } from "lucide-react";
import { copySecretText } from "../lib/clipboard";

interface RecoveryKeyModalProps {
  recoveryKey: string | null;
  title: string;
  onDone: () => void;
}

/** Shows a newly issued recovery key once; must be acknowledged to close. */
export const RecoveryKeyModal: React.FC<RecoveryKeyModalProps> = ({ recoveryKey, title, onDone }) => {
  const [saved, setSaved] = useState(false);
  const [copied, setCopied] = useState(false);
  if (!recoveryKey) return null;

  const copy = async () => {
    try {
      await copySecretText(recoveryKey);
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch (e) {
      console.error("Failed to copy recovery key:", e);
    }
  };

  return (
    <div className="fixed inset-0 bg-black/70 backdrop-blur-xs flex items-center justify-center p-4 z-50">
      <div className="bg-surface border border-line-strong rounded-xl w-full max-w-md p-6 shadow-2xl">
        <div className="flex items-center gap-2.5 mb-2">
          <KeyRound className="w-5 h-5 text-amber-400" />
          <h3 className="font-semibold text-fg text-base">{title}</h3>
        </div>
        <p className="text-xs text-zinc-400 mb-4">
          This is your new recovery key. Your previous recovery key no longer works. It is shown
          only once — store it somewhere safe, like a password manager or printed copy.
        </p>
        <div className="p-3 bg-sunken border border-line-strong rounded-lg font-mono text-sm text-fg break-all select-text mb-3">
          {recoveryKey}
        </div>
        <button
          type="button"
          onClick={copy}
          className="mb-4 flex items-center gap-1.5 px-3 py-1.5 bg-zinc-800 hover:bg-zinc-700 text-zinc-200 border border-zinc-700 rounded-lg text-xs font-medium transition"
        >
          {copied ? <Check className="w-3.5 h-3.5 text-emerald-400" /> : <Copy className="w-3.5 h-3.5" />}
          <span>{copied ? "Copied" : "Copy"}</span>
        </button>
        <label className="flex items-start gap-2 text-xs text-zinc-300 mb-4 cursor-pointer">
          <input type="checkbox" checked={saved} onChange={(e) => setSaved(e.target.checked)} className="mt-0.5" />
          <span>I've saved this recovery key somewhere safe.</span>
        </label>
        <div className="flex items-center justify-between">
          <span className="flex items-center gap-1.5 text-[11px] text-amber-400">
            <AlertTriangle className="w-3.5 h-3.5" /> Without it, a forgotten password means lost data.
          </span>
          <button
            type="button"
            disabled={!saved}
            onClick={onDone}
            className="px-4 py-2 bg-indigo-600 hover:bg-indigo-500 disabled:opacity-50 text-white rounded-lg text-xs font-medium transition"
          >
            Done
          </button>
        </div>
      </div>
    </div>
  );
};
