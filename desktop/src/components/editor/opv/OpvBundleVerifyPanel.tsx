import React from "react";
import { AlertTriangle, CheckCircle2 } from "lucide-react";
import type { BundleVerificationReport } from "../../../services/api";

export function classifyBundleErrorTag(msg: string): string {
  const lower = msg.toLowerCase();
  if (lower.includes("no verifiable artifact")) return "EMPTY";
  if (lower.includes("sha256") || lower.includes("digest")) return "DIGEST";
  if (lower.includes("schema")) return "SCHEMA";
  if (lower.includes("escaping") || lower.includes("illegal") || lower.includes("path")) return "PATH";
  if (lower.includes("json") || lower.includes("parse")) return "JSON";
  return "ERROR";
}

export function formatBundleVerificationMarkdown(report: BundleVerificationReport): string {
  const lines: string[] = [
    "# MolForge OPV Bundle Verification Report",
    "",
    `- Status: ${report.ok ? "PASS" : "FAIL"}`,
    `- Bundle Dir: \`${report.bundle_dir}\``,
    `- Checked Files: ${report.checked_files} | Mismatches: ${report.mismatches} | Missing: ${report.missing_files}`,
    `- Schemas: ${report.schema_versions.length > 0 ? report.schema_versions.join(", ") : "none"}`,
  ];

  const failedChecks = report.checks.filter((c) => c.status !== "ok");
  if (failedChecks.length > 0) {
    lines.push("", "## Failed Artifact Checks");
    for (const c of failedChecks) {
      lines.push(`- \`${c.path}\`: ${c.status}`);
    }
  }

  if (report.errors.length > 0) {
    lines.push("", "## Manifest & Protocol Errors");
    for (const err of report.errors) {
      lines.push(`- [${classifyBundleErrorTag(err)}] ${err}`);
    }
  }

  return lines.join("\n");
}

export interface OpvBundleVerifyPanelProps {
  report: BundleVerificationReport;
  copyStatus: string | null;
  onCopyReport: (format: "markdown" | "json") => void;
}

export const OpvBundleVerifyPanel: React.FC<OpvBundleVerifyPanelProps> = ({
  report,
  copyStatus,
  onCopyReport,
}) => {
  const unreadableChecks = report.checks.filter(
    (c) => c.status !== "ok" && c.status !== "mismatch" && c.status !== "missing"
  );

  return (
    <div
      className="p-2.5 rounded-lg border space-y-1 text-[10.5px] mono-num"
      style={{
        borderColor: report.ok
          ? "rgba(52,211,153,0.4)"
          : "rgba(251,113,133,0.45)",
        backgroundColor: report.ok
          ? "rgba(16,185,129,0.10)"
          : "rgba(244,63,94,0.10)",
      }}
    >
      <div className="flex items-start gap-1.5">
        {report.ok ? (
          <CheckCircle2 size={13} style={{ color: "#34d399", marginTop: 1 }} />
        ) : (
          <AlertTriangle size={13} style={{ color: "#f87171", marginTop: 1 }} />
        )}
        <div className="space-y-1">
          <div className={report.ok ? "text-emerald-300" : "text-red-300"}>
            {report.ok
              ? `SHA-256 溯源通过 · 已核验 ${report.checked_files} 个文件`
              : `溯源异常 · ${report.mismatches} 处不匹配 / ${report.missing_files} 处缺失`}
          </div>
          <div>核验目录: {report.bundle_dir}</div>
          <div className="flex flex-wrap gap-1">
            {report.schema_versions.map((schema) => (
              <span
                key={schema}
                className="rounded border px-1.5 py-0.5"
                style={{ borderColor: "var(--border-subtle)" }}
              >
                {schema}
              </span>
            ))}
          </div>
          {!report.ok && (
            <>
              <div
                aria-label="OPV bundle failure summary"
                className="flex flex-wrap gap-1 pt-0.5 text-[10px]"
              >
                {report.checked_files === 0 && (
                  <span className="rounded border border-rose-400/50 bg-rose-500/15 px-1.5 py-0.5 text-rose-200">
                    无有效核验制品 (0 文件)
                  </span>
                )}
                {unreadableChecks.length > 0 && (
                  <span className="rounded border border-amber-400/50 bg-amber-500/15 px-1.5 py-0.5 text-amber-200">
                    {unreadableChecks.length} 处不可读/畸形摘要
                  </span>
                )}
                {report.errors.length > 0 && (
                  <span className="rounded border border-rose-400/50 bg-rose-500/15 px-1.5 py-0.5 text-rose-200">
                    {report.errors.length} 项清单/协议错误
                  </span>
                )}
              </div>
              <div className="text-red-400/90 space-y-0.5">
                {report.checks
                  .filter((c) => c.status !== "ok")
                  .map((c, idx) => (
                    <div key={`${c.path}:${c.status}:${idx}`}>
                      {c.path} →{" "}
                      {c.status === "mismatch"
                        ? "SHA-256 不匹配"
                        : c.status === "missing"
                          ? "文件缺失"
                          : "不可读/畸形摘要或非法路径"}
                    </div>
                  ))}
                {report.errors.map((e, idx) => (
                  <div key={`${e}:${idx}`} className="flex items-start gap-1">
                    <span className="shrink-0 rounded border border-rose-400/40 bg-rose-500/10 px-1 text-[9px] font-semibold text-rose-200">
                      {classifyBundleErrorTag(e)}
                    </span>
                    <span>{e}</span>
                  </div>
                ))}
              </div>
            </>
          )}
          <div className="flex flex-wrap items-center gap-1.5 pt-1">
            <button
              type="button"
              aria-label="Copy bundle report as Markdown"
              onClick={() => onCopyReport("markdown")}
              className="rounded border px-1.5 py-0.5 text-[10px] hover:opacity-90"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              复制 Markdown
            </button>
            <button
              type="button"
              aria-label="Copy bundle report as JSON"
              onClick={() => onCopyReport("json")}
              className="rounded border px-1.5 py-0.5 text-[10px] hover:opacity-90"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              复制 JSON
            </button>
            {copyStatus && (
              <span role="status" className="text-[10px] text-sky-300">
                {copyStatus}
              </span>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
