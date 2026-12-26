import React from "react";
import { AlertTriangle, CheckCircle2, Info, Lock, RefreshCw, ShieldAlert, Wand2, X } from "lucide-react";
import type { LintIssue, LintReport } from "../../types/studio";

interface LinterPanelProps {
  open: boolean;
  onClose: () => void;
  report: LintReport | null;
  loading?: boolean;
  onRefresh: () => void;
  onDeClash: () => void;
  onAlignLocks: () => void;
  onFixIssue: (issue: LintIssue) => void;
  onJumpToAtoms: (atomIds: number[]) => void;
}

export const LinterPanel: React.FC<LinterPanelProps> = ({
  open,
  onClose,
  report,
  loading = false,
  onRefresh,
  onDeClash,
  onAlignLocks,
  onFixIssue,
  onJumpToAtoms,
}) => {
  if (!open) return null;

  return (
    <div
      data-testid="linter-panel"
      className="absolute right-2.5 bottom-12 z-30 w-80 max-h-[380px] flex flex-col rounded-2xl border shadow-2xl backdrop-blur-2xl overflow-hidden"
      style={{
        backgroundColor: "color-mix(in srgb, var(--bg-secondary) 96%, transparent)",
        borderColor: "var(--border-subtle)",
        boxShadow: "0 18px 48px rgba(0, 0, 0, 0.45)",
      }}
    >
      <div className="px-3 py-2 border-b border-[var(--border-subtle)] flex items-center justify-between gap-2">
        <div className="flex items-center gap-1.5 text-[12px] font-semibold text-[var(--text-primary)]">
          <ShieldAlert size={14} style={{ color: report?.ok ? "#10B981" : "#F59E0B" }} />
          <span>16 类化学体检 Linter</span>
        </div>
        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={onRefresh}
            className="w-6 h-6 rounded-md flex items-center justify-center hover:bg-[var(--bg-tertiary)] cursor-pointer"
            title="重新检测"
          >
            <RefreshCw size={12} className={loading ? "animate-spin" : ""} />
          </button>
          <button
            type="button"
            onClick={onClose}
            className="w-6 h-6 rounded-md flex items-center justify-center hover:bg-[var(--bg-tertiary)] cursor-pointer"
            title="关闭"
          >
            <X size={13} />
          </button>
        </div>
      </div>

      {/* Primary Action Strip */}
      <div className="px-2.5 py-2 border-b border-[var(--border-subtle)] flex items-center gap-1.5 bg-[var(--bg-primary)]/40">
        <button
          type="button"
          onClick={onDeClash}
          className="studio-btn flex-1 !h-7 !text-[11px] flex items-center justify-center gap-1"
          title="锁定全部芳环与构象锁，仅旋转柔性脂肪侧链消红点"
        >
          <Wand2 size={12} style={{ color: "var(--accent-primary)" }} />
          <span>脂肪链消红点</span>
        </button>
        <button
          type="button"
          onClick={onAlignLocks}
          className="studio-btn flex-1 !h-7 !text-[11px] flex items-center justify-center gap-1"
          title="在 2D 平面翻转单键对齐 S...O / S...F / S...Cl / C=O...S 构象锁"
        >
          <Lock size={12} style={{ color: "var(--accent-primary)" }} />
          <span>构象锁对齐</span>
        </button>
      </div>

      {/* Summary Counts */}
      {report && (
        <div className="px-3 py-1.5 text-[11px] flex items-center justify-between border-b border-[var(--border-subtle)] mono-num">
          <span style={{ color: report.error_count > 0 ? "#EF4444" : "#10B981" }}>
            错误 {report.error_count}
          </span>
          <span style={{ color: report.warning_count > 0 ? "#F59E0B" : "var(--text-muted)" }}>
            告警 {report.warning_count}
          </span>
          <span style={{ color: report.clash_count > 0 ? "#EF4444" : "#10B981" }}>
            重叠红点 {report.clash_count}
          </span>
          <span className="text-[var(--text-muted)]">锁环 {report.ring_atom_count}a</span>
        </div>
      )}

      {/* Issues List */}
      <div className="flex-1 overflow-y-auto studio-scroll p-2 space-y-1.5">
        {!report ? (
          <div className="py-6 text-center text-[11.5px] text-[var(--text-muted)]">点击刷新运行体检</div>
        ) : report.issues.length === 0 ? (
          <div className="py-6 flex flex-col items-center gap-1.5 text-[#10B981] text-[12px]">
            <CheckCircle2 size={22} />
            <span>全项通过 · 零错误零红点</span>
          </div>
        ) : (
          report.issues.map((issue, idx) => {
            const isErr = issue.severity === "error";
            const isInfo = issue.severity === "info";
            const Icon = isErr ? AlertTriangle : isInfo ? Info : AlertTriangle;
            const color = isErr ? "#EF4444" : isInfo ? "#3B82F6" : "#F59E0B";
            return (
              <div
                key={`${issue.code}-${idx}`}
                onClick={() => issue.atoms.length > 0 && onJumpToAtoms(issue.atoms)}
                className="p-2 rounded-xl border cursor-pointer hover:bg-[var(--bg-tertiary)]/50 transition-colors"
                style={{
                  borderColor: "var(--border-subtle)",
                  backgroundColor: "var(--bg-primary)",
                }}
              >
                <div className="flex items-start justify-between gap-2">
                  <div className="flex items-center gap-1.5 text-[11px] font-semibold" style={{ color }}>
                    <Icon size={12} />
                    <span>{issue.code}</span>
                    <span className="text-[10px] font-normal text-[var(--text-muted)]">
                      {issue.category}
                    </span>
                  </div>
                  {issue.fix_action && (
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        onFixIssue(issue);
                      }}
                      className="px-1.5 py-0.5 rounded text-[10px] font-semibold cursor-pointer"
                      style={{
                        backgroundColor: "var(--accent-soft)",
                        color: "var(--accent-primary)",
                      }}
                    >
                      一键修复
                    </button>
                  )}
                </div>
                <div className="mt-1 text-[11px] text-[var(--text-secondary)] leading-snug">
                  {issue.message}
                </div>
              </div>
            );
          })
        )}
      </div>
    </div>
  );
};
