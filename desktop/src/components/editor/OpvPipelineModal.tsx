import React, { useState } from "react";
import {
  AlertTriangle,
  Box,
  CloudFog,
  Cpu,
  Database,
  FileSearch,
  Layers,
  ShieldCheck,
  X,
} from "lucide-react";
import { useStudioStore } from "../../store/useStudioStore";
import { QcForceFieldPanel } from "./opv/QcForceFieldPanel";
import { EvapSlabPanel } from "./opv/EvapSlabPanel";
import { BatchIngestPanel } from "./opv/BatchIngestPanel";
import { OpvVisualVerifyPanel } from "./opv/OpvVisualVerifyPanel";
import { OpvDimerBlendPanel } from "./opv/OpvDimerBlendPanel";
import {
  OpvOrchestratorPanel,
  OPV_RECENT_BUNDLE_DIRS_KEY,
  OPV_RECENT_BUNDLE_DIRS_LIMIT,
  loadRecentBundleDirs,
  recordRecentBundleDir,
  clearRecentBundleDirs,
} from "./opv/OpvOrchestratorPanel";
import { formatBundleVerificationMarkdown } from "./opv/OpvBundleVerifyPanel";
import type { OpvQcCouplingsV1, SlabBuildReport } from "../../types/studio";

export {
  formatBundleVerificationMarkdown,
  OPV_RECENT_BUNDLE_DIRS_KEY,
  OPV_RECENT_BUNDLE_DIRS_LIMIT,
  loadRecentBundleDirs,
  recordRecentBundleDir,
  clearRecentBundleDirs,
};

interface OpvPipelineModalProps {
  open: boolean;
  onClose: () => void;
}

