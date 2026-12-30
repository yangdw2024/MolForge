import React, { useEffect, useMemo, useState } from "react";
import { molApi, type HostFunctionSpec } from "../../services/api";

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
  const [script, setScript] = useState<string>(CODE_MODE_RECIPES[0].script);
  const [running, setRunning] = useState(false);
  const [outputJson, setOutputJson] = useState<string>("");
  const [logs, setLogs] = useState<string[]>([]);
  const [activeSummary, setActiveSummary] = useState<string>("");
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

  const handleRun = async () => {
    setRunning(true);
    setDiagnostic(null);
    try {
      const res = await molApi.evalCodeMode(script);
      if (!res.ok && res.diagnostic) {
        setDiagnostic(res.diagnostic);
        setOutputJson("");
        setLogs(res.diagnostic.logs ?? []);
      } else {
        setOutputJson(JSON.stringify(res.value ?? null, null, 2));
        setLogs(res.logs ?? []);
        if (res.active_molecule) {
          setActiveSummary(
            `${res.active_molecule.name} (${res.active_molecule.formula}) · ${res.active_molecule.atom_count} atoms`
          );
        }
        onDocumentMutated?.();
      }
    } catch (err) {
      setDiagnostic({
        code: "REQUEST_ERROR",
        message: err instanceof Error ? err.message : String(err),
        line: null,
        column: null,
        how_to_fix: "Ensure molforge-server is running and reachable.",
      });
    } finally {
      setRunning(false);
    }
  };

  const handleInsert = (spec: HostFunctionSpec) => {
    const template = functionCallTemplate(spec);
    setScript((prev) => (prev.trim() ? `${prev}\n${template}` : template));
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
      e.preventDefault();
      void handleRun();
    }
  };

  const clearOutput = () => {
    setOutputJson("");
    setLogs([]);
    setDiagnostic(null);
    setActiveSummary("");
  };

  return (
    <section
      aria-label="Rhai Code Mode Console"
      className="flex flex-col gap-2 rounded-lg border border-slate-700/60 bg-slate-900/80 p-3 text-xs text-slate-100"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="font-semibold text-sky-300">
          Code Mode (Rhai · 33 Host Fns)
        </span>
        <div className="flex flex-wrap gap-1">
          {CODE_MODE_RECIPES.map((r) => (
            <button
              key={r.id}
              type="button"
              onClick={() => setScript(r.script)}
              className="rounded border border-slate-600/70 bg-slate-800 px-2 py-0.5 text-[11px] hover:border-sky-400"
            >
              {r.label}
            </button>
          ))}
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
              {filtered.map((fn) => (
                <li key={fn.name}>
                  <button
                    type="button"
                    aria-label={`Insert ${fn.name}`}
                    onClick={() => handleInsert(fn)}
                    className="w-full rounded border border-slate-700/60 bg-slate-900 px-2 py-1 text-left hover:border-sky-400"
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
                </li>
              ))}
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
        onChange={(e) => setScript(e.target.value)}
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

      {diagnostic && (
        <div
          role="alert"
          className="rounded border border-rose-500/60 bg-rose-950/60 p-2 text-rose-200"
        >
          <div className="font-semibold">
            {diagnostic.code}
            {diagnostic.line != null ? ` (line ${diagnostic.line})` : ""}
          </div>
          <div className="mt-0.5 font-mono text-[11px]">{diagnostic.message}</div>
          <div className="mt-1 text-[11px] text-amber-200">
            Fix: {diagnostic.how_to_fix}
          </div>
        </div>
      )}

      {outputJson && (
        <pre
          aria-label="Code Mode Output"
          className="max-h-48 overflow-auto rounded border border-slate-700/70 bg-slate-950 p-2 font-mono text-[11px] text-sky-100"
        >
          {outputJson}
        </pre>
      )}

      {logs.length > 0 && (
        <pre
          aria-label="Code Mode Logs"
          className="max-h-24 overflow-auto rounded border border-slate-800 bg-slate-950/70 p-2 font-mono text-[11px] text-slate-300"
        >
          {logs.join("\n")}
        </pre>
      )}
    </section>
  );
};
