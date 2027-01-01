import React from "react";
import {
  formatTableCell,
  type CodeModeTableModel,
  type TableSortDirection,
} from "./codeModeCatalog";

export interface CodeModeCopyFeedback {
  target: "output" | "diagnostic" | "logs";
  message: string;
}

export interface CodeModeOutputPanelProps {
  outputJson: string;
  outputTable: CodeModeTableModel | null;
  outputViewMode: "table" | "json";
  filteredTableRows: Record<string, unknown>[];
  sortedTableRows: Record<string, unknown>[];
  sortState: {
    column: string;
    direction: TableSortDirection;
  } | null;
  tableFilterText: string;
  tablePassedOnly: boolean;
  hasOkColumn: boolean;
  canLoadSdfRows: boolean;
  hasOutputCsv: boolean;
  hasOutputJsonl: boolean;
  hasExportSdfSubset: boolean;
  running: boolean;
  logs: string[];
  copyFeedback: CodeModeCopyFeedback | null;
  onViewModeChange: (mode: "table" | "json") => void;
  onCopyOutput: () => void;
  onExportOutputJson: () => void;
  onExportOutputCsv: () => void;
  onExportOutputJsonl: () => void;
  onExportOutputSdf: () => void;
  onTableFilterTextChange: (text: string) => void;
  onTogglePassedOnly: () => void;
  onClearTableFilter: () => void;
  onToggleSort: (column: string) => void;
  onLoadSdfRow: (row: Record<string, unknown>) => void;
  onCopyLogs: () => void;
  onClearLogs: () => void;
}

export const CodeModeOutputPanel: React.FC<CodeModeOutputPanelProps> = ({
  outputJson,
  outputTable,
  outputViewMode,
  filteredTableRows,
  sortedTableRows,
  sortState,
  tableFilterText,
  tablePassedOnly,
  hasOkColumn,
  canLoadSdfRows,
  hasOutputCsv,
  hasOutputJsonl,
  hasExportSdfSubset,
  running,
  logs,
  copyFeedback,
  onViewModeChange,
  onCopyOutput,
  onExportOutputJson,
  onExportOutputCsv,
  onExportOutputJsonl,
  onExportOutputSdf,
  onTableFilterTextChange,
  onTogglePassedOnly,
  onClearTableFilter,
  onToggleSort,
  onLoadSdfRow,
  onCopyLogs,
  onClearLogs,
}) => {
  return (
    <>
      {outputJson && (
        <div className="flex flex-col gap-1">
          <div className="flex items-center justify-between gap-1.5">
            {outputTable ? (
              <div className="flex items-center gap-1" role="group" aria-label="Output View Mode">
                <button
                  type="button"
                  aria-label="Show Table Output"
                  aria-pressed={outputViewMode === "table"}
                  onClick={() => onViewModeChange("table")}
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
                  onClick={() => onViewModeChange("json")}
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
                onClick={onCopyOutput}
                className="rounded border border-sky-700/70 bg-sky-950/60 px-2 py-0.5 text-[10px] font-medium text-sky-200 hover:bg-sky-900/70"
              >
                Copy Output
              </button>
              <button
                type="button"
                aria-label="Export Output JSON"
                onClick={onExportOutputJson}
                className="rounded border border-slate-700 bg-slate-800/80 px-2 py-0.5 text-[10px] font-medium text-slate-200 hover:bg-slate-700"
              >
                Export JSON
              </button>
              {hasOutputCsv && (
                <button
                  type="button"
                  aria-label="Export Output CSV"
                  onClick={onExportOutputCsv}
                  className="rounded border border-emerald-700/70 bg-emerald-950/60 px-2 py-0.5 text-[10px] font-medium text-emerald-200 hover:bg-emerald-900/70"
                >
                  Export CSV
                </button>
              )}
              {hasOutputJsonl && (
                <button
                  type="button"
                  aria-label="Export Output JSONL"
                  onClick={onExportOutputJsonl}
                  className="rounded border border-amber-700/70 bg-amber-950/60 px-2 py-0.5 text-[10px] font-medium text-amber-200 hover:bg-amber-900/70"
                >
                  Export JSONL
                </button>
              )}
              {hasExportSdfSubset && (
                <button
                  type="button"
                  aria-label="Export Screened SDF Subset"
                  disabled={running}
                  onClick={onExportOutputSdf}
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
                  onChange={(e) => onTableFilterTextChange(e.target.value)}
                  placeholder="Filter rows…"
                  aria-label="Filter table rows"
                  className="min-w-0 flex-1 rounded border border-slate-700/80 bg-slate-900 px-2 py-0.5 text-[11px] text-slate-200 placeholder:text-slate-500 focus:border-sky-500 focus:outline-none"
                />
                {hasOkColumn && (
                  <button
                    type="button"
                    aria-label="Filter passed rows only"
                    aria-pressed={tablePassedOnly}
                    onClick={onTogglePassedOnly}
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
                    onClick={onClearTableFilter}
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
                              onClick={() => onToggleSort(col)}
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
                                  onClick={() => onLoadSdfRow(row)}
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
                onClick={onCopyLogs}
                className="rounded border border-slate-700 bg-slate-900 px-2 py-0.5 text-[11px] text-slate-200 hover:bg-slate-800"
              >
                Copy Logs
              </button>
              <button
                type="button"
                aria-label="Clear Logs"
                onClick={onClearLogs}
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
    </>
  );
};
