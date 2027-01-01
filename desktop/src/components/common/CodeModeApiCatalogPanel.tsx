import React, { useMemo, useState } from "react";
import type { HostFunctionSpec } from "../../services/api";
import {
  buildParameterizedCall,
  isMultilineParam,
  multilineParamFileAccept,
  resolveFunctionParams,
  validateMultilineParamFile,
} from "./codeModeCatalog";

export const CODE_MODE_CATALOG_CATEGORIES = [
  "inspect",
  "build",
  "edit",
  "geometry",
  "export",
  "qc",
] as const;

/** Derive a click-to-insert call template from a catalogue signature. */
export function functionCallTemplate(spec: HostFunctionSpec): string {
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

export interface CodeModeApiCatalogPanelProps {
  catalog: HostFunctionSpec[] | null;
  running: boolean;
  onInsertSnippet: (snippet: string) => void;
  onRunCall: (call: string) => void;
}

export const CodeModeApiCatalogPanel: React.FC<CodeModeApiCatalogPanelProps> = ({
  catalog,
  running,
  onInsertSnippet,
  onRunCall,
}) => {
  const [catalogOpen, setCatalogOpen] = useState(false);
  const [filterText, setFilterText] = useState("");
  const [filterCategory, setFilterCategory] = useState<string>("all");

  // Parameterized call form (one function configured at a time).
  const [configured, setConfigured] = useState<HostFunctionSpec | null>(null);
  const [configuredValues, setConfiguredValues] = useState<Record<string, string>>({});
  const [paramFileStatus, setParamFileStatus] = useState<{
    paramName: string;
    type: "ok" | "error";
    message: string;
  } | null>(null);
  const [dragActiveParam, setDragActiveParam] = useState<string | null>(null);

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

  const handleInsert = (spec: HostFunctionSpec) => {
    onInsertSnippet(functionCallTemplate(spec));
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
    onInsertSnippet(buildParameterizedCall(configured, configuredValues));
  };

  const handleRunCall = () => {
    if (!configured) return;
    onRunCall(buildParameterizedCall(configured, configuredValues));
  };

  return (
    <>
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
              {CODE_MODE_CATALOG_CATEGORIES.map((c) => (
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
    </>
  );
};