export const OpvPipelineModal: React.FC<OpvPipelineModalProps> = ({ open, onClose }) => {
  const summary = useStudioStore((s) => s.summary);
  const runTask = useStudioStore((s) => s.runTask);
  const setLayoutMode = useStudioStore((s) => s.setLayoutMode);

  const [tab, setTab] = useState<
    "verify" | "batch" | "builder3d" | "evapslab" | "forcefield" | "orchestrator"
  >("verify");
  const [busy, setBusy] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [manualSmiles, setManualSmiles] = useState("");

  // Shared cross-tab export state (EvapSlab -> ForceField -> Orchestrator)
  const [mdEngine, setMdEngine] = useState<"dynamol" | "gromacs" | "lammps">("dynamol");
  const [mdOutDir, setMdOutDir] = useState("");
  const [qcCouplings, setQcCouplings] = useState<OpvQcCouplingsV1 | null>(null);
  const [externalItpText, setExternalItpText] = useState("");
  const [thinFilm3dc, setThinFilm3dc] = useState(false);
  const [hpcScheduler, setHpcScheduler] = useState("");

  const [slabReport, setSlabReport] = useState<SlabBuildReport | null>(null);
  const [energygrps, setEnergygrps] = useState<string[]>([]);
  const [freezegrps, setFreezegrps] = useState<string[]>([]);
  const [evapZNm, setEvapZNm] = useState<number | null>(null);

  if (!open) return null;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center p-4"
      style={{ backgroundColor: "rgba(3, 7, 18, 0.72)", backdropFilter: "blur(6px)" }}
    >
      <div
        className="w-full max-w-[920px] max-h-[88vh] rounded-2xl border flex flex-col overflow-hidden shadow-2xl"
        style={{
          backgroundColor: "var(--bg-secondary)",
          borderColor: "var(--border-subtle)",
          color: "var(--text-primary)",
        }}
      >
        {/* Header */}
        <div
          className="px-5 py-3.5 border-b flex items-center justify-between"
          style={{ borderColor: "var(--border-subtle)", backgroundColor: "var(--bg-primary)" }}
        >
          <div className="flex items-center gap-2.5">
            <ShieldCheck size={18} style={{ color: "var(--accent-primary)" }} />
            <div>
              <div className="text-[14px] font-semibold">
                MolForge OPV 全生态调度中枢 (Phase 3 · 8-Repo Contracts)
              </div>
              <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                当前画布: <strong>{summary?.name ?? "未命名"}</strong> ({summary?.formula ?? "-"}, {summary?.num_atoms ?? 0} 原子)
              </div>
            </div>
          </div>
          <button type="button" onClick={onClose} className="studio-btn !h-7 !px-2">
            <X size={14} />
          </button>
        </div>

        {/* Sub-Tabs */}
        <div
          className="px-5 pt-2.5 pb-2 border-b flex flex-wrap items-center gap-1.5"
          style={{ borderColor: "var(--border-subtle)" }}
        >
          {[
            { id: "verify", label: "1. 文献识图 & 视觉 Diff", icon: FileSearch },
            { id: "batch", label: "2. 批量入湖 JSONL", icon: Database },
            { id: "builder3d", label: "3. 二聚体 & 共混盒", icon: Layers },
            { id: "evapslab", label: "4. 蒸发薄膜盒 (3dc)", icon: CloudFog },
            { id: "forcefield", label: "5. QC 力场 & .itp", icon: Box },
            { id: "orchestrator", label: "6. 9 引擎 / DynaMol 移交", icon: Cpu },
          ].map((item) => {
            const Icon = item.icon;
            const active = tab === item.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => {
                  setTab(item.id as typeof tab);
                  setErrorMsg(null);
                }}
                className="studio-btn !h-7.5 !px-3 text-[11.5px]"
                style={
                  active
                    ? {
                        backgroundColor: "var(--accent-primary)",
                        color: "var(--accent-contrast)",
                        borderColor: "var(--accent-primary)",
                      }
                    : undefined
                }
              >
                <Icon size={12.5} />
                <span>{item.label}</span>
              </button>
            );
          })}
        </div>

        {errorMsg && (
          <div
            className="mx-5 mt-3 px-3 py-2 rounded-lg border text-[11.5px] flex items-center gap-2"
            style={{
              backgroundColor: "rgba(239, 68, 68, 0.12)",
              borderColor: "rgba(239, 68, 68, 0.4)",
              color: "#fca5a5",
            }}
          >
            <AlertTriangle size={14} />
            <span>{errorMsg}</span>
          </div>
        )}

        {/* Body */}
        <div className="p-5 overflow-y-auto flex-1 space-y-4 text-[12px]">
          {tab === "verify" && (
            <OpvVisualVerifyPanel
              busy={busy}
              onBusyChange={setBusy}
              onError={setErrorMsg}
              runTask={runTask}
              manualSmiles={manualSmiles}
              onManualSmilesChange={setManualSmiles}
            />
          )}

          {tab === "builder3d" && (
            <OpvDimerBlendPanel
              busy={busy}
              onBusyChange={setBusy}
              onError={setErrorMsg}
              runTask={runTask}
              onLayoutModeChange={setLayoutMode}
            />
          )}

          {tab === "batch" && <BatchIngestPanel onError={setErrorMsg} />}

          {tab === "evapslab" && (
            <EvapSlabPanel
              slabReport={slabReport}
              onSlabBuilt={setSlabReport}
              onApplyToMdExport={(opts) => {
                setThinFilm3dc(opts.thinFilm3dc);
                setEnergygrps(opts.energygrps);
                setFreezegrps(opts.freezegrps);
                setEvapZNm(opts.evapZNm);
                setMdEngine("dynamol");
                setTab("orchestrator");
              }}
              onError={setErrorMsg}
            />
          )}

          {tab === "forcefield" && (
            <QcForceFieldPanel
              outDir={mdOutDir}
              qcCouplings={qcCouplings}
              onChangeQcCouplings={setQcCouplings}
              externalItpText={externalItpText}
              onChangeExternalItpText={setExternalItpText}
              thinFilm3dc={thinFilm3dc}
              onChangeThinFilm3dc={setThinFilm3dc}
              hpcScheduler={hpcScheduler}
              onChangeHpcScheduler={setHpcScheduler}
              onError={setErrorMsg}
            />
          )}

          {tab === "orchestrator" && (
            <OpvOrchestratorPanel
              moleculeName={summary?.name}
              busy={busy}
              onBusyChange={setBusy}
              onError={setErrorMsg}
              manualSmiles={manualSmiles}
              mdOutDir={mdOutDir}
              onMdOutDirChange={setMdOutDir}
              mdEngine={mdEngine}
              onMdEngineChange={setMdEngine}
              qcCouplings={qcCouplings}
              externalItpText={externalItpText}
              thinFilm3dc={thinFilm3dc}
              hpcScheduler={hpcScheduler}
              energygrps={energygrps}
              freezegrps={freezegrps}
              evapZNm={evapZNm}
              onClearEvapParams={() => {
                setEnergygrps([]);
                setFreezegrps([]);
                setEvapZNm(null);
              }}
            />
          )}
        </div>
      </div>
    </div>
  );
};
