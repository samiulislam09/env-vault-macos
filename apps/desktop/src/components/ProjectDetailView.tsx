import React, { useState } from "react";
import { useVaultStore } from "../stores/vault-store";
import { api } from "../lib/tauri";
import {
  Plus,
  Eye,
  EyeOff,
  Copy,
  Check,
  Trash2,
  Edit2,
  FileDown,
  FileUp,
  AlertTriangle,
  Layers,
  FolderGit2,
  ClipboardPaste,
  Search,
  ShieldAlert,
  Share2,
  ChevronDown,
  ChevronRight,
  X,
} from "lucide-react";
import { EditVariableModal } from "./EditVariableModal";
import { SecurityAuditModal } from "./SecurityAuditModal";
import { QuickExportModal } from "./QuickExportModal";
import { DuplicateEnvironmentModal } from "./DuplicateEnvironmentModal";
import { ConfirmModal } from "./ConfirmModal";
import { EditEnvironmentModal } from "./EditEnvironmentModal";
import type { VariableSummary, VarType } from "../lib/types";

interface ProjectDetailViewProps {
  onNewEnvironment: () => void;
  onImport: () => void;
  onExport: () => void;
}

export const ProjectDetailView: React.FC<ProjectDetailViewProps> = ({
  onNewEnvironment,
  onImport,
  onExport,
}) => {
  const projects = useVaultStore((s) => s.projects);
  const activeProjectId = useVaultStore((s) => s.activeProjectId);
  const deleteProject = useVaultStore((s) => s.deleteProject);
  const environments = useVaultStore((s) => s.environments);
  const activeEnvironmentId = useVaultStore((s) => s.activeEnvironmentId);
  const selectEnvironment = useVaultStore((s) => s.selectEnvironment);
  const refreshEnvironments = useVaultStore((s) => s.refreshEnvironments);
  const updateEnvironment = useVaultStore((s) => s.updateEnvironment);
  const variables = useVaultStore((s) => s.variables);
  const refreshVariables = useVaultStore((s) => s.refreshVariables);

  // Variable reveal states (ephemeral in React state, cleared immediately on navigation)
  const [revealedValues, setRevealedValues] = useState<Record<string, string>>({});
  const [copiedKey, setCopiedKey] = useState<string | null>(null);

  // Search & Type Filter
  const [searchQuery, setSearchQuery] = useState("");
  const [typeFilter, setTypeFilter] = useState<string>("all");

  // Sub-Modals
  const [editingVar, setEditingVar] = useState<VariableSummary | null>(null);
  const [isQuickExportOpen, setIsQuickExportOpen] = useState(false);
  const [isAuditOpen, setIsAuditOpen] = useState(false);
  const [isDuplicateEnvOpen, setIsDuplicateEnvOpen] = useState(false);
  const [isEditEnvOpen, setIsEditEnvOpen] = useState(false);

  // Inline environment rename (double-click a tab, or its pencil)
  const [renamingEnvId, setRenamingEnvId] = useState<string | null>(null);
  const [renameDraft, setRenameDraft] = useState("");
  const [renameError, setRenameError] = useState<string | null>(null);
  const [renameSaving, setRenameSaving] = useState(false);

  const startRename = (envId: string, currentName: string) => {
    setRenamingEnvId(envId);
    setRenameDraft(currentName);
    setRenameError(null);
  };

  const cancelRename = () => {
    setRenamingEnvId(null);
    setRenameError(null);
  };

  const commitRename = async () => {
    if (!renamingEnvId || renameSaving) return;
    const env = environments.find((e) => e.id === renamingEnvId);
    const name = renameDraft.trim();
    if (!env) return cancelRename();
    if (name === env.name) return cancelRename();
    if (!name) {
      setRenameError("Name can't be empty");
      return;
    }
    if (environments.some((e) => e.id !== env.id && e.name.trim().toLowerCase() === name.toLowerCase())) {
      setRenameError(`"${name}" already exists`);
      return;
    }
    try {
      setRenameSaving(true);
      await updateEnvironment(env.id, name, env.is_production);
      setRenamingEnvId(null);
      setRenameError(null);
    } catch (err: any) {
      setRenameError(err?.message ?? String(err));
    } finally {
      setRenameSaving(false);
    }
  };
  const [groupByType, setGroupByType] = useState(false);
  const [collapsedTypes, setCollapsedTypes] = useState<Record<string, boolean>>({});

  // Variable form modal
  const [isAddingVar, setIsAddingVar] = useState(false);
  const [addVarMode, setAddVarMode] = useState<"single" | "bulk">("single");
  const [varKey, setVarKey] = useState("");
  const [varValue, setVarValue] = useState("");
  const [varType, setVarType] = useState<VarType>("secret");
  const [varDescription, setVarDescription] = useState("");
  const [formError, setFormError] = useState<string | null>(null);

  // Bulk .env import
  const [bulkContent, setBulkContent] = useState("");
  const [bulkStrategy, setBulkStrategy] = useState<"overwrite" | "skip">("overwrite");
  const [bulkLoading, setBulkLoading] = useState(false);

  // In-app confirmation dialog state
  const [confirmConfig, setConfirmConfig] = useState<{
    isOpen: boolean;
    title: string;
    message: string;
    confirmLabel: string;
    onConfirm: () => Promise<void>;
  }>({
    isOpen: false,
    title: "",
    message: "",
    confirmLabel: "Delete",
    onConfirm: async () => {},
  });
  const [isDeletingLoading, setIsDeletingLoading] = useState(false);

  const activeProject = projects.find((p) => p.id === activeProjectId);
  const activeEnv = environments.find((e) => e.id === activeEnvironmentId);

  const handleDeleteEnvironment = () => {
    if (!activeEnvironmentId || !activeProjectId || !activeEnv) return;
    setConfirmConfig({
      isOpen: true,
      title: "Delete Environment",
      message: `Are you sure you want to delete environment "${activeEnv.name}" and all its encrypted secrets?`,
      confirmLabel: "Delete Environment",
      onConfirm: async () => {
        await api.deleteEnvironment(activeEnvironmentId);
        await refreshEnvironments(activeProjectId);
      },
    });
  };

  const handleDeleteCurrentProject = () => {
    if (!activeProject || !activeProjectId) return;
    setConfirmConfig({
      isOpen: true,
      title: "Delete Project",
      message: `Are you sure you want to permanently delete project "${activeProject.name}" and all its encrypted environments? This action cannot be undone.`,
      confirmLabel: "Delete Project",
      onConfirm: async () => {
        await deleteProject(activeProjectId);
      },
    });
  };

  const filteredVariables = variables.filter((v) => {
    const matchesSearch =
      v.key.toLowerCase().includes(searchQuery.toLowerCase()) ||
      (v.description && v.description.toLowerCase().includes(searchQuery.toLowerCase())) ||
      v.tags.some((t) => t.toLowerCase().includes(searchQuery.toLowerCase()));

    const matchesType = typeFilter === "all" || v.var_type === typeFilter;

    return matchesSearch && matchesType;
  });

  const handleToggleReveal = async (varId: string) => {
    if (!activeEnvironmentId) return;

    if (revealedValues[varId]) {
      const next = { ...revealedValues };
      delete next[varId];
      setRevealedValues(next);
    } else {
      try {
        const val = await api.revealVariableValue(activeEnvironmentId, varId);
        setRevealedValues((prev) => ({ ...prev, [varId]: val }));
      } catch (e: any) {
        console.error("Failed to reveal secret:", e);
      }
    }
  };

  const handleCopyValue = async (varId: string, fallbackValue?: string) => {
    if (!activeEnvironmentId) return;
    try {
      let textToCopy = revealedValues[varId] || fallbackValue;
      if (!textToCopy) {
        textToCopy = await api.revealVariableValue(activeEnvironmentId, varId);
      }
      await navigator.clipboard.writeText(textToCopy);
      setCopiedKey(varId);
      setTimeout(() => setCopiedKey(null), 2000);
    } catch (e) {
      console.error("Failed to copy:", e);
    }
  };

  const handleCreateVariable = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!activeEnvironmentId) return;
    setFormError(null);

    try {
      await api.createVariable({
        envId: activeEnvironmentId,
        key: varKey.trim(),
        value: varValue,
        varType,
        description: varDescription.trim() || undefined,
        tags: [],
      });

      setIsAddingVar(false);
      setVarKey("");
      setVarValue("");
      setVarDescription("");
      await refreshVariables(activeEnvironmentId);
    } catch (err: any) {
      setFormError(err.toString());
    }
  };

  const detectedBulkCount = bulkContent
    .split("\n")
    .map((l) => l.trim())
    .filter((l) => l && !l.startsWith("#") && l.includes("=")).length;

  const handleBulkImport = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!activeEnvironmentId) {
      setFormError("No environment selected. Please select an environment first.");
      return;
    }
    if (!bulkContent.trim()) {
      setFormError("Please enter or paste at least one environment variable (e.g. KEY=VALUE).");
      return;
    }
    setFormError(null);

    try {
      setBulkLoading(true);
      const count = await api.executeImport(
        activeEnvironmentId,
        bulkContent,
        "dotenv",
        bulkStrategy || "overwrite"
      );
      if (count === 0) {
        setFormError(
          "No valid variables were found. Ensure each line follows KEY=VALUE format (e.g. PORT=3000)."
        );
        return;
      }
      setIsAddingVar(false);
      setBulkContent("");
      await refreshVariables(activeEnvironmentId);
    } catch (err: any) {
      setFormError(err.toString());
    } finally {
      setBulkLoading(false);
    }
  };

  const handleDeleteVariable = (varId: string, varKey: string) => {
    if (!activeEnvironmentId) return;
    setConfirmConfig({
      isOpen: true,
      title: "Delete Variable",
      message: `Are you sure you want to delete the variable "${varKey}"?`,
      confirmLabel: "Delete Variable",
      onConfirm: async () => {
        await api.deleteVariable(activeEnvironmentId, varId);
        await refreshVariables(activeEnvironmentId);
      },
    });
  };

  const renderVariableRow = (v: VariableSummary) => {
    const isRevealed = !!revealedValues[v.id];
    const displayedVal = isRevealed ? revealedValues[v.id] : "••••••••••••";

    return (
      <tr
        key={v.id}
        className="hover:bg-zinc-800/20 transition group"
      >
        <td className="py-3 px-4 font-mono font-medium text-fg">
          {v.key}
        </td>
        <td className="py-3 px-4 font-mono text-zinc-300">
          <span className={isRevealed ? "text-indigo-300" : "text-zinc-500"}>
            {displayedVal}
          </span>
        </td>
        <td className="py-3 px-4">
          <span className="px-2 py-0.5 rounded-full text-[10px] bg-zinc-800 text-zinc-300 uppercase font-medium">
            {v.var_type}
          </span>
        </td>
        <td className="py-3 px-4 text-zinc-500 truncate max-w-xs">
          {v.description || "—"}
        </td>
        <td className="py-3 px-4 text-right">
          <div className="flex items-center justify-end gap-1">
            <button
              type="button"
              onClick={() => handleToggleReveal(v.id)}
              className="p-1.5 hover:bg-zinc-800 text-zinc-400 hover:text-fg rounded transition cursor-pointer"
              title={isRevealed ? "Hide Value" : "Reveal Value"}
            >
              {isRevealed ? (
                <EyeOff className="w-3.5 h-3.5 text-indigo-400" />
              ) : (
                <Eye className="w-3.5 h-3.5" />
              )}
            </button>

            <button
              type="button"
              onClick={() => handleCopyValue(v.id)}
              className="p-1.5 hover:bg-zinc-800 text-zinc-400 hover:text-fg rounded transition cursor-pointer"
              title="Copy Value"
            >
              {copiedKey === v.id ? (
                <Check className="w-3.5 h-3.5 text-emerald-400" />
              ) : (
                <Copy className="w-3.5 h-3.5" />
              )}
            </button>

            <button
              type="button"
              onClick={() => setEditingVar(v)}
              className="p-1.5 hover:bg-zinc-800 text-zinc-400 hover:text-fg rounded transition cursor-pointer"
              title="Edit Variable"
            >
              <Edit2 className="w-3.5 h-3.5" />
            </button>

            <button
              type="button"
              onClick={() => handleDeleteVariable(v.id, v.key)}
              className="p-1.5 hover:bg-rose-950/40 text-zinc-400 hover:text-rose-400 rounded transition cursor-pointer"
              title="Delete Variable"
            >
              <Trash2 className="w-3.5 h-3.5" />
            </button>
          </div>
        </td>
      </tr>
    );
  };

  if (!activeProject) {
    return (
      <div className="flex-1 flex items-center justify-center p-8 text-zinc-500">
        No project selected
      </div>
    );
  }

  return (
    <div className="flex-1 flex flex-col h-screen overflow-hidden">
      {/* Project Header
          Responsive to its own width (container query), not the window:
          - >= @5xl (1024px): every button shows its label
          - @3xl-@5xl: secondary actions collapse to icons, primary keep labels
          - < @3xl: icons only, except the main "Add" action
          Labels never wrap; the project name truncates instead. */}
      <div className="@container h-14 px-6 border-b border-line shrink-0 bg-sunken">
        <div className="h-full flex items-center justify-between gap-4">
          <div className="flex items-center gap-3 min-w-0 flex-1">
            <FolderGit2 className="w-5 h-5 text-indigo-400 shrink-0" />
            <h1
              className="font-semibold text-fg text-sm truncate min-w-0"
              title={activeProject.name}
            >
              {activeProject.name}
            </h1>
            {activeProject.description && (
              <span
                className="hidden @6xl:block text-xs text-zinc-500 truncate min-w-0 shrink-[1000]"
                title={activeProject.description}
              >
                — {activeProject.description}
              </span>
            )}
          </div>

          <div className="flex items-center gap-2 shrink-0 whitespace-nowrap">
            <button
              type="button"
              onClick={() => setIsAuditOpen(true)}
              className="h-8 flex items-center gap-1.5 px-2.5 @5xl:px-3 bg-amber-500/10 hover:bg-amber-500/20 text-amber-300 border border-amber-500/20 rounded-lg text-xs font-medium transition"
              title="Audit: scan secrets for security risks & weak defaults"
              aria-label="Audit"
            >
              <ShieldAlert className="w-3.5 h-3.5 text-amber-400 shrink-0" />
              <span className="hidden @5xl:inline">Audit</span>
            </button>

            <button
              type="button"
              onClick={() => setIsQuickExportOpen(true)}
              className="h-8 flex items-center gap-1.5 px-2.5 @5xl:px-3 bg-cyan-500/10 hover:bg-cyan-500/20 text-cyan-300 border border-cyan-500/20 rounded-lg text-xs font-medium transition"
              title="Quick Copy: Docker -e, Shell export, JSON or .env"
              aria-label="Quick Copy"
            >
              <Share2 className="w-3.5 h-3.5 text-cyan-400 shrink-0" />
              <span className="hidden @5xl:inline">Quick Copy</span>
            </button>

            <button
              type="button"
              onClick={onImport}
              className="h-8 flex items-center gap-1.5 px-2.5 @5xl:px-3 bg-zinc-800/80 hover:bg-zinc-700 text-zinc-300 border border-transparent rounded-lg text-xs font-medium transition"
              title="Import variables from a file"
              aria-label="Import"
            >
              <FileDown className="w-3.5 h-3.5 shrink-0" />
              <span className="hidden @5xl:inline">Import</span>
            </button>

            <button
              type="button"
              onClick={onExport}
              className="h-8 flex items-center gap-1.5 px-2.5 @5xl:px-3 bg-zinc-800/80 hover:bg-zinc-700 text-zinc-300 border border-transparent rounded-lg text-xs font-medium transition"
              title="Export this environment to a file"
              aria-label="Export"
            >
              <FileUp className="w-3.5 h-3.5 shrink-0" />
              <span className="hidden @5xl:inline">Export</span>
            </button>

            <div className="w-px h-5 bg-line-strong mx-0.5" aria-hidden="true" />

            <button
              type="button"
              onClick={() => {
                setAddVarMode("bulk");
                setFormError(null);
                setIsAddingVar(true);
              }}
              className="h-8 flex items-center gap-1.5 px-2.5 @3xl:px-3 bg-zinc-800 hover:bg-zinc-700 text-zinc-200 border border-zinc-700 rounded-lg text-xs font-medium transition"
              title="Paste a full .env file"
              aria-label="Paste .env"
            >
              <ClipboardPaste className="w-3.5 h-3.5 text-indigo-400 shrink-0" />
              <span className="hidden @3xl:inline">Paste .env</span>
            </button>

            <button
              type="button"
              onClick={() => {
                setAddVarMode("single");
                setFormError(null);
                setIsAddingVar(true);
              }}
              className="h-8 flex items-center gap-1.5 px-3 bg-indigo-600 hover:bg-indigo-500 text-white border border-transparent rounded-lg text-xs font-medium transition shadow-md shadow-indigo-600/20"
              title="Add a single variable"
            >
              <Plus className="w-3.5 h-3.5 shrink-0" />
              <span className="@3xl:hidden">Add</span>
              <span className="hidden @3xl:inline">Add Single</span>
            </button>

            <button
              type="button"
              onClick={handleDeleteCurrentProject}
              className="h-8 flex items-center gap-1.5 px-2.5 bg-rose-500/10 hover:bg-rose-500/20 text-rose-300 border border-rose-500/20 rounded-lg text-xs font-medium transition"
              title="Permanently delete this project"
              aria-label="Delete Project"
            >
              <Trash2 className="w-3.5 h-3.5 text-rose-400 shrink-0" />
              <span className="hidden @5xl:inline">Delete Project</span>
            </button>
          </div>
        </div>
      </div>

      {/* Environment Selector Tabs */}
      <div className="h-11 px-6 border-b border-line flex items-center justify-between bg-panel shrink-0">
        <div className="flex items-center gap-1.5 overflow-x-auto no-scrollbar">
          {environments.map((env) => {
            const isSelected = activeEnvironmentId === env.id;
            const dot = (
              <div
                className={`w-2 h-2 rounded-full shrink-0 ${
                  env.is_production ? "bg-rose-500" : "bg-emerald-400"
                }`}
              />
            );

            if (renamingEnvId === env.id) {
              return (
                <div key={env.id} className="shrink-0">
                  <div
                    className={`flex items-center gap-2 pl-3 pr-1 py-0.5 rounded-md bg-zinc-800 border ${
                      renameError ? "border-rose-500/60" : "border-indigo-500/60"
                    }`}
                  >
                    {dot}
                    <input
                      autoFocus
                      value={renameDraft}
                      maxLength={64}
                      disabled={renameSaving}
                      onChange={(e) => {
                        setRenameDraft(e.target.value);
                        setRenameError(null);
                      }}
                      onFocus={(e) => e.target.select()}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") {
                          e.preventDefault();
                          commitRename();
                        } else if (e.key === "Escape") {
                          e.preventDefault();
                          e.stopPropagation();
                          cancelRename();
                        }
                      }}
                      onBlur={() => {
                        // Save on click-away, but keep the field open if it's invalid.
                        if (!renameError) commitRename();
                      }}
                      aria-label="Environment name"
                      className="bg-transparent text-xs font-medium text-fg outline-none"
                      style={{ width: `${Math.min(Math.max(renameDraft.length, 4), 32) + 1}ch` }}
                    />
                    <button
                      type="button"
                      onMouseDown={(e) => e.preventDefault()}
                      onClick={commitRename}
                      disabled={renameSaving}
                      className="p-0.5 rounded text-emerald-400 hover:bg-zinc-700"
                      title="Save (Enter)"
                      aria-label="Save name"
                    >
                      <Check className="w-3.5 h-3.5" />
                    </button>
                    <button
                      type="button"
                      onMouseDown={(e) => e.preventDefault()}
                      onClick={cancelRename}
                      className="p-0.5 rounded text-zinc-400 hover:bg-zinc-700"
                      title="Cancel (Esc)"
                      aria-label="Cancel rename"
                    >
                      <X className="w-3.5 h-3.5" />
                    </button>
                    {renameError && (
                      <span role="alert" className="pl-1 pr-1.5 text-[11px] text-rose-400 whitespace-nowrap">
                        {renameError}
                      </span>
                    )}
                  </div>
                </div>
              );
            }

            return (
              <div
                key={env.id}
                className={`group flex items-center rounded-md transition shrink-0 ${
                  isSelected
                    ? "bg-zinc-800 text-fg shadow-sm"
                    : "text-zinc-400 hover:text-fg hover:bg-zinc-800/40"
                }`}
              >
                <button
                  type="button"
                  onClick={() => selectEnvironment(env.id)}
                  onDoubleClick={() => startRename(env.id, env.name)}
                  className="flex items-center gap-2 pl-3 pr-1 py-1 text-xs font-medium"
                  title="Double-click to rename"
                >
                  {dot}
                  <span>{env.name}</span>
                  {env.is_production && (
                    <span className="text-[9px] px-1 bg-rose-500/20 text-rose-300 rounded font-semibold uppercase">
                      Prod
                    </span>
                  )}
                </button>
                <button
                  type="button"
                  onClick={() => startRename(env.id, env.name)}
                  className={`mr-1 p-1 rounded text-zinc-500 hover:text-fg hover:bg-zinc-700/60 transition ${
                    isSelected ? "opacity-60" : "opacity-0 group-hover:opacity-60"
                  } hover:opacity-100! focus-visible:opacity-100`}
                  title={`Rename "${env.name}"`}
                  aria-label={`Rename ${env.name}`}
                >
                  <Edit2 className="w-3 h-3" />
                </button>
              </div>
            );
          })}

          <button
            type="button"
            onClick={onNewEnvironment}
            className="flex items-center gap-1 px-2.5 py-1 text-zinc-500 hover:text-indigo-400 hover:bg-zinc-800/40 rounded-md text-xs transition shrink-0"
            title="Create Environment"
          >
            <Plus className="w-3.5 h-3.5" />
            <span>Add Env</span>
          </button>
        </div>

        {/* Environment Quick Actions */}
        <div className="flex items-center gap-2 shrink-0">
          {activeEnv && (
            <button
              type="button"
              onClick={() => setIsEditEnvOpen(true)}
              className="flex items-center gap-1.5 text-zinc-400 hover:text-fg hover:bg-zinc-800/60 px-2.5 py-1 rounded-md text-xs transition border border-transparent hover:border-zinc-700 cursor-pointer"
              title="Rename or Edit Environment"
            >
              <Edit2 className="w-3.5 h-3.5 text-amber-400" />
              <span>Edit Env</span>
            </button>
          )}
          <button
            type="button"
            onClick={() => setIsDuplicateEnvOpen(true)}
            className="flex items-center gap-1.5 text-zinc-400 hover:text-fg hover:bg-zinc-800/60 px-2.5 py-1 rounded-md text-xs transition border border-transparent hover:border-zinc-700 cursor-pointer"
            title="Duplicate / Clone this Environment"
          >
            <Copy className="w-3.5 h-3.5 text-indigo-400" />
            <span>Clone Env</span>
          </button>
          {environments.length > 1 && (
            <button
              type="button"
              onClick={handleDeleteEnvironment}
              className="p-1 text-zinc-500 hover:text-rose-400 hover:bg-rose-950/30 rounded transition"
              title="Delete this Environment"
            >
              <Trash2 className="w-3.5 h-3.5" />
            </button>
          )}
        </div>
      </div>

      {/* Production Warning Banner */}
      {activeEnv?.is_production && (
        <div className="px-6 py-2 bg-rose-950/30 border-b border-rose-900/30 flex items-center gap-2 text-rose-300 text-xs shrink-0">
          <AlertTriangle className="w-3.5 h-3.5 text-rose-400 shrink-0" />
          <span>
            <strong>Production Environment:</strong> Changes are sensitive and directly affect live deployment secrets.
          </span>
        </div>
      )}

      {/* Variables Table */}
      <div className="flex-1 overflow-y-auto p-6">
        {/* Search & Filter Bar */}
        <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 mb-4">
          <div className="relative flex-1 max-w-sm">
            <Search className="w-3.5 h-3.5 text-zinc-500 absolute left-3 top-1/2 -translate-y-1/2" />
            <input
              type="text"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder="Search variables (key, type, tag)..."
              className="w-full bg-surface border border-line-strong rounded-lg pl-8 pr-3 py-1.5 text-xs text-fg placeholder-zinc-500 focus:outline-none focus:border-indigo-500 transition"
            />
          </div>

          <div className="flex items-center gap-1.5 overflow-x-auto no-scrollbar">
            {["all", "secret", "public", "configuration", "url"].map((t) => (
              <button
                key={t}
                type="button"
                onClick={() => setTypeFilter(t)}
                className={`px-2.5 py-1 rounded-md text-[11px] font-medium transition uppercase tracking-wider ${
                  typeFilter === t
                    ? "bg-indigo-600/20 text-indigo-300 border border-indigo-500/30"
                    : "text-zinc-500 hover:text-zinc-300 hover:bg-zinc-800/40"
                }`}
              >
                {t}
              </button>
            ))}
            <span className="text-[11px] text-zinc-500 ml-2 font-mono shrink-0">
              {filteredVariables.length} of {variables.length}
            </span>

            <button
              type="button"
              onClick={() => setGroupByType(!groupByType)}
              className={`px-2.5 py-1 rounded-md text-[11px] font-medium transition flex items-center gap-1.5 cursor-pointer shrink-0 ${
                groupByType
                  ? "bg-indigo-600 text-white shadow-xs"
                  : "text-zinc-400 hover:text-fg bg-zinc-800/60 hover:bg-zinc-800"
              }`}
              title="Toggle collapsible items grouped by type"
            >
              <span>{groupByType ? "Grouped (Collapsible)" : "Group by Type"}</span>
            </button>
          </div>
        </div>

        <div className="bg-surface border border-line rounded-xl overflow-hidden shadow-sm">
          <table className="w-full text-left border-collapse text-xs">
            <thead>
              <tr className="border-b border-line bg-sunken/60 text-zinc-400 font-medium uppercase tracking-wider text-[10px]">
                <th className="py-3 px-4">Key</th>
                <th className="py-3 px-4">Value</th>
                <th className="py-3 px-4">Type</th>
                <th className="py-3 px-4">Description</th>
                <th className="py-3 px-4 text-right">Actions</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-line">
              {groupByType ? (
                (["secret", "configuration", "public", "url"] as VarType[]).map((type) => {
                  const items = filteredVariables.filter((v) => v.var_type === type);
                  if (items.length === 0) return null;
                  const isCollapsed = !!collapsedTypes[type];

                  return (
                    <React.Fragment key={type}>
                      <tr
                        onClick={() =>
                          setCollapsedTypes((prev) => ({
                            ...prev,
                            [type]: !prev[type],
                          }))
                        }
                        className="bg-row hover:bg-raised cursor-pointer transition select-none"
                      >
                        <td colSpan={5} className="py-2.5 px-4 border-b border-line">
                          <div className="flex items-center gap-2">
                            {isCollapsed ? (
                              <ChevronRight className="w-3.5 h-3.5 text-zinc-400" />
                            ) : (
                              <ChevronDown className="w-3.5 h-3.5 text-indigo-400" />
                            )}
                            <span className="font-semibold uppercase tracking-wider text-[11px] text-zinc-200">
                              {type}
                            </span>
                            <span className="text-[10px] text-zinc-500 font-mono">
                              ({items.length} {items.length === 1 ? "item" : "items"})
                            </span>
                          </div>
                        </td>
                      </tr>
                      {!isCollapsed && items.map((v) => renderVariableRow(v))}
                    </React.Fragment>
                  );
                })
              ) : (
                filteredVariables.map((v) => renderVariableRow(v))
              )}

              {filteredVariables.length === 0 && (
                <tr>
                  <td colSpan={5} className="py-14 text-center">
                    <div className="max-w-xs mx-auto space-y-3">
                      <p className="text-zinc-400 text-xs">
                        {variables.length === 0
                          ? "No variables in this environment yet."
                          : "No variables match your search filter."}
                      </p>
                      {variables.length === 0 && (
                        <div className="flex items-center justify-center gap-2">
                          <button
                            type="button"
                            onClick={() => {
                              setAddVarMode("single");
                              setFormError(null);
                              setIsAddingVar(true);
                            }}
                            className="px-3 py-1.5 bg-zinc-800 hover:bg-zinc-700 text-zinc-300 rounded-lg text-xs font-medium transition"
                          >
                            + Add Single
                          </button>
                          <button
                            type="button"
                            onClick={() => {
                              setAddVarMode("bulk");
                              setFormError(null);
                              setIsAddingVar(true);
                            }}
                            className="flex items-center gap-1.5 px-3 py-1.5 bg-indigo-600 hover:bg-indigo-500 text-white rounded-lg text-xs font-medium transition shadow-md shadow-indigo-600/20"
                          >
                            <ClipboardPaste className="w-3.5 h-3.5" />
                            <span>Paste Full .env</span>
                          </button>
                        </div>
                      )}
                    </div>
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>
      </div>

      {/* Add Variable Modal (Single or Bulk) */}
      {isAddingVar && (
        <div className="fixed inset-0 bg-black/60 backdrop-blur-xs flex items-center justify-center p-4 z-50">
          <div className="bg-surface border border-line rounded-xl w-full max-w-lg p-6 shadow-2xl">
            {/* Mode Switcher Tabs */}
            <div className="flex items-center gap-4 border-b border-line-strong pb-3 mb-4">
              <button
                type="button"
                onClick={() => {
                  setAddVarMode("single");
                  setFormError(null);
                }}
                className={`text-xs font-semibold pb-1 border-b-2 transition -mb-[13px] ${
                  addVarMode === "single"
                    ? "border-indigo-500 text-fg"
                    : "border-transparent text-zinc-400 hover:text-zinc-200"
                }`}
              >
                Single Property
              </button>
              <button
                type="button"
                onClick={() => {
                  setAddVarMode("bulk");
                  setFormError(null);
                }}
                className={`text-xs font-semibold pb-1 border-b-2 transition -mb-[13px] flex items-center gap-1.5 ${
                  addVarMode === "bulk"
                    ? "border-indigo-500 text-fg"
                    : "border-transparent text-zinc-400 hover:text-zinc-200"
                }`}
              >
                <ClipboardPaste className="w-3.5 h-3.5 text-indigo-400" />
                <span>Paste Full .env</span>
              </button>
            </div>

            {formError && (
              <div className="p-2.5 bg-rose-500/10 border border-rose-500/20 rounded-lg text-rose-300 text-xs mb-4">
                {formError}
              </div>
            )}

            {addVarMode === "single" ? (
              <form onSubmit={handleCreateVariable} className="space-y-4">
                <div>
                  <label className="block text-xs font-medium text-zinc-300 mb-1">Key Name</label>
                  <input
                    type="text"
                    required
                    autoFocus
                    placeholder="DATABASE_URL"
                    value={varKey}
                    onChange={(e) => setVarKey(e.target.value)}
                    className="w-full bg-app border border-line-strong rounded-lg px-3 py-2 text-sm text-fg font-mono placeholder-zinc-500 focus:outline-none focus:border-indigo-500 transition"
                  />
                </div>

                <div>
                  <label className="block text-xs font-medium text-zinc-300 mb-1">Secret Value</label>
                  <textarea
                    required
                    rows={3}
                    placeholder="postgres://user:pass@localhost:5432/db"
                    value={varValue}
                    onChange={(e) => setVarValue(e.target.value)}
                    className="w-full bg-app border border-line-strong rounded-lg px-3 py-2 text-sm text-fg font-mono placeholder-zinc-500 focus:outline-none focus:border-indigo-500 transition"
                  />
                </div>

                <div className="grid grid-cols-2 gap-3">
                  <div>
                    <label className="block text-xs font-medium text-zinc-300 mb-1">Type</label>
                    <select
                      value={varType}
                      onChange={(e) => setVarType(e.target.value as VarType)}
                      className="w-full bg-app border border-line-strong rounded-lg px-3 py-2 text-xs text-fg focus:outline-none focus:border-indigo-500 transition"
                    >
                      <option value="secret">Secret</option>
                      <option value="public">Public</option>
                      <option value="configuration">Configuration</option>
                      <option value="number">Number</option>
                      <option value="boolean">Boolean</option>
                      <option value="url">URL</option>
                      <option value="json">JSON</option>
                    </select>
                  </div>

                  <div>
                    <label className="block text-xs font-medium text-zinc-300 mb-1">Description (Optional)</label>
                    <input
                      type="text"
                      placeholder="Database connection string"
                      value={varDescription}
                      onChange={(e) => setVarDescription(e.target.value)}
                      className="w-full bg-app border border-line-strong rounded-lg px-3 py-2 text-xs text-fg placeholder-zinc-500 focus:outline-none focus:border-indigo-500 transition"
                    />
                  </div>
                </div>

                <div className="flex items-center justify-end gap-2 pt-2">
                  <button
                    type="button"
                    onClick={() => setIsAddingVar(false)}
                    className="px-3 py-2 text-zinc-400 hover:text-fg text-xs font-medium transition"
                  >
                    Cancel
                  </button>
                  <button
                    type="submit"
                    className="px-4 py-2 bg-indigo-600 hover:bg-indigo-500 text-white rounded-lg text-xs font-medium transition shadow-md shadow-indigo-600/20"
                  >
                    Save Variable
                  </button>
                </div>
              </form>
            ) : (
              <form onSubmit={handleBulkImport} className="space-y-4">
                <div>
                  <div className="flex items-center justify-between mb-1.5">
                    <label className="text-xs font-medium text-zinc-300">
                      Paste .env Content
                    </label>
                    <span className="text-[11px] text-zinc-400 font-mono">
                      {detectedBulkCount} {detectedBulkCount === 1 ? "variable" : "variables"} detected
                    </span>
                  </div>
                  <textarea
                    rows={9}
                    autoFocus
                    value={bulkContent}
                    onChange={(e) => setBulkContent(e.target.value)}
                    placeholder={`PORT=3000\nDATABASE_URL=postgres://user:secret@localhost:5432/db\nAPI_KEY=sk_live_123456789\nNEXT_PUBLIC_APP_NAME="LocalVault"`}
                    className="w-full bg-app border border-line-strong rounded-lg p-3 text-xs font-mono text-fg placeholder-zinc-600 focus:outline-none focus:border-indigo-500 transition leading-relaxed"
                  />
                  <p className="text-[11px] text-zinc-500 mt-1">
                    Supports multiline variables, double/single quotes, escapes, and comments (#).
                  </p>
                </div>

                <div className="flex items-center justify-between text-xs text-zinc-400 bg-sunken p-2.5 rounded-lg border border-line-strong">
                  <span>If variable already exists:</span>
                  <div className="flex items-center gap-3">
                    <label className="flex items-center gap-1.5 cursor-pointer text-zinc-300">
                      <input
                        type="radio"
                        name="bulkStrategy"
                        value="overwrite"
                        checked={bulkStrategy === "overwrite"}
                        onChange={() => setBulkStrategy("overwrite")}
                        className="text-indigo-600"
                      />
                      <span>Overwrite</span>
                    </label>
                    <label className="flex items-center gap-1.5 cursor-pointer text-zinc-300">
                      <input
                        type="radio"
                        name="bulkStrategy"
                        value="skip"
                        checked={bulkStrategy === "skip"}
                        onChange={() => setBulkStrategy("skip")}
                        className="text-indigo-600"
                      />
                      <span>Keep existing</span>
                    </label>
                  </div>
                </div>

                <div className="flex items-center justify-end gap-2 pt-2">
                  <button
                    type="button"
                    onClick={() => setIsAddingVar(false)}
                    className="px-3 py-2 text-zinc-400 hover:text-fg text-xs font-medium transition"
                  >
                    Cancel
                  </button>
                  <button
                    type="submit"
                    disabled={bulkLoading || detectedBulkCount === 0}
                    className="px-4 py-2 bg-indigo-600 hover:bg-indigo-500 disabled:opacity-50 text-white rounded-lg text-xs font-medium transition shadow-md shadow-indigo-600/20"
                  >
                    {bulkLoading
                      ? "Saving..."
                      : `Add ${detectedBulkCount > 0 ? detectedBulkCount : ""} Variables`}
                  </button>
                </div>
              </form>
            )}
          </div>
        </div>
      )}

      {/* Edit Variable Modal */}
      <EditVariableModal
        variable={editingVar}
        isOpen={!!editingVar}
        onClose={() => setEditingVar(null)}
      />

      {/* Security Health & Leak Audit Modal */}
      <SecurityAuditModal
        isOpen={isAuditOpen}
        onClose={() => setIsAuditOpen(false)}
      />

      {/* Quick Export Formats Modal */}
      <QuickExportModal
        isOpen={isQuickExportOpen}
        onClose={() => setIsQuickExportOpen(false)}
      />

      {/* Edit Environment Modal */}
      <EditEnvironmentModal
        isOpen={isEditEnvOpen}
        onClose={() => setIsEditEnvOpen(false)}
        environment={activeEnv || null}
      />

      {/* Duplicate Environment Modal */}
      <DuplicateEnvironmentModal
        isOpen={isDuplicateEnvOpen}
        onClose={() => setIsDuplicateEnvOpen(false)}
      />

      {/* In-App Confirmation Modal */}
      <ConfirmModal
        isOpen={confirmConfig.isOpen}
        title={confirmConfig.title}
        message={confirmConfig.message}
        confirmLabel={confirmConfig.confirmLabel}
        isLoading={isDeletingLoading}
        onConfirm={async () => {
          try {
            setIsDeletingLoading(true);
            await confirmConfig.onConfirm();
            setConfirmConfig((prev) => ({ ...prev, isOpen: false }));
          } catch (err: any) {
            alert("Action failed: " + err.toString());
          } finally {
            setIsDeletingLoading(false);
          }
        }}
        onClose={() => setConfirmConfig((prev) => ({ ...prev, isOpen: false }))}
      />
    </div>
  );
};
