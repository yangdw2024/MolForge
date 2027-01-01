import React, { useEffect, useMemo, useRef, useState } from "react";
import { molApi, type HostFunctionSpec } from "../../services/api";
import {
  CODE_MODE_HISTORY_LIMIT,
  buildExportSdfSubsetScript,
  buildLoadSdfRecordScript,
  buildParameterizedCall,
  extractTableModel,
  filterHistoryEntries,
  filterTableRows,
  formatTableCell,
  isMultilineParam,
  loadPersistedHistory,
  multilineParamFileAccept,
  parseHistoryPack,
  resolveFunctionParams,
  savePersistedHistory,
  serializeHistoryPack,
  serializeTableCsv,
  serializeTableJsonl,
  sortTableRows,
  validateMultilineParamFile,
  type CodeModeHistoryEntry,
  type CodeModeHistoryStatusFilter,
  type TableSortDirection,
} from "./codeModeCatalog";

export interface CodeModeRecipe {
  id: string;
  label: string;
  script: string;
}

export const CODE_MODE_RECIPES: CodeModeRecipe[] = [
  {
    id: "audit",
    label: "Formula & Ring Audit",
    script: `#{
  name: mol_name(),
  formula: formula(),
  mw: molecular_weight(),
  atoms: atom_count(),
  bonds: bond_count(),
  rings: ring_count(),
  spin: spin_state()
}`,
  },
  {
    id: "declash",
    label: "2D Declash + Lint",
    script: `let d = declash_2d(3);
let report = lint();
#{ declash: d, lint: report }`,
  },
  {
    id: "qc_gjf",
    label: "Gaussian GJF Preview",
    script: `let gjf = export_gjf("B3LYP", "6-31G(d)", 0, 1, true);
#{ formula: formula(), gjf_lines: gjf.len() }`,
  },
  {
    id: "sdf_screen",
    label: "Multi-SDF Screen",
    script: `let active_mol = export_mol();
let water = "Water\\n  MolForge\\n\\n  3  2  0  0  0  0  0  0  0  0999 V2000\\n    0.0000    0.0000    0.0000 O   0  0  0  0  0  0  0  0  0  0  0  0\\n    0.7570    0.5860    0.0000 H   0  0  0  0  0  0  0  0  0  0  0  0\\n   -0.7570    0.5860    0.0000 H   0  0  0  0  0  0  0  0  0  0  0  0\\n  1  2  1  0  0  0  0\\n  1  3  1  0  0  0  0\\nM  END";
let payload = active_mol + "\\n$$$$\\n" + water + "\\n$$$$\\n";
screen_sdf(payload, 50)`,
  },
  {
    id: "opv_audit",
    label: "OPV Topology Audit",
    script: `let report = lint();
let sp = spin_state();
#{
  name: mol_name(),
  formula: formula(),
  mw: molecular_weight(),
  atoms: atom_count(),
  bonds: bond_count(),
  rings: ring_count(),
  spin: sp,
  lint: report
}`,
  },
];

const CATEGORIES = ["inspect", "build", "edit", "geometry", "export", "qc"] as const;

/** Derive a click-to-insert call template from a catalogue signature. */
function functionCallTemplate(spec: HostFunctionSpec): string {
  const open = spec.signature.indexOf("(");
  if (open < 0) return `${spec.name}()`;
  const close = spec.signature.indexOf(")", open);
  const argsRaw = close > open ? spec.signature.slice(open + 1, close) : "";
  const args = argsRaw
    .split(",")
    .map((a) => a.trim())
    .filter(Boolean)
    .map((a) => a.split(":")[0].trim())
    .filter(Boolean);
  return `${spec.name}(${args.join(", ")})`;
}

export interface CodeModeConsoleProps {
  onDocumentMutated?: () => void;
}

