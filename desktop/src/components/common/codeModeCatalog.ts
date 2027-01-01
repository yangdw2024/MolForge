import type { HostFunctionSpec, HostParamSpec } from "../../services/api";

const PARAM_TYPE_DEFAULTS: Record<string, string> = {
  string: "",
  int: "0",
  float: "0.0",
  bool: "false",
};

function defaultForType(paramType: string): string {
  return PARAM_TYPE_DEFAULTS[paramType] ?? "";
}

/**
 * Resolve the structured parameter list for a host function.
 *
 * Prefers the server-provided `spec.params`; when absent (older backends), it
 * falls back to parsing parameter names and types out of `spec.signature` and
 * supplies a safe default value for each.
 */
export function resolveFunctionParams(spec: HostFunctionSpec): HostParamSpec[] {
  if (spec.params && spec.params.length > 0) return spec.params;

  const open = spec.signature.indexOf("(");
  const close = spec.signature.indexOf(")", open < 0 ? 0 : open);
  if (open < 0 || close < 0 || close <= open) return [];

  const raw = spec.signature.slice(open + 1, close).trim();
  if (!raw) return [];

  const params: HostParamSpec[] = [];
  for (const part of raw.split(",")) {
    const colon = part.indexOf(":");
    const name = (colon < 0 ? part : part.slice(0, colon)).trim();
    if (!name) continue;
    const paramType = (colon < 0 ? "" : part.slice(colon + 1)).trim() || "string";
    params.push({
      name,
      param_type: paramType,
      default_value: defaultForType(paramType),
    });
  }
  return params;
}

/**
 * Render a raw parameter value as a legal Rhai literal for `paramType`.
 *
 * - `string` is JSON-escaped so quotes/backslashes/newlines are safe;
 * - `int` parses an integer (invalid input falls back to `0`);
 * - `float` parses a finite float (invalid input falls back to `0.0`);
 * - `bool` is normalised to `true` / `false`.
 */
export function formatRhaiLiteral(paramType: string, rawValue: string): string {
  switch (paramType) {
    case "int": {
      const n = parseInt(rawValue, 10);
      return Number.isFinite(n) ? String(n) : "0";
    }
    case "float": {
      const n = parseFloat(rawValue);
      return Number.isFinite(n) ? String(n) : "0.0";
    }
    case "bool":
      return rawValue === "true" ? "true" : "false";
    default:
      return JSON.stringify(rawValue);
  }
}

/**
 * Build a directly-executable Rhai call expression for `spec` using the
 * supplied raw parameter values (falling back to each parameter's default).
 */
export function buildParameterizedCall(
  spec: HostFunctionSpec,
  values: Record<string, string>
): string {
  const params = resolveFunctionParams(spec);
  const args = params.map((p) =>
    formatRhaiLiteral(p.param_type, values[p.name] ?? p.default_value)
  );
  return `${spec.name}(${args.join(", ")})`;
}

export const CODE_MODE_HISTORY_STORAGE_KEY = "molforge.codeMode.history.v1";
export const CODE_MODE_HISTORY_SCHEMA = "molforge.code_mode_history.v1";
export const CODE_MODE_HISTORY_LIMIT = 12;

export interface CodeModeHistoryEntry {
  id: string;
  script: string;
  ok: boolean;
  summary: string;
  timestamp: number;
}

export type CodeModeHistoryStatusFilter = "all" | "ok" | "error";

/** Filter Code Mode run history entries by status (all/ok/error) and case-insensitive text query. */
export function filterHistoryEntries(
  entries: CodeModeHistoryEntry[],
  statusFilter: CodeModeHistoryStatusFilter,
  query: string
): CodeModeHistoryEntry[] {
  const needle = query.trim().toLowerCase();
  return entries.filter((entry) => {
    if (statusFilter === "ok" && !entry.ok) return false;
    if (statusFilter === "error" && entry.ok) return false;
    if (!needle) return true;
    return (
      entry.script.toLowerCase().includes(needle) ||
      entry.summary.toLowerCase().includes(needle)
    );
  });
}

/**
 * Returns true for multiline molecular file payload arguments (`import_*` text/xml
 * and `screen_sdf` text) so the parameter form renders a `<textarea>` that preserves newlines.
 */
export function isMultilineParam(fnName: string, paramName: string): boolean {
  if (
    (fnName === "screen_sdf" ||
      fnName === "load_sdf_record" ||
      fnName === "export_sdf_subset") &&
    paramName === "text"
  ) {
    return true;
  }
  return fnName.startsWith("import_") && (paramName === "text" || paramName === "xml");
}

