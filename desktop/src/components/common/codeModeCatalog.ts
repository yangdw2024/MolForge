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
