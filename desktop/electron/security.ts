import path from "node:path";

export const ALLOWED_READ_EXTENSIONS = new Set([
  ".mforge",
  ".pdb",
  ".xyz",
  ".mol",
  ".sdf",
  ".cif",
  ".mol2",
  ".log",
  ".fchk",
  ".fch",
  ".cub",
  ".cube",
  ".wfn",
  ".wfx",
  ".molden",
  ".gjf",
  ".in",
  ".smi",
  ".csv",
  ".json",
]);

export const ALLOWED_WRITE_EXTENSIONS = new Set([
  ".mforge",
  ".pdb",
  ".xyz",
  ".mol",
  ".gjf",
  ".in",
  ".csv",
  ".json",
  ".md",
  ".svg",
  ".png",
  ".xlsx",
  ".zip",
]);

export function sanitizeFilePath(
  rawPath: unknown,
  allowedExtensions: Set<string> = ALLOWED_WRITE_EXTENSIONS
): { ok: true; resolved: string } | { ok: false; error: string } {
  if (typeof rawPath !== "string") {
    return { ok: false, error: "文件路径必须为字符串" };
  }
  const trimmed = rawPath.trim();
  if (!trimmed || trimmed.includes("\0")) {
    return { ok: false, error: "非法或空文件路径" };
  }
  // Drive-letter paths (C:\ or C:/) are always interpreted with Windows semantics,
  // so validation behaves identically on every host OS (Windows is the identity
  // mapping: path === path.win32 there). Other paths use the host's native rules.
  const isDriveLetterPath = /^[A-Za-z]:[\\/]/.test(trimmed);
  const pathApi = isDriveLetterPath ? path.win32 : path;
  if (!pathApi.isAbsolute(trimmed)) {
    return { ok: false, error: "仅允许绝对路径操作" };
  }
  const parts = trimmed.split(/[\\/]+/);
  if (parts.includes("..")) {
    return { ok: false, error: "禁止路径穿越段 (..)" };
  }
  const resolved = pathApi.resolve(trimmed);
  const lowerResolved = resolved.toLowerCase();
  if (
    lowerResolved.startsWith("c:\\windows") ||
    lowerResolved.startsWith("c:\\program files")
  ) {
    return { ok: false, error: "禁止写入受保护系统目录" };
  }
  const ext = pathApi.extname(resolved).toLowerCase();
  if (!allowedExtensions.has(ext)) {
    return { ok: false, error: `不支持的扩展名: ${ext || "(无扩展名)"}` };
  }
  return { ok: true, resolved };
}

export function isAllowedExternalUrl(rawUrl: unknown): boolean {
  if (typeof rawUrl !== "string") return false;
  try {
    const parsed = new URL(rawUrl.trim());
    return parsed.protocol === "https:";
  } catch {
    return false;
  }
}

export function buildDesktopCsp(isDev: boolean, bridgePort = 18765): string {
  const safePort =
    Number.isInteger(bridgePort) && bridgePort > 0 && bridgePort < 65536
      ? bridgePort
      : 18765;
  const bridgeOrigin = `http://127.0.0.1:${safePort}`;
  if (isDev) {
    return [
      "default-src 'self'",
      "script-src 'self' 'unsafe-inline' 'unsafe-eval'",
      "style-src 'self' 'unsafe-inline'",
      "img-src 'self' data: blob:",
      "font-src 'self' data:",
      `connect-src 'self' ${bridgeOrigin} http://127.0.0.1:5178 ws://127.0.0.1:5178`,
      "object-src 'none'",
      "frame-ancestors 'none'",
    ].join("; ");
  }
  return [
    "default-src 'self'",
    "script-src 'self'",
    "style-src 'self' 'unsafe-inline'",
    "img-src 'self' data: blob:",
    "font-src 'self' data:",
    `connect-src 'self' ${bridgeOrigin}`,
    "object-src 'none'",
    "base-uri 'self'",
    "frame-ancestors 'none'",
  ].join("; ");
}