/** Maximum local file size (512 KiB) accepted into a Code Mode multiline parameter form. */
export const CODE_MODE_PARAM_FILE_MAX_BYTES = 512 * 1024;

/** Return a focused `accept` file-extension list for a multiline molecular payload function. */
export function multilineParamFileAccept(fnName: string): string {
  if (
    fnName === "screen_sdf" ||
    fnName === "load_sdf_record" ||
    fnName === "export_sdf_subset"
  ) {
    return ".sdf,.mol,.sd,.txt";
  }
  if (fnName === "import_xyz") return ".xyz,.txt";
  if (fnName === "import_mol") return ".mol,.sdf,.txt";
  if (fnName === "import_pdb") return ".pdb,.ent,.txt";
  if (fnName === "import_cdxml") return ".cdxml,.xml,.txt";
  return ".sdf,.mol,.xyz,.pdb,.cdxml,.xml,.txt";
}

/** Common binary file extensions rejected fail-closed before reading into a text parameter form. */
export const DISALLOWED_PARAM_BINARY_EXTENSIONS = new Set([
  ".png",
  ".jpg",
  ".jpeg",
  ".gif",
  ".webp",
  ".bmp",
  ".ico",
  ".pdf",
  ".zip",
  ".gz",
  ".tar",
  ".7z",
  ".rar",
  ".exe",
  ".dll",
  ".so",
  ".dylib",
  ".wasm",
  ".bin",
  ".mp4",
  ".mov",
  ".mp3",
  ".wav",
  ".docx",
  ".xlsx",
  ".pptx",
  ".cdx",
]);

/** Validate a local file before reading it into a Code Mode multiline parameter textarea. */
export function validateMultilineParamFile(file: {
  name: string;
  size: number;
}): string | null {
  const dotIdx = file.name.lastIndexOf(".");
  const ext = dotIdx >= 0 ? file.name.slice(dotIdx).toLowerCase() : "";
  if (ext && DISALLOWED_PARAM_BINARY_EXTENSIONS.has(ext)) {
    return `Unsupported binary file "${file.name}" (${ext}). Drop or load a plain-text chemical file (.sdf, .xyz, .mol, .pdb, .cdxml).`;
  }
  if (file.size <= 0) {
    return `Selected file "${file.name}" is empty.`;
  }
  if (file.size > CODE_MODE_PARAM_FILE_MAX_BYTES) {
    return `Selected file "${file.name}" exceeds the 512 KB parameter limit.`;
  }
  return null;
}

/** Replace a trailing screen_sdf call with a one-record load call. */
export function buildLoadSdfRecordScript(
  script: string,
  recordIndex: number
): string | null {
  if (!Number.isInteger(recordIndex) || recordIndex < 1) return null;
  const match = script.match(
    /screen_sdf\(\s*([^,\n]+?)\s*,\s*[^)\n]+\)\s*;?\s*$/
  );
  if (!match || match.index === undefined) return null;
  return `${script.slice(0, match.index)}load_sdf_record(${match[1].trim()}, ${recordIndex})`;
}

/** Replace a trailing screen_sdf call with an ordered, deduplicated export_sdf_subset call. */
export function buildExportSdfSubsetScript(
  script: string,
  recordIndices: number[]
): string | null {
  const seen = new Set<number>();
  const valid: number[] = [];
  for (const idx of recordIndices) {
    if (Number.isInteger(idx) && idx >= 1 && !seen.has(idx)) {
      seen.add(idx);
      valid.push(idx);
    }
  }
  if (valid.length === 0) return null;
  const match = script.match(
    /screen_sdf\(\s*([^,\n]+?)\s*,\s*[^)\n]+\)\s*;?\s*$/
  );
  if (!match || match.index === undefined) return null;
  return `${script.slice(0, match.index)}export_sdf_subset(${match[1].trim()}, ${JSON.stringify(valid.join(","))})`;
}

function sanitizeHistoryEntries(
  raw: unknown,
  limit = CODE_MODE_HISTORY_LIMIT
): CodeModeHistoryEntry[] {
  if (!Array.isArray(raw)) return [];
  const cap = Math.max(1, Math.floor(limit));
  const out: CodeModeHistoryEntry[] = [];
  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const rec = item as Record<string, unknown>;
    const script = typeof rec.script === "string" ? rec.script : "";
    if (!script.trim()) continue;
    const ok = typeof rec.ok === "boolean" ? rec.ok : false;
    const summary = typeof rec.summary === "string" ? rec.summary.slice(0, 160) : "";
    const timestamp =
      typeof rec.timestamp === "number" && Number.isFinite(rec.timestamp)
        ? rec.timestamp
        : Date.now();
    const id =
      typeof rec.id === "string" && rec.id.trim()
        ? rec.id
        : `${timestamp.toString(36)}-${out.length}`;
    out.push({ id, script, ok, summary, timestamp });
    if (out.length >= cap) break;
  }
  return out;
}

