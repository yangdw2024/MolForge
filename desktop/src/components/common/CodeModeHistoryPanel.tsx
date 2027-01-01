import React, { useRef } from "react";
import type {
  CodeModeHistoryEntry,
  CodeModeHistoryStatusFilter,
} from "./codeModeCatalog";

export interface CodeModeHistoryPanelProps {
  history: CodeModeHistoryEntry[];
  filteredHistory: CodeModeHistoryEntry[];
  historyOpen: boolean;
  historyQuery: string;
  historyStatusFilter: CodeModeHistoryStatusFilter;
  historyOkCount: number;
  historyErrorCount: number;
  historyImportError: string | null;
  running: boolean;
  onToggleOpen: () => void;
  onQueryChange: (query: string) => void;
  onStatusFilterChange: (filter: CodeModeHistoryStatusFilter) => void;
  onExportHistory: () => void;
  onImportHistoryFile: (e: React.ChangeEvent<HTMLInputElement>) => void;
  onLoadScript: (script: string) => void;
  onRerunScript: (script: string) => void;
  onClearHistory: () => void;
}

export const CodeModeHistoryPanel: React.FC<CodeModeHistoryPanelProps> = ({
  history,
  filteredHistory,
  historyOpen,
  historyQuery,
  historyStatusFilter,
  historyOkCount,
  historyErrorCount,
  historyImportError,
  running,
  onToggleOpen,
  onQueryChange,
  onStatusFilterChange,
  onExportHistory,
  onImportHistoryFile,
  onLoadScript,
  onRerunScript,
  onClearHistory,
}) => {
  const historyFileInputRef = useRef<HTMLInputElement | null>(null);

  return (
    <div className="flex flex-col gap-1">
      <button
        type="button"
        aria-expanded={historyOpen}
        aria-label="Toggle run history"
        onClick={onToggleOpen}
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
              onClick={onExportHistory}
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
              onChange={onImportHistoryFile}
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
                  onChange={(e) => onQueryChange(e.target.value)}
                  placeholder="Search script or summary..."
                  className="min-w-[140px] flex-1 rounded border border-slate-700 bg-slate-900 px-2 py-0.5 text-[10px] text-slate-200 placeholder:text-slate-500 focus:border-sky-400 focus:outline-none"
                />
                {(
                  [
                    {
                      key: "all",
                      label: `All (${history.length})`,
                      activeCls: "border-sky-400 bg-sky-900/60 text-sky-100",
                    },
                    {
                      key: "ok",
                      label: `OK (${historyOkCount})`,
                      activeCls: "border-emerald-400 bg-emerald-900/60 text-emerald-100",
                    },
                    {
                      key: "error",
                      label: `Error (${historyErrorCount})`,
                      activeCls: "border-rose-400 bg-rose-900/60 text-rose-100",
                    },
                  ] as const
                ).map(({ key, label, activeCls }) => (
                  <button
                    key={key}
                    type="button"
                    aria-label={`Filter history: ${key}`}
                    aria-pressed={historyStatusFilter === key}
                    onClick={() => onStatusFilterChange(key)}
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
                          onClick={() => onLoadScript(entry.script)}
                          className="rounded border border-slate-600/70 bg-slate-800 px-1.5 py-0.5 text-[10px] text-sky-200 hover:border-sky-400"
                        >
                          Load
                        </button>
                        <button
                          type="button"
                          aria-label={`Re-run history ${entry.id}`}
                          disabled={running}
                          onClick={() => onRerunScript(entry.script)}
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
                onClick={onClearHistory}
                className="self-start rounded border border-slate-600/70 bg-slate-800 px-2 py-0.5 text-[10px] text-rose-200 hover:border-rose-400"
              >
                Clear History
              </button>
            </>
          )}
        </div>
      )}
    </div>
  );
};
