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

/**
 * Returns true for multiline molecular file payload arguments (`import_*` text/xml
 * and `screen_sdf` text) so the parameter form renders a `<textarea>` that preserves newlines.
 */
export function isMultilineParam(fnName: string, paramName: string): boolean {
  if (fnName === "screen_sdf" && paramName === "text") return true;
  return fnName.startsWith("import_") && (paramName === "text" || paramName === "xml");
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