function resolveDefaultStorage(): Storage | null {
  try {
    return typeof globalThis !== "undefined" && "localStorage" in globalThis
      ? globalThis.localStorage
      : null;
  } catch {
    return null;
  }
}

/** Load and validate persisted Code Mode run history without throwing on corrupt/blocked storage. */
export function loadPersistedHistory(
  storage?: Pick<Storage, "getItem"> | null,
  limit = CODE_MODE_HISTORY_LIMIT
): CodeModeHistoryEntry[] {
  const store = storage === undefined ? resolveDefaultStorage() : storage;
  if (!store) return [];
  try {
    const raw = store.getItem(CODE_MODE_HISTORY_STORAGE_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    return sanitizeHistoryEntries(parsed, limit);
  } catch {
    return [];
  }
}

/** Persist Code Mode run history safely, ignoring storage quota or privacy-mode errors. */
export function savePersistedHistory(
  entries: CodeModeHistoryEntry[],
  storage?: Pick<Storage, "setItem"> | null
): void {
  const store = storage === undefined ? resolveDefaultStorage() : storage;
  if (!store) return;
  try {
    store.setItem(
      CODE_MODE_HISTORY_STORAGE_KEY,
      JSON.stringify(entries.slice(0, CODE_MODE_HISTORY_LIMIT))
    );
  } catch {
    // Ignore storage quota or security errors in restricted environments.
  }
}

/** Serialize Code Mode history into a versioned JSON pack for reproducible export. */
export function serializeHistoryPack(entries: CodeModeHistoryEntry[]): string {
  return JSON.stringify(
    {
      schema: CODE_MODE_HISTORY_SCHEMA,
      exported_at: new Date().toISOString(),
      entries: entries.slice(0, CODE_MODE_HISTORY_LIMIT),
    },
    null,
    2
  );
}

/** Fail-closed parser for imported Code Mode history JSON packs. */
export function parseHistoryPack(
  rawJson: string,
  limit = CODE_MODE_HISTORY_LIMIT
): { ok: true; entries: CodeModeHistoryEntry[] } | { ok: false; error: string } {
  let parsed: unknown;
  try {
    parsed = JSON.parse(rawJson);
  } catch {
    return { ok: false, error: "Invalid JSON syntax in history pack." };
  }
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
    return { ok: false, error: "History pack must be a JSON object." };
  }
  const obj = parsed as Record<string, unknown>;
  if (obj.schema !== CODE_MODE_HISTORY_SCHEMA) {
    return {
      ok: false,
      error: `Unsupported history pack schema: expected ${CODE_MODE_HISTORY_SCHEMA}.`,
    };
  }
  if (!Array.isArray(obj.entries)) {
    return { ok: false, error: "History pack is missing an entries array." };
  }
  const entries = sanitizeHistoryEntries(obj.entries, limit);
  if (entries.length === 0) {
    return { ok: false, error: "History pack contains no valid script entries." };
  }
  return { ok: true, entries };
}

