import React, { useEffect, useMemo, useState } from "react";
import { molApi, type HostFunctionSpec } from "../../services/api";
import { CodeModeApiCatalogPanel } from "./CodeModeApiCatalogPanel";
import { CodeModeHistoryPanel } from "./CodeModeHistoryPanel";
import {
  CodeModeOutputPanel,
  type CodeModeCopyFeedback,
} from "./CodeModeOutputPanel";
import {
  CODE_MODE_HISTORY_LIMIT,
  buildExportSdfSubsetScript,
  buildLoadSdfRecordScript,
  extractTableModel,
  filterHistoryEntries,
  filterTableRows,
  loadPersistedHistory,
  parseHistoryPack,
  savePersistedHistory,
  serializeHistoryPack,
  serializeTableCsv,
  serializeTableJsonl,
  sortTableRows,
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
  const [history, setHistory] = useState<CodeModeHistoryEntry[]>(() => loadPersistedHistory());
  const [historyOpen, setHistoryOpen] = useState(false);
  const [historyQuery, setHistoryQuery] = useState("");
  const [historyStatusFilter, setHistoryStatusFilter] =
    useState<CodeModeHistoryStatusFilter>("all");
  const [historyImportError, setHistoryImportError] = useState<string | null>(null);
  const filteredHistory = useMemo(
    () => filterHistoryEntries(history, historyStatusFilter, historyQuery),
    [history, historyStatusFilter, historyQuery]
  );
  const historyOkCount = useMemo(() => history.filter((e) => e.ok).length, [history]);
  const historyErrorCount = history.length - historyOkCount;
  const [copyFeedback, setCopyFeedback] = useState<CodeModeCopyFeedback | null>(null);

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

  const handleInsertSnippet = (snippet: string) => {
    setScript((prev) => (prev.trim() ? `${prev}\n${snippet}` : snippet));
  };

  const handleRunCatalogCall = (call: string) => {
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

      <CodeModeApiCatalogPanel
        catalog={catalog}
        running={running}
        onInsertSnippet={handleInsertSnippet}
        onRunCall={handleRunCatalogCall}
      />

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

      <CodeModeHistoryPanel
        history={history}
        filteredHistory={filteredHistory}
        historyOpen={historyOpen}
        historyQuery={historyQuery}
        historyStatusFilter={historyStatusFilter}
        historyOkCount={historyOkCount}
        historyErrorCount={historyErrorCount}
        historyImportError={historyImportError}
        running={running}
        onToggleOpen={() => setHistoryOpen((v) => !v)}
        onQueryChange={setHistoryQuery}
        onStatusFilterChange={setHistoryStatusFilter}
        onExportHistory={handleExportHistory}
        onImportHistoryFile={(e) => void handleImportHistoryFile(e)}
        onLoadScript={(loadedScript) => {
          setScript(loadedScript);
          setRecipeResetFeedback(null);
        }}
        onRerunScript={(rerunScript) => void runScript(rerunScript)}
        onClearHistory={clearHistory}
      />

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

      <CodeModeOutputPanel
        outputJson={outputJson}
        outputTable={outputTable}
        outputViewMode={outputViewMode}
        filteredTableRows={filteredTableRows}
        sortedTableRows={sortedTableRows}
        sortState={sortState}
        tableFilterText={tableFilterText}
        tablePassedOnly={tablePassedOnly}
        hasOkColumn={hasOkColumn}
        canLoadSdfRows={canLoadSdfRows}
        hasOutputCsv={outputCsv !== null}
        hasOutputJsonl={outputJsonl !== null}
        hasExportSdfSubset={exportSdfSubsetScript !== null}
        running={running}
        logs={logs}
        copyFeedback={copyFeedback}
        onViewModeChange={setOutputViewMode}
        onCopyOutput={() => void handleCopyText("output", outputJson)}
        onExportOutputJson={handleExportOutputJson}
        onExportOutputCsv={handleExportOutputCsv}
        onExportOutputJsonl={handleExportOutputJsonl}
        onExportOutputSdf={() => void handleExportOutputSdf()}
        onTableFilterTextChange={setTableFilterText}
        onTogglePassedOnly={() => setTablePassedOnly((prev) => !prev)}
        onClearTableFilter={() => {
          setTableFilterText("");
          setTablePassedOnly(false);
        }}
        onToggleSort={handleToggleSort}
        onLoadSdfRow={(row) => void loadSdfRow(row)}
        onCopyLogs={() => void handleCopyText("logs", logs.join("\n"))}
        onClearLogs={() => {
          setLogs([]);
          setCopyFeedback((prev) => (prev?.target === "logs" ? null : prev));
        }}
      />
    </section>
  );
};