export const CodeModeConsole: React.FC<CodeModeConsoleProps> = ({
  onDocumentMutated,
}) => {
  const [activeRecipeId, setActiveRecipeId] = useState<string>(CODE_MODE_RECIPES[0].id);
  const [script, setScript] = useState<string>(CODE_MODE_RECIPES[0].script);
  const [recipeResetFeedback, setRecipeResetFeedback] = useState<string | null>(null);
  const activeRecipe = useMemo(
    () => CODE_MODE_RECIPES.find((r) => r.id === activeRecipeId) ?? CODE_MODE_RECIPES[0],
    [activeRecipeId]
  );
  const isRecipeDirty = script !== activeRecipe.script;
  const [running, setRunning] = useState(false);
  const [outputJson, setOutputJson] = useState<string>("");
  const [outputValue, setOutputValue] = useState<unknown>(null);
  const [outputViewMode, setOutputViewMode] = useState<"table" | "json">("table");
  const [sortState, setSortState] = useState<{
    column: string;
    direction: TableSortDirection;
  } | null>(null);
  const [tableFilterText, setTableFilterText] = useState<string>("");
  const [tablePassedOnly, setTablePassedOnly] = useState<boolean>(false);
  const [logs, setLogs] = useState<string[]>([]);
  const [activeSummary, setActiveSummary] = useState<string>("");
  const [lastRunScript, setLastRunScript] = useState<string>("");
  const [diagnostic, setDiagnostic] = useState<{
    code: string;
    message: string;
    line: number | null;
    column: number | null;
    how_to_fix: string;
  } | null>(null);

  // Live host-function catalogue, fetched on mount with graceful degradation.
  const [catalog, setCatalog] = useState<HostFunctionSpec[] | null>(null);
  const [catalogOpen, setCatalogOpen] = useState(false);
  const [filterText, setFilterText] = useState("");
  const [filterCategory, setFilterCategory] = useState<string>("all");

  // Parameterized call form (one function configured at a time) + persisted run history.
  const [configured, setConfigured] = useState<HostFunctionSpec | null>(null);
  const [configuredValues, setConfiguredValues] = useState<Record<string, string>>({});
  const [paramFileStatus, setParamFileStatus] = useState<{
    paramName: string;
    type: "ok" | "error";
    message: string;
  } | null>(null);
  const [dragActiveParam, setDragActiveParam] = useState<string | null>(null);
  const [history, setHistory] = useState<CodeModeHistoryEntry[]>(() => loadPersistedHistory());
  const [historyOpen, setHistoryOpen] = useState(false);
  const [historyQuery, setHistoryQuery] = useState("");
  const [historyStatusFilter, setHistoryStatusFilter] =
    useState<CodeModeHistoryStatusFilter>("all");
  const [historyImportError, setHistoryImportError] = useState<string | null>(null);
  const historyFileInputRef = useRef<HTMLInputElement | null>(null);
  const filteredHistory = useMemo(
    () => filterHistoryEntries(history, historyStatusFilter, historyQuery),
    [history, historyStatusFilter, historyQuery]
  );
  const historyOkCount = useMemo(() => history.filter((e) => e.ok).length, [history]);
  const historyErrorCount = history.length - historyOkCount;
  const [copyFeedback, setCopyFeedback] = useState<{
    target: "output" | "diagnostic" | "logs";
    message: string;
  } | null>(null);

  useEffect(() => {
    let cancelled = false;
    molApi
      .getAiDoctor()
      .then((res) => {
        if (cancelled) return;
        const list = res.code_mode_catalog ?? [];
        setCatalog(list.length > 0 ? list : null);
      })
      .catch(() => {
        if (!cancelled) setCatalog(null);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const outputTable = useMemo(() => extractTableModel(outputValue), [outputValue]);
  const canLoadSdfRows = Boolean(
    outputTable &&
      outputTable.columns.includes("index") &&
      buildLoadSdfRecordScript(lastRunScript, 1) !== null
  );
  const hasOkColumn = useMemo(
    () => (outputTable ? outputTable.columns.includes("ok") : false),
    [outputTable]
  );
  const filteredTableRows = useMemo(() => {
    if (!outputTable) return [];
    return filterTableRows(
      outputTable.rows,
      tableFilterText,
      hasOkColumn && tablePassedOnly
    );
  }, [outputTable, tableFilterText, hasOkColumn, tablePassedOnly]);
  const sortedTableRows = useMemo(() => {
    if (!outputTable) return [];
    if (!sortState || !outputTable.columns.includes(sortState.column)) {
      return filteredTableRows;
    }
    return sortTableRows(filteredTableRows, sortState.column, sortState.direction);
  }, [outputTable, filteredTableRows, sortState]);
  const outputCsv = useMemo(() => {
    if (!outputTable) return null;
    return serializeTableCsv(outputTable.columns, sortedTableRows);
  }, [outputTable, sortedTableRows]);
  const outputJsonl = useMemo(() => {
    if (!outputTable) return null;
    return serializeTableJsonl(sortedTableRows);
  }, [outputTable, sortedTableRows]);
  const exportSdfSubsetScript = useMemo(() => {
    if (!canLoadSdfRows) return null;
    const indices: number[] = [];
    for (const row of sortedTableRows) {
      if (
        row.ok === true &&
        typeof row.index === "number" &&
        Number.isInteger(row.index) &&
        row.index >= 1
      ) {
        indices.push(row.index);
      }
    }
    return buildExportSdfSubsetScript(lastRunScript, indices);
  }, [canLoadSdfRows, lastRunScript, sortedTableRows]);

  const filtered = useMemo(() => {
    if (!catalog) return [];
    const q = filterText.trim().toLowerCase();
    return catalog.filter((fn) => {
      const categoryOk = filterCategory === "all" || fn.category === filterCategory;
      const queryOk =
        q === "" ||
        fn.name.toLowerCase().includes(q) ||
        fn.signature.toLowerCase().includes(q) ||
        fn.summary.toLowerCase().includes(q);
      return categoryOk && queryOk;
    });
  }, [catalog, filterText, filterCategory]);

  const recordRun = (code: string, ok: boolean, summary: string) => {
    const entry: CodeModeHistoryEntry = {
      id: `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`,
      script: code,
      ok,
      summary: summary.slice(0, 160),
      timestamp: Date.now(),
    };
    setHistory((prev) => {
      const next = [entry, ...prev].slice(0, CODE_MODE_HISTORY_LIMIT);
      savePersistedHistory(next);
      return next;
    });
  };

  const handleCopyText = async (
    target: "output" | "diagnostic" | "logs",
    text: string
  ) => {
    const clipboard = globalThis.navigator?.clipboard;
    if (!clipboard || typeof clipboard.writeText !== "function") {
      setCopyFeedback({ target, message: "Clipboard unavailable" });
      return;
    }
    try {
      await clipboard.writeText(text);
      setCopyFeedback({
        target,
        message:
          target === "output"
            ? "Copied JSON"
            : target === "logs"
              ? "Copied logs"
              : "Copied diagnostic",
      });
    } catch {
      setCopyFeedback({ target, message: "Clipboard write failed" });
    }
  };

  const runScript = async (code: string) => {
    setRunning(true);
    setDiagnostic(null);
    setCopyFeedback(null);
    try {
      const res = await molApi.evalCodeMode(code);
      let ok = true;
      let summary = "";
      if (!res.ok && res.diagnostic) {
        ok = false;
        setDiagnostic(res.diagnostic);
        setOutputJson("");
        setOutputValue(null);
        setSortState(null);
        setTableFilterText("");
        setTablePassedOnly(false);
        setLogs(res.diagnostic.logs ?? []);
        summary = `${res.diagnostic.code}: ${res.diagnostic.message}`;
      } else {
        setLastRunScript(code);
        const nextVal = res.value ?? null;
        setOutputJson(JSON.stringify(nextVal, null, 2));
        setOutputValue(nextVal);
        setSortState(null);
        setTableFilterText("");
        setTablePassedOnly(false);
        setOutputViewMode(extractTableModel(nextVal) ? "table" : "json");
        setLogs(res.logs ?? []);
        if (res.active_molecule) {
          setActiveSummary(
            `${res.active_molecule.name} (${res.active_molecule.formula}) · ${res.active_molecule.atom_count} atoms`
          );
          summary = `${res.active_molecule.name} (${res.active_molecule.formula})`;
        } else {
          summary = JSON.stringify(res.value ?? null);
        }
        onDocumentMutated?.();
      }
      recordRun(code, ok, summary);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setDiagnostic({
        code: "REQUEST_ERROR",
        message,
        line: null,
        column: null,
        how_to_fix: "Ensure molforge-server is running and reachable.",
      });
      recordRun(code, false, `REQUEST_ERROR: ${message}`);
    } finally {
      setRunning(false);
    }
  };

  const handleRun = () => {
    void runScript(script);
  };

  const handleInsert = (spec: HostFunctionSpec) => {
    const template = functionCallTemplate(spec);
    setScript((prev) => (prev.trim() ? `${prev}\n${template}` : template));
  };

  const toggleConfigure = (spec: HostFunctionSpec) => {
    setParamFileStatus(null);
    setDragActiveParam(null);
    if (configured?.name === spec.name) {
      setConfigured(null);
      return;
    }
    setConfigured(spec);
    const next: Record<string, string> = {};
    for (const p of resolveFunctionParams(spec)) {
      next[p.name] = p.default_value;
    }
    setConfiguredValues(next);
  };

  const updateParamValue = (name: string, value: string) => {
    setConfiguredValues((prev) => ({ ...prev, [name]: value }));
  };

  const loadParamFile = (paramName: string, file: File) => {
    const validationError = validateMultilineParamFile(file);
    if (validationError) {
      setParamFileStatus({ paramName, type: "error", message: validationError });
      return;
    }
    const reader = new FileReader();
    reader.onload = () => {
      const raw = typeof reader.result === "string" ? reader.result : "";
      const normalized = raw.replace(/\r\n/g, "\n");
      updateParamValue(paramName, normalized);
      setParamFileStatus({
        paramName,
        type: "ok",
        message: `Loaded ${file.name} (${normalized.length} chars)`,
      });
    };
    reader.onerror = () => {
      setParamFileStatus({
        paramName,
        type: "error",
        message: `Failed to read "${file.name}".`,
      });
    };
    reader.readAsText(file);
  };

  const handleParamFileChange = (
    paramName: string,
    event: React.ChangeEvent<HTMLInputElement>
  ) => {
    const file = event.target.files?.[0];
    event.target.value = "";
    if (!file) return;
    loadParamFile(paramName, file);
  };

  const handleParamDragOver = (
    paramName: string,
    event: React.DragEvent<HTMLDivElement>
  ) => {
    event.preventDefault();
    event.stopPropagation();
    if (dragActiveParam !== paramName) {
      setDragActiveParam(paramName);
    }
  };

  const handleParamDragLeave = (
    paramName: string,
    event: React.DragEvent<HTMLDivElement>
  ) => {
    event.preventDefault();
    event.stopPropagation();
    if (!event.currentTarget.contains(event.relatedTarget as Node | null)) {
      setDragActiveParam((prev) => (prev === paramName ? null : prev));
    }
  };

  const handleParamDrop = (
    paramName: string,
    event: React.DragEvent<HTMLDivElement>
  ) => {
    event.preventDefault();
    event.stopPropagation();
    setDragActiveParam(null);
    const file = event.dataTransfer?.files?.[0];
    if (!file) return;
    loadParamFile(paramName, file);
  };

  const handleInsertCall = () => {
    if (!configured) return;
    const call = buildParameterizedCall(configured, configuredValues);
    setScript((prev) => (prev.trim() ? `${prev}\n${call}` : call));
  };

  const handleRunCall = () => {
    if (!configured) return;
    const call = buildParameterizedCall(configured, configuredValues);
    setScript(call);
    void runScript(call);
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
      e.preventDefault();
      void handleRun();
    }
  };

  const clearOutput = () => {
    setOutputJson("");
    setOutputValue(null);
    setSortState(null);
    setTableFilterText("");
    setTablePassedOnly(false);
    setOutputViewMode("table");
    setLogs([]);
    setDiagnostic(null);
    setActiveSummary("");
    setLastRunScript("");
  };

  const loadSdfRow = async (row: Record<string, unknown>) => {
    if (
      row.ok !== true ||
      typeof row.index !== "number" ||
      !Number.isInteger(row.index) ||
      row.index < 1
    ) {
      return;
    }
    const loadScript = buildLoadSdfRecordScript(lastRunScript, row.index);
    if (!loadScript) return;
    setRunning(true);
    try {
      const res = await molApi.evalCodeMode({ script: loadScript });
      const loaded = res.ok && (res.result === true || res.value === true);
      if (loaded) {
        const rowName = typeof row.name === "string" ? row.name : "";
        setActiveSummary(
          `Loaded record #${row.index}${rowName ? ` (${rowName})` : ""} to canvas`
        );
        onDocumentMutated?.();
      }
    } finally {
      setRunning(false);
    }
  };

  const handleToggleSort = (column: string) => {
    setSortState((prev) => {
      if (prev && prev.column === column) {
        return { column, direction: prev.direction === "asc" ? "desc" : "asc" };
      }
      return { column, direction: "asc" };
    });
  };

  const clearHistory = () => {
    setHistory([]);
    setHistoryQuery("");
    setHistoryStatusFilter("all");
    setHistoryImportError(null);
    savePersistedHistory([]);
  };

  const triggerBlobDownload = (content: string, mime: string, filename: string) => {
    const blob = new Blob([content], { type: mime });
    const url = URL.createObjectURL(blob);
    const link = document.createElement("a");
    link.href = url;
    link.download = filename;
    document.body.appendChild(link);
    link.click();
    link.remove();
    URL.revokeObjectURL(url);
  };

  const handleExportHistory = () => {
    if (history.length === 0) return;
    triggerBlobDownload(
      serializeHistoryPack(history),
      "application/json;charset=utf-8",
      "molforge-code-mode-history.json"
    );
  };

  const handleExportOutputJson = () => {
    if (!outputJson) return;
    triggerBlobDownload(
      `${outputJson}\n`,
      "application/json;charset=utf-8",
      "molforge-code-mode-output.json"
    );
  };

  const handleExportOutputCsv = () => {
    if (!outputCsv) return;
    triggerBlobDownload(
      outputCsv,
      "text/csv;charset=utf-8",
      "molforge-code-mode-output.csv"
    );
  };

  const handleExportOutputJsonl = () => {
    if (outputJsonl === null) return;
    triggerBlobDownload(
      outputJsonl,
      "application/x-ndjson;charset=utf-8",
      "molforge-code-mode-output.jsonl"
    );
  };

  const handleExportOutputSdf = async () => {
    if (!exportSdfSubsetScript || running) return;
    setRunning(true);
    setDiagnostic(null);
    try {
      const res = await molApi.evalCodeMode(exportSdfSubsetScript);
      if (res.ok && typeof res.value === "string" && res.value.trim().length > 0) {
        triggerBlobDownload(
          res.value,
          "chemical/x-mdl-sdfile;charset=utf-8",
          "molforge-screened-hits.sdf"
        );
      } else if (!res.ok) {
        setDiagnostic(res.diagnostic ?? null);
      }
    } catch (e) {
      setDiagnostic({
        code: "NETWORK_ERROR",
        message: String(e),
        line: null,
        column: null,
        how_to_fix: "Ensure molforge-server is running and retry Export SDF.",
      });
    } finally {
      setRunning(false);
    }
  };

  const handleImportHistoryFile = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    try {
      const raw = await file.text();
      const parsed = parseHistoryPack(raw, CODE_MODE_HISTORY_LIMIT);
      if (!parsed.ok) {
        setHistoryImportError(parsed.error);
        return;
      }
      setHistoryImportError(null);
      setHistory((prev) => {
        const seen = new Set<string>();
        const merged: CodeModeHistoryEntry[] = [];
        for (const item of [...parsed.entries, ...prev]) {
          if (seen.has(item.id)) continue;
          seen.add(item.id);
          merged.push(item);
          if (merged.length >= CODE_MODE_HISTORY_LIMIT) break;
        }
        savePersistedHistory(merged);
        return merged;
      });
    } catch {
      setHistoryImportError("Failed to read selected history JSON file.");
    }
  };

  const handleSelectRecipe = (recipe: CodeModeRecipe) => {
    setActiveRecipeId(recipe.id);
    setScript(recipe.script);
    setRecipeResetFeedback(null);
  };

  const handleResetRecipe = () => {
    setScript(activeRecipe.script);
    setRecipeResetFeedback(`Reset to ${activeRecipe.label}`);
  };

  return (
    <section
      aria-label="Rhai Code Mode Console"
      className="flex flex-col gap-2 rounded-lg border border-slate-700/60 bg-slate-900/80 p-3 text-xs text-slate-100"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="font-semibold text-sky-300">
          Code Mode (Rhai · {catalog ? catalog.length : 36} Host Fns)
        </span>
        <div className="flex flex-wrap items-center gap-1">
          {CODE_MODE_RECIPES.map((r) => (
            <button
              key={r.id}
              type="button"
              aria-pressed={r.id === activeRecipe.id}
              onClick={() => handleSelectRecipe(r)}
              className={`rounded border px-2 py-0.5 text-[11px] ${
                r.id === activeRecipe.id
                  ? "border-sky-400/90 bg-slate-800 text-sky-200"
                  : "border-slate-600/70 bg-slate-800 hover:border-sky-400"
              }`}
            >
              {r.label}
            </button>
          ))}
          <button
            type="button"
            aria-label="Reset Recipe"
            disabled={!isRecipeDirty}
            onClick={handleResetRecipe}
            title={
              isRecipeDirty
                ? `Restore default script for ${activeRecipe.label}`
                : `${activeRecipe.label} is unchanged`
            }
            className="rounded border border-amber-500/60 bg-slate-800 px-2 py-0.5 text-[11px] text-amber-200 hover:border-amber-400 disabled:opacity-40"
          >
            Reset Recipe
          </button>
          {recipeResetFeedback && (
            <span role="status" className="text-[11px] text-emerald-300">
              {recipeResetFeedback}
            </span>
          )}
        </div>
      </div>

      <button
        type="button"
        aria-expanded={catalogOpen}
        onClick={() => setCatalogOpen((v) => !v)}
        className="self-start rounded border border-slate-600/70 bg-slate-800 px-2 py-0.5 text-[11px] text-emerald-200 hover:border-emerald-400"
      >
        {catalogOpen ? "Hide API Catalog" : "API Catalog"}
      </button>

      {catalogOpen && (
        <div
          aria-label="API Catalog Panel"
          className="flex flex-col gap-2 rounded border border-slate-700/70 bg-slate-950/50 p-2"
        >
          <div className="flex flex-wrap items-center gap-2">
            <input
              type="text"
              aria-label="Filter API functions"
              value={filterText}
              onChange={(e) => setFilterText(e.target.value)}
              placeholder="Search name / signature / summary"
              className="min-w-0 flex-1 rounded border border-slate-700 bg-slate-900 px-2 py-1 text-[11px] text-slate-100 focus:border-sky-400 focus:outline-none"
            />
            <select
              aria-label="Filter by category"
              value={filterCategory}
              onChange={(e) => setFilterCategory(e.target.value)}
              className="rounded border border-slate-700 bg-slate-900 px-2 py-1 text-[11px] text-slate-100 focus:border-sky-400 focus:outline-none"
            >
              <option value="all">All categories</option>
              {CATEGORIES.map((c) => (
                <option key={c} value={c}>
                  {c}
                </option>
              ))}
            </select>
          </div>

          {catalog === null ? (
            <span className="text-[11px] text-slate-500">
              API catalog unavailable (server offline).
            </span>
          ) : (
            <ul
              aria-label="Host function catalog"
              className="max-h-56 space-y-1 overflow-auto pr-1"
            >
              {filtered.map((fn) => {
                const params = resolveFunctionParams(fn);
                const preview = buildParameterizedCall(fn, configuredValues);
                return (
                  <li key={fn.name}>
                    <div className="flex items-stretch gap-1">
                      <button
                        type="button"
                        aria-label={`Insert ${fn.name}`}
                        onClick={() => handleInsert(fn)}
                        className="min-w-0 flex-1 rounded border border-slate-700/60 bg-slate-900 px-2 py-1 text-left hover:border-sky-400"
                      >
                        <span className="font-mono text-[11px] text-sky-300">
                          {fn.name}
                        </span>
                        <span className="ml-1 rounded bg-slate-800 px-1 text-[10px] text-slate-400">
                          {fn.category}
                        </span>
                        <span className="ml-2 font-mono text-[10px] text-slate-400">
                          {fn.signature}
                        </span>
                        <span className="block text-[10px] text-slate-500">
                          {fn.summary}
                        </span>
                      </button>
                      {params.length > 0 && (
                        <button
                          type="button"
                          aria-label={`Configure ${fn.name}`}
                          aria-expanded={configured?.name === fn.name}
                          onClick={() => toggleConfigure(fn)}
                          className="shrink-0 rounded border border-slate-600/70 bg-slate-800 px-2 py-1 text-[10px] text-amber-200 hover:border-amber-400"
                        >
                          {configured?.name === fn.name ? "Hide" : "Configure"}
                        </button>
                      )}
                    </div>

                    {configured?.name === fn.name && (
                      <div
                        aria-label={`Parameter form ${fn.name}`}
                        className="mt-1 rounded border border-slate-700/60 bg-slate-900/80 p-2"
                      >
                        {params.map((p) => (
                          <div
                            key={p.name}
                            className="mb-1 flex items-start gap-2"
                          >
                            <span className="w-24 shrink-0 pt-0.5 font-mono text-[10px] text-slate-300">
                              {p.name}{" "}
                              <span className="text-slate-500">({p.param_type})</span>
                            </span>
                            {p.param_type === "bool" ? (
                              <input
                                type="checkbox"
                                aria-label={`Parameter ${fn.name} ${p.name}`}
                                checked={configuredValues[p.name] === "true"}
                                onChange={(e) =>
                                  updateParamValue(
                                    p.name,
                                    e.target.checked ? "true" : "false"
                                  )
                                }
                                className="mt-0.5 h-3.5 w-3.5 accent-sky-400"
                              />
                            ) : p.param_type === "int" || p.param_type === "float" ? (
                              <input
                                type="number"
                                aria-label={`Parameter ${fn.name} ${p.name}`}
                                value={configuredValues[p.name] ?? p.default_value}
                                onChange={(e) =>
                                  updateParamValue(p.name, e.target.value)
                                }
                                className="min-w-0 flex-1 rounded border border-slate-700 bg-slate-950 px-1.5 py-0.5 font-mono text-[11px] text-slate-100 focus:border-sky-400 focus:outline-none"
                              />
                            ) : isMultilineParam(fn.name, p.name) ? (
                              <div
                                aria-label={`Drop zone for ${fn.name} ${p.name}`}
                                data-drag-active={
                                  dragActiveParam === p.name ? "true" : "false"
                                }
                                onDragOver={(e) => handleParamDragOver(p.name, e)}
                                onDragLeave={(e) => handleParamDragLeave(p.name, e)}
                                onDrop={(e) => handleParamDrop(p.name, e)}
                                className={`min-w-0 flex-1 rounded transition-colors ${
                                  dragActiveParam === p.name
                                    ? "border border-dashed border-sky-400 bg-sky-950/30 p-1"
                                    : ""
                                }`}
                              >
                                <textarea
                                  rows={4}
                                  aria-label={`Parameter ${fn.name} ${p.name}`}
                                  value={configuredValues[p.name] ?? p.default_value}
                                  onChange={(e) =>
                                    updateParamValue(p.name, e.target.value)
                                  }
                                  placeholder="Paste multiline SDF / XYZ / MOL / PDB / CDXML, drag & drop, or load a local file..."
                                  className={`w-full rounded border bg-slate-950 px-1.5 py-1 font-mono text-[11px] text-slate-100 focus:border-sky-400 focus:outline-none ${
                                    dragActiveParam === p.name
                                      ? "border-sky-400"
                                      : "border-slate-700"
                                  }`}
                                />
                                <div className="mt-1 flex flex-wrap items-center gap-2">
                                  <label className="cursor-pointer rounded border border-slate-600/70 bg-slate-800 px-2 py-0.5 text-[10px] text-sky-200 hover:border-sky-400">
                                    Load File
                                    <input
                                      type="file"
                                      accept={multilineParamFileAccept(fn.name)}
                                      aria-label={`Load file for ${fn.name} ${p.name}`}
                                      onChange={(e) =>
                                        handleParamFileChange(p.name, e)
                                      }
                                      className="sr-only"
                                    />
                                  </label>
                                  <button
                                    type="button"
                                    aria-label={`Clear ${fn.name} ${p.name}`}
                                    disabled={
                                      !(configuredValues[p.name] ?? p.default_value)
                                    }
                                    onClick={() => {
                                      updateParamValue(p.name, "");
                                      setParamFileStatus((prev) =>
                                        prev?.paramName === p.name ? null : prev
                                      );
                                    }}
                                    className="rounded border border-slate-700 bg-slate-900 px-2 py-0.5 text-[10px] text-slate-300 hover:border-slate-500 disabled:cursor-not-allowed disabled:opacity-40"
                                  >
                                    Clear
                                  </button>
                                  {dragActiveParam === p.name ? (
                                    <span className="text-[10px] font-medium text-sky-300">
                                      Drop file to load into {p.name}
                                    </span>
                                  ) : (
                                    paramFileStatus?.paramName === p.name && (
                                      <span
                                        role={
                                          paramFileStatus.type === "error"
                                            ? "alert"
                                            : "status"
                                        }
                                        className={
                                          paramFileStatus.type === "error"
                                            ? "text-[10px] text-rose-300"
                                            : "text-[10px] text-emerald-300"
                                        }
                                      >
                                        {paramFileStatus.message}
                                      </span>
                                    )
                                  )}
                                </div>
                              </div>
                            ) : (
                              <input
                                type="text"
                                aria-label={`Parameter ${fn.name} ${p.name}`}
                                value={configuredValues[p.name] ?? p.default_value}
                                onChange={(e) =>
                                  updateParamValue(p.name, e.target.value)
                                }
                                className="min-w-0 flex-1 rounded border border-slate-700 bg-slate-950 px-1.5 py-0.5 font-mono text-[11px] text-slate-100 focus:border-sky-400 focus:outline-none"
                              />
                            )}
                          </div>
                        ))}
                        <div className="mt-1 flex items-center justify-between gap-2">
                          <code
                            aria-label={`Call preview ${fn.name}`}
                            className="min-w-0 flex-1 truncate rounded bg-slate-950 px-1.5 py-0.5 font-mono text-[10px] text-emerald-300"
                          >
                            {preview}
                          </code>
                          <div className="flex shrink-0 gap-1">
                            <button
                              type="button"
                              aria-label={`Insert Call ${fn.name}`}
                              onClick={handleInsertCall}
                              className="rounded border border-slate-600/70 bg-slate-800 px-2 py-0.5 text-[10px] text-sky-200 hover:border-sky-400"
                            >
                              Insert Call
                            </button>
                            <button
                              type="button"
                              aria-label={`Run Call ${fn.name}`}
                              disabled={running}
                              onClick={handleRunCall}
                              className="rounded border border-slate-600/70 bg-slate-800 px-2 py-0.5 text-[10px] text-emerald-200 hover:border-emerald-400 disabled:opacity-40"
                            >
                              Run Call
                            </button>
                          </div>
                        </div>
                      </div>
                    )}
                  </li>
                );
              })}
              {filtered.length === 0 && (
                <li className="text-[11px] text-slate-500">No matching functions.</li>
              )}
            </ul>
          )}
        </div>
      )}

      <textarea
        aria-label="Rhai Script Input"
        value={script}
        onChange={(e) => {
          setScript(e.target.value);
          setRecipeResetFeedback(null);
        }}
        onKeyDown={handleKeyDown}
        rows={6}
        className="w-full rounded border border-slate-700 bg-slate-950 p-2 font-mono text-[11px] text-emerald-200 focus:border-sky-400 focus:outline-none"
      />

      <div className="flex items-center justify-between">
        <span className="text-[11px] text-slate-400">
          {activeSummary || "Deterministic sandbox · 500k ops cap · Ctrl+Enter to run"}
        </span>
        <div className="flex gap-1">
          <button
            type="button"
            disabled={!outputJson && !logs.length && !diagnostic}
            onClick={clearOutput}
            className="rounded border border-slate-600/70 bg-slate-800 px-2 py-1 text-[11px] text-slate-200 hover:border-slate-400 disabled:opacity-40"
          >
            Clear Output
          </button>
          <button
            type="button"
            disabled={running || !script.trim()}
            onClick={() => void handleRun()}
            className="rounded bg-sky-600 px-3 py-1 font-medium text-white hover:bg-sky-500 disabled:opacity-50"
          >
            {running ? "Running..." : "Run Script"}
          </button>
        </div>
      </div>

      <div className="flex flex-col gap-1">
        <button
          type="button"
          aria-expanded={historyOpen}
          aria-label="Toggle run history"
          onClick={() => setHistoryOpen((v) => !v)}
          className="self-start rounded border border-slate-600/70 bg-slate-800 px-2 py-0.5 text-[11px] text-slate-200 hover:border-slate-400"
        >
          History ({history.length})
        </button>
        {historyOpen && (
          <div
            aria-label="Run history panel"
            className="flex flex-col gap-1 rounded border border-slate-700/70 bg-slate-950/50 p-2"
          >
            <div className="flex flex-wrap items-center gap-1">
              <button
                type="button"
                disabled={history.length === 0}
                onClick={handleExportHistory}
                className="rounded border border-slate-600/70 bg-slate-800 px-2 py-0.5 text-[10px] text-sky-200 hover:border-sky-400 disabled:opacity-40"
              >
                Export JSON
              </button>
              <button
                type="button"
                onClick={() => historyFileInputRef.current?.click()}
                className="rounded border border-slate-600/70 bg-slate-800 px-2 py-0.5 text-[10px] text-emerald-200 hover:border-emerald-400"
              >
                Import JSON
              </button>
              <input
                ref={historyFileInputRef}
                type="file"
                aria-label="Import History JSON"
                accept=".json,application/json"
                onChange={(e) => void handleImportHistoryFile(e)}
                className="hidden"
              />
            </div>
            {historyImportError && (
              <div
                role="alert"
                className="rounded border border-rose-500/60 bg-rose-950/60 px-2 py-1 text-[10px] text-rose-200"
              >
                {historyImportError}
              </div>
            )}
            {history.length === 0 ? (
              <span className="text-[11px] text-slate-500">No runs recorded yet.</span>
            ) : (
              <>
                <div className="flex flex-wrap items-center gap-1">
                  <input
                    type="text"
                    aria-label="Filter run history"
                    value={historyQuery}
                    onChange={(e) => setHistoryQuery(e.target.value)}
                    placeholder="Search script or summary..."
                    className="min-w-[140px] flex-1 rounded border border-slate-700 bg-slate-900 px-2 py-0.5 text-[10px] text-slate-200 placeholder:text-slate-500 focus:border-sky-400 focus:outline-none"
                  />
                  {(
                    [
                      { key: "all", label: `All (${history.length})`, activeCls: "border-sky-400 bg-sky-900/60 text-sky-100" },
                      { key: "ok", label: `OK (${historyOkCount})`, activeCls: "border-emerald-400 bg-emerald-900/60 text-emerald-100" },
                      { key: "error", label: `Error (${historyErrorCount})`, activeCls: "border-rose-400 bg-rose-900/60 text-rose-100" },
                    ] as const
                  ).map(({ key, label, activeCls }) => (
                    <button
                      key={key}
                      type="button"
                      aria-label={`Filter history: ${key}`}
                      aria-pressed={historyStatusFilter === key}
                      onClick={() => setHistoryStatusFilter(key)}
                      className={`rounded border px-1.5 py-0.5 text-[10px] ${
                        historyStatusFilter === key
                          ? activeCls
                          : "border-slate-600/70 bg-slate-800 text-slate-300 hover:border-slate-400"
                      }`}
                    >
                      {label}
                    </button>
                  ))}
                </div>
                {filteredHistory.length === 0 ? (
                  <span className="text-[11px] text-slate-500">No matching history entries.</span>
                ) : (
                  <ul
                    aria-label="Run history list"
                    className="max-h-40 space-y-1 overflow-auto pr-1"
                  >
                    {filteredHistory.map((entry) => (
                      <li
                        key={entry.id}
                        className="rounded border border-slate-700/60 bg-slate-900 px-2 py-1"
                      >
                        <div className="flex items-center justify-between gap-2">
                          <span
                            className={`font-mono text-[10px] ${
                              entry.ok ? "text-emerald-300" : "text-rose-300"
                            }`}
                          >
                            {entry.ok ? "ok" : "fail"}
                          </span>
                          <span className="min-w-0 flex-1 truncate font-mono text-[10px] text-slate-400">
                            {entry.summary}
                          </span>
                          <span className="text-[10px] text-slate-600">
                            {new Date(entry.timestamp).toLocaleTimeString()}
                          </span>
                        </div>
                        <div className="mt-0.5 truncate font-mono text-[10px] text-slate-500">
                          {entry.script}
                        </div>
                        <div className="mt-1 flex gap-1">
                          <button
                            type="button"
                            aria-label={`Load history ${entry.id}`}
                            onClick={() => setScript(entry.script)}
                            className="rounded border border-slate-600/70 bg-slate-800 px-1.5 py-0.5 text-[10px] text-sky-200 hover:border-sky-400"
                          >
                            Load
                          </button>
                          <button
                            type="button"
                            aria-label={`Re-run history ${entry.id}`}
                            disabled={running}
                            onClick={() => void runScript(entry.script)}
                            className="rounded border border-slate-600/70 bg-slate-800 px-1.5 py-0.5 text-[10px] text-emerald-200 hover:border-emerald-400 disabled:opacity-40"
                          >
                            Re-run
                          </button>
                        </div>
                      </li>
                    ))}
                  </ul>
                )}
                <button
                  type="button"
                  onClick={clearHistory}
                  className="self-start rounded border border-slate-600/70 bg-slate-800 px-2 py-0.5 text-[10px] text-rose-200 hover:border-rose-400"
                >
                  Clear History
                </button>
              </>
            )}
          </div>
        )}
      </div>

      {diagnostic && (
        <div
          role="alert"
          className="rounded border border-rose-500/60 bg-rose-950/60 p-2 text-rose-200"
        >
          <div className="flex items-center justify-between gap-2">
            <div className="font-semibold">
              {diagnostic.code}
              {diagnostic.line != null ? ` (line ${diagnostic.line})` : ""}
            </div>
            <div className="flex items-center gap-1.5">
              {copyFeedback?.target === "diagnostic" && (
                <span role="status" className="text-[10px] text-rose-200/90">
                  {copyFeedback.message}
                </span>
              )}
              <button
                type="button"
                aria-label="Copy diagnostic"
                onClick={() =>
                  void handleCopyText(
                    "diagnostic",
                    `${diagnostic.code}${diagnostic.line != null ? ` (line ${diagnostic.line})` : ""}\n${diagnostic.message}\nFix: ${diagnostic.how_to_fix}`
                  )
                }
                className="rounded border border-rose-500/60 bg-rose-900/50 px-2 py-0.5 text-[10px] font-medium text-rose-100 hover:bg-rose-900"
              >
                Copy Diagnostic
              </button>
            </div>
          </div>
          <div className="mt-0.5 font-mono text-[11px]">{diagnostic.message}</div>
          <div className="mt-1 text-[11px] text-amber-200">
            Fix: {diagnostic.how_to_fix}
          </div>
        </div>
      )}

      {outputJson && (
        <div className="flex flex-col gap-1">
          <div className="flex items-center justify-between gap-1.5">
            {outputTable ? (
              <div className="flex items-center gap-1" role="group" aria-label="Output View Mode">
                <button
                  type="button"
                  aria-label="Show Table Output"
                  aria-pressed={outputViewMode === "table"}
                  onClick={() => setOutputViewMode("table")}
                  className={`rounded border px-2 py-0.5 text-[10px] font-medium ${
                    outputViewMode === "table"
                      ? "border-sky-500/80 bg-sky-950/70 text-sky-200"
                      : "border-slate-700 bg-slate-800/60 text-slate-300 hover:bg-slate-700"
                  }`}
                >
                  Table (
                  {filteredTableRows.length !== outputTable.rows.length
                    ? `${filteredTableRows.length}/${outputTable.rows.length}`
                    : outputTable.rows.length}
                  )
                </button>
                <button
                  type="button"
                  aria-label="Show Raw JSON Output"
                  aria-pressed={outputViewMode === "json"}
                  onClick={() => setOutputViewMode("json")}
                  className={`rounded border px-2 py-0.5 text-[10px] font-medium ${
                    outputViewMode === "json"
                      ? "border-sky-500/80 bg-sky-950/70 text-sky-200"
                      : "border-slate-700 bg-slate-800/60 text-slate-300 hover:bg-slate-700"
                  }`}
                >
                  JSON
                </button>
              </div>
            ) : (
              <span />
            )}
            <div className="flex items-center gap-1.5">
              {copyFeedback?.target === "output" && (
                <span role="status" className="text-[10px] text-sky-200">
                  {copyFeedback.message}
                </span>
              )}
              <button
                type="button"
                aria-label="Copy Output JSON"
                onClick={() => void handleCopyText("output", outputJson)}
                className="rounded border border-sky-700/70 bg-sky-950/60 px-2 py-0.5 text-[10px] font-medium text-sky-200 hover:bg-sky-900/70"
              >
                Copy Output
              </button>
              <button
                type="button"
                aria-label="Export Output JSON"
                onClick={handleExportOutputJson}
                className="rounded border border-slate-700 bg-slate-800/80 px-2 py-0.5 text-[10px] font-medium text-slate-200 hover:bg-slate-700"
              >
                Export JSON
              </button>
              {outputCsv !== null && (
                <button
                  type="button"
                  aria-label="Export Output CSV"
                  onClick={handleExportOutputCsv}
                  className="rounded border border-emerald-700/70 bg-emerald-950/60 px-2 py-0.5 text-[10px] font-medium text-emerald-200 hover:bg-emerald-900/70"
                >
                  Export CSV
                </button>
              )}
              {outputJsonl !== null && (
                <button
                  type="button"
                  aria-label="Export Output JSONL"
                  onClick={handleExportOutputJsonl}
                  className="rounded border border-amber-700/70 bg-amber-950/60 px-2 py-0.5 text-[10px] font-medium text-amber-200 hover:bg-amber-900/70"
                >
                  Export JSONL
                </button>
              )}
              {exportSdfSubsetScript !== null && (
                <button
                  type="button"
                  aria-label="Export Screened SDF Subset"
                  disabled={running}
                  onClick={() => void handleExportOutputSdf()}
                  className="rounded border border-sky-700/70 bg-sky-950/60 px-2 py-0.5 text-[10px] font-medium text-sky-200 hover:bg-sky-900/70 disabled:opacity-40"
                >
                  Export SDF
                </button>
              )}
            </div>
          </div>

          {outputTable && outputViewMode === "table" ? (
            <div className="flex flex-col gap-1">
              <div className="flex items-center gap-1.5">
                <input
                  type="text"
                  value={tableFilterText}
                  onChange={(e) => setTableFilterText(e.target.value)}
                  placeholder="Filter rows…"
                  aria-label="Filter table rows"
                  className="min-w-0 flex-1 rounded border border-slate-700/80 bg-slate-900 px-2 py-0.5 text-[11px] text-slate-200 placeholder:text-slate-500 focus:border-sky-500 focus:outline-none"
                />
                {hasOkColumn && (
                  <button
                    type="button"
                    aria-label="Filter passed rows only"
                    aria-pressed={tablePassedOnly}
                    onClick={() => setTablePassedOnly((prev) => !prev)}
                    className={`rounded border px-2 py-0.5 text-[10px] font-medium whitespace-nowrap ${
                      tablePassedOnly
                        ? "border-emerald-500/80 bg-emerald-950/70 text-emerald-200"
                        : "border-slate-700 bg-slate-800/60 text-slate-300 hover:bg-slate-700"
                    }`}
                  >
                    Passed Only
                  </button>
                )}
                {(tableFilterText || tablePassedOnly) && (
                  <button
                    type="button"
                    aria-label="Clear table filter"
                    onClick={() => {
                      setTableFilterText("");
                      setTablePassedOnly(false);
                    }}
                    className="rounded border border-slate-700 bg-slate-800/60 px-2 py-0.5 text-[10px] text-slate-300 hover:bg-slate-700"
                  >
                    Reset
                  </button>
                )}
              </div>
              <div className="max-h-56 overflow-auto rounded border border-slate-700/70 bg-slate-950">
                <table
                  aria-label="Code Mode Output Table"
                  className="w-full border-collapse text-left font-mono text-[11px] text-slate-200"
                >
                  <thead className="sticky top-0 bg-slate-900/95 text-slate-300">
                    <tr>
                      {[...outputTable.columns, ...(canLoadSdfRows ? ["Action"] : [])].map((col) => {
                        if (col === "Action") {
                          return (
                            <th
                              key={col}
                              className="border-b border-slate-800 px-2 py-1 font-semibold whitespace-nowrap"
                            >
                              Action
                            </th>
                          );
                        }
                        const active = sortState?.column === col;
                        const ariaSort = active
                          ? sortState.direction === "asc"
                            ? "ascending"
                            : "descending"
                          : "none";
                        return (
                          <th
                            key={col}
                            aria-sort={ariaSort}
                            className="border-b border-slate-800 px-2 py-1 font-semibold whitespace-nowrap"
                          >
                            <button
                              type="button"
                              aria-label={`Sort by ${col}`}
                              onClick={() => handleToggleSort(col)}
                              className="inline-flex items-center gap-1 hover:text-sky-300"
                            >
                              <span>{col}</span>
                              {active && (
                                <span aria-hidden="true">
                                  {sortState.direction === "asc" ? "↑" : "↓"}
                                </span>
                              )}
                            </button>
                          </th>
                        );
                      })}
                    </tr>
                  </thead>
                  <tbody>
                    {sortedTableRows.length === 0 ? (
                      <tr>
                        <td
                          colSpan={outputTable.columns.length + (canLoadSdfRows ? 1 : 0)}
                          className="px-2 py-3 text-center text-slate-500"
                        >
                          No matching rows.
                        </td>
                      </tr>
                    ) : (
                      sortedTableRows.map((row, rowIdx) => (
                        <tr
                          key={rowIdx}
                          className="border-b border-slate-800/60 last:border-b-0 hover:bg-slate-900/60"
                        >
                          {outputTable.columns.map((col) => {
                            const raw = row[col];
                            const cellColor =
                              col === "ok" && typeof raw === "boolean"
                                ? raw
                                  ? "text-emerald-300"
                                  : "text-rose-300"
                                : "text-sky-100";
                            return (
                              <td
                                key={col}
                                className={`px-2 py-1 whitespace-nowrap ${cellColor}`}
                              >
                                {formatTableCell(raw)}
                              </td>
                            );
                          })}
                          {canLoadSdfRows && (
                            <td className="px-2 py-1 whitespace-nowrap text-sky-100">
                              {row.ok === true &&
                              typeof row.index === "number" &&
                              Number.isInteger(row.index) &&
                              row.index >= 1 ? (
                                <button
                                  type="button"
                                  aria-label={`Load record #${row.index} to canvas`}
                                  disabled={running}
                                  onClick={() => void loadSdfRow(row)}
                                  className="rounded border border-sky-700/70 bg-sky-950/60 px-1.5 py-0.5 text-[10px] text-sky-200 hover:border-sky-400 disabled:opacity-40"
                                >
                                  Load
                                </button>
                              ) : (
                                "—"
                              )}
                            </td>
                          )}
                        </tr>
                      ))
                    )}
                  </tbody>
                </table>
              </div>
            </div>
          ) : (
            <pre
              aria-label="Code Mode Output"
              className="max-h-48 overflow-auto rounded border border-slate-700/70 bg-slate-950 p-2 font-mono text-[11px] text-sky-100"
            >
              {outputJson}
            </pre>
          )}
        </div>
      )}

      {logs.length > 0 && (
        <div className="space-y-1">
          <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-slate-400">
            <span>Logs ({logs.length})</span>
            <div className="flex items-center gap-1.5">
              {copyFeedback?.target === "logs" && (
                <span role="status" className="text-[11px] text-emerald-300">
                  {copyFeedback.message}
                </span>
              )}
              <button
                type="button"
                aria-label="Copy Logs"
                onClick={() => void handleCopyText("logs", logs.join("\n"))}
                className="rounded border border-slate-700 bg-slate-900 px-2 py-0.5 text-[11px] text-slate-200 hover:bg-slate-800"
              >
                Copy Logs
              </button>
              <button
                type="button"
                aria-label="Clear Logs"
                onClick={() => {
                  setLogs([]);
                  setCopyFeedback((prev) => (prev?.target === "logs" ? null : prev));
                }}
                className="rounded border border-slate-700 bg-slate-900 px-2 py-0.5 text-[11px] text-slate-200 hover:bg-slate-800"
              >
                Clear Logs
              </button>
            </div>
          </div>
          <pre
            aria-label="Code Mode Logs"
            className="max-h-24 overflow-auto rounded border border-slate-800 bg-slate-950/70 p-2 font-mono text-[11px] text-slate-300"
          >
            {logs.join("\n")}
          </pre>
        </div>
      )}
    </section>
  );
};