function isPlainRecord(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

/** Escape a single cell value according to RFC-4180 CSV rules. */
export function escapeCsvCell(value: unknown): string {
  if (value === null || value === undefined) return "";
  const raw =
    typeof value === "string"
      ? value
      : typeof value === "number" || typeof value === "boolean"
        ? String(value)
        : JSON.stringify(value);
  if (/[",\r\n]/.test(raw)) {
    return `"${raw.replace(/"/g, '""')}"`;
  }
  return raw;
}

/**
 * Extract tabular rows from a Code Mode output value (supports both `screen_sdf`
 * `{ rows: [...] }` payloads and direct arrays of plain objects).
 */
export function extractTabularRows(value: unknown): Record<string, unknown>[] | null {
  let candidate: unknown = null;
  if (Array.isArray(value)) {
    candidate = value;
  } else if (isPlainRecord(value) && Array.isArray(value.rows)) {
    candidate = value.rows;
  }
  if (!Array.isArray(candidate) || candidate.length === 0) return null;
  if (!candidate.every((item) => isPlainRecord(item))) return null;
  return candidate;
}

export interface CodeModeTableModel {
  columns: string[];
  rows: Record<string, unknown>[];
}

export type TableSortDirection = "asc" | "desc";

/**
 * Extract a deterministic column-union table model from a Code Mode output value
 * (`screen_sdf` `{ rows: [...] }` or a direct array of plain objects).
 */
export function extractTableModel(value: unknown): CodeModeTableModel | null {
  const rows = extractTabularRows(value);
  if (!rows) return null;

  const columns: string[] = [];
  const seen = new Set<string>();
  for (const row of rows) {
    for (const key of Object.keys(row)) {
      if (!seen.has(key)) {
        seen.add(key);
        columns.push(key);
      }
    }
  }
  if (columns.length === 0) return null;
  return { columns, rows };
}

/**
 * Deterministically sort table rows by a column without mutating the input array.
 * Null/undefined cells always sort to the end regardless of direction.
 */
export function sortTableRows(
  rows: Record<string, unknown>[],
  column: string,
  direction: TableSortDirection
): Record<string, unknown>[] {
  const factor = direction === "asc" ? 1 : -1;
  return rows
    .map((row, idx) => ({ row, idx }))
    .sort((a, b) => {
      const av = a.row[column];
      const bv = b.row[column];
      const aMissing = av === null || av === undefined;
      const bMissing = bv === null || bv === undefined;
      if (aMissing && bMissing) return a.idx - b.idx;
      if (aMissing) return 1;
      if (bMissing) return -1;

      if (typeof av === "number" && typeof bv === "number" && Number.isFinite(av) && Number.isFinite(bv)) {
        if (av !== bv) return (av - bv) * factor;
        return a.idx - b.idx;
      }
      if (typeof av === "boolean" && typeof bv === "boolean") {
        if (av !== bv) return (Number(av) - Number(bv)) * factor;
        return a.idx - b.idx;
      }
      const as = typeof av === "string" ? av : JSON.stringify(av);
      const bs = typeof bv === "string" ? bv : JSON.stringify(bv);
      const cmp = as.localeCompare(bs, undefined, { numeric: true, sensitivity: "base" });
      return cmp !== 0 ? cmp * factor : a.idx - b.idx;
    })
    .map((item) => item.row);
}

/** Format a single cell value concisely for inline table preview. */
export function formatTableCell(value: unknown): string {
  if (value === null || value === undefined) return "—";
  if (typeof value === "boolean") return value ? "true" : "false";
  if (typeof value === "number") {
    if (!Number.isFinite(value)) return String(value);
    return Number.isInteger(value) ? String(value) : Number(value.toFixed(3)).toString();
  }
  if (typeof value === "string") return value;
  return JSON.stringify(value);
}

/**
 * Filter table rows by a case-insensitive keyword across all cell values and an
 * optional `passedOnly` toggle (`row.ok === true`). Never mutates the input array.
 */
export function filterTableRows(
  rows: Record<string, unknown>[],
  query: string,
  passedOnly: boolean
): Record<string, unknown>[] {
  const q = query.trim().toLowerCase();
  if (!q && !passedOnly) return rows;
  return rows.filter((row) => {
    if (passedOnly && row.ok !== true) return false;
    if (!q) return true;
    return Object.values(row).some((val) => {
      if (val === null || val === undefined) return false;
      const text =
        typeof val === "string"
          ? val
          : typeof val === "number" || typeof val === "boolean"
            ? String(val)
            : JSON.stringify(val);
      return text.toLowerCase().includes(q);
    });
  });
}

/** Serialize an explicit `(columns, rows)` table slice into RFC-4180 CSV. */
export function serializeTableCsv(
  columns: string[],
  rows: Record<string, unknown>[]
): string {
  const lines: string[] = [columns.map((c) => escapeCsvCell(c)).join(",")];
  for (const row of rows) {
    lines.push(columns.map((col) => escapeCsvCell(row[col])).join(","));
  }
  return `${lines.join("\r\n")}\r\n`;
}

/** Serialize tabular Code Mode output (`screen_sdf` rows or object array) into RFC-4180 CSV. */
export function serializeOutputCsv(value: unknown): string | null {
  const table = extractTableModel(value);
  if (!table) return null;
  return serializeTableCsv(table.columns, table.rows);
}

/** Serialize an explicit table row slice into newline-delimited JSON (JSONL / NDJSON). */
export function serializeTableJsonl(rows: Record<string, unknown>[]): string {
  if (rows.length === 0) return "";
  return `${rows.map((row) => JSON.stringify(row)).join("\n")}\n`;
}

/** Serialize tabular Code Mode output (`screen_sdf` rows or object array) into JSONL / NDJSON. */
export function serializeOutputJsonl(value: unknown): string | null {
  const rows = extractTabularRows(value);
  if (!rows) return null;
  return serializeTableJsonl(rows);
}
