import React, { useState } from "react";
import {
  AlertTriangle,
  Box,
  CheckCircle2,
  CloudFog,
  Cpu,
  Database,
  Download,
  ExternalLink,
  FileSearch,
  Layers,
  Send,
  ShieldCheck,
  X,
} from "lucide-react";
import { molApi, type BundleVerificationReport } from "../../services/api";
import { useStudioStore } from "../../store/useStudioStore";
import { StructureThumbnail2D } from "../common/StructureThumbnail2D";
import { QcForceFieldPanel } from "./opv/QcForceFieldPanel";
import { EvapSlabPanel } from "./opv/EvapSlabPanel";
import { BatchIngestPanel } from "./opv/BatchIngestPanel";
import type {
  BlendBoxReport,
  DimerBuildReport,
  EcosystemHandoffResult,
  MdBundleExportResult,
  OpvMoleculeV1,
  OpvQcCouplingsV1,
  QcEngineExportId,
  SlabBuildReport,
  VisualVerifyReport,
} from "../../types/studio";

export const OPV_RECENT_BUNDLE_DIRS_KEY = "molforge.opv.recentBundleDirs.v1";
export const OPV_RECENT_BUNDLE_DIRS_LIMIT = 5;

function defaultLocalStorage(): Storage | null {
  try {
    return typeof globalThis.localStorage !== "undefined" ? globalThis.localStorage : null;
  } catch {
    return null;
  }
}

export function loadRecentBundleDirs(
  storage: Pick<Storage, "getItem"> | null = defaultLocalStorage()
): string[] {
  if (!storage) return [];
  try {
    const raw = storage.getItem(OPV_RECENT_BUNDLE_DIRS_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const deduped: string[] = [];
    for (const item of parsed) {
      if (typeof item !== "string") continue;
      const trimmed = item.trim();
      if (!trimmed || deduped.includes(trimmed)) continue;
      deduped.push(trimmed);
      if (deduped.length >= OPV_RECENT_BUNDLE_DIRS_LIMIT) break;
    }
    return deduped;
  } catch {
    return [];
  }
}

export function recordRecentBundleDir(
  prev: string[],
  dir: string,
  storage: Pick<Storage, "setItem"> | null = defaultLocalStorage()
): string[] {
  const trimmed = dir.trim();
  if (!trimmed) return prev;
  const next = [trimmed, ...prev.filter((d) => d !== trimmed)].slice(
    0,
    OPV_RECENT_BUNDLE_DIRS_LIMIT
  );
  if (storage) {
    try {
      storage.setItem(OPV_RECENT_BUNDLE_DIRS_KEY, JSON.stringify(next));
    } catch {
      // Ignore quota / privacy-mode storage errors.
    }
  }
  return next;
}

export function clearRecentBundleDirs(
  storage: Pick<Storage, "removeItem"> | null = defaultLocalStorage()
): void {
  if (!storage) return;
  try {
    storage.removeItem(OPV_RECENT_BUNDLE_DIRS_KEY);
  } catch {
    // Ignore storage errors.
  }
}

function classifyBundleErrorTag(msg: string): string {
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

interface OpvPipelineModalProps {
  open: boolean;
  onClose: () => void;
}

const QC_ENGINES: Array<{ id: QcEngineExportId; label: string; ext: string }> = [
  { id: "calchem", label: "CalChem (纯 Rust)", ext: "calchem.xyz" },
  { id: "gaussian", label: "Gaussian 16", ext: "gjf" },
  { id: "orca", label: "ORCA 6", ext: "inp" },
  { id: "rest", label: "REST (Rust DFT)", ext: "ctrl" },
  { id: "pyscf", label: "PySCF (Python)", ext: "py" },
  { id: "xtb", label: "GFN2-xTB", ext: "xtb.xyz" },
  { id: "qchem", label: "Q-Chem", ext: "qchem.in" },
  { id: "cp2k", label: "CP2K (Quickstep)", ext: "cp2k.inp" },
  { id: "vasp", label: "VASP (POSCAR)", ext: "POSCAR" },
];

export const OpvPipelineModal: React.FC<OpvPipelineModalProps> = ({ open, onClose }) => {
  const summary = useStudioStore((s) => s.summary);
  const runTask = useStudioStore((s) => s.runTask);
  const setLayoutMode = useStudioStore((s) => s.setLayoutMode);

  const [tab, setTab] = useState<
    "verify" | "batch" | "builder3d" | "evapslab" | "forcefield" | "orchestrator"
  >("verify");
  const [busy, setBusy] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  // Tab 1: Literature OCSR & Visual Diff Verification (`opv.molecule.v1`)
  const [imagePath, setImagePath] = useState("");
  const [hintName, setHintName] = useState("Y6");
  const [manualSmiles, setManualSmiles] = useState("");
  const [role, setRole] = useState<"acceptor" | "donor" | "third_component" | "cil">("acceptor");
  const [doi, setDoi] = useState("10.1016/j.joule.2019.01.004");
  const [blendPartner, setBlendPartner] = useState("PM6");
  const [pcePct, setPcePct] = useState("18.2");
  const [polymerClass, setPolymerClass] = useState<
    "small_molecule" | "homopolymer" | "alternating_copolymer" | "random_terpolymer"
  >("small_molecule");
  const [repeatUnitSmiles, setRepeatUnitSmiles] = useState("");
  const [unit2Smiles, setUnit2Smiles] = useState("");
  const [unit1MolFrac, setUnit1MolFrac] = useState("0.80");
  const [verifyReport, setVerifyReport] = useState<VisualVerifyReport | null>(null);
  const [exportedContractJson, setExportedContractJson] = useState<string | null>(null);

  // Tab 2: 3D Dimer & Periodic Blend Box
  const [dPiAng, setDPiAng] = useState(3.45);
  const [slipXAng, setSlipXAng] = useState(0.5);
  const [slipYAng, setSlipYAng] = useState(0.0);
  const [twistDeg, setTwistDeg] = useState(15.0);
  const [acceptorSmiles, setAcceptorSmiles] = useState("");
  const [acceptorScaffold, setAcceptorScaffold] = useState("");
  const [dimerReport, setDimerReport] = useState<DimerBuildReport | null>(null);

  const [countA, setCountA] = useState(2);
  const [countB, setCountB] = useState(2);
  const [targetDensity, setTargetDensity] = useState(0.35);
  const [partnerSmiles, setPartnerSmiles] = useState("");
  const [boxReport, setBoxReport] = useState<BlendBoxReport | null>(null);

  // Tab 3: Multi-QC + `dynamol.run_bundle.v1` + Ecosystem Handoff
  const [qcEngine, setQcEngine] = useState<QcEngineExportId>("calchem");
  const [qcMethod, setQcMethod] = useState("B3LYP");
  const [qcBasis, setQcBasis] = useState("def2-SVP");
  const [qcPreview, setQcPreview] = useState<string | null>(null);

  const [mdEngine, setMdEngine] = useState<"dynamol" | "gromacs" | "lammps">("dynamol");
  const [mdOutDir, setMdOutDir] = useState("");
  const [tempK, setTempK] = useState(300.0);
  const [dtPs, setDtPs] = useState(0.002);
  const [nsteps, setNsteps] = useState(500000);
  const [mdBundleRes, setMdBundleRes] = useState<MdBundleExportResult | null>(null);
  const [bundleVerify, setBundleVerify] = useState<BundleVerificationReport | null>(null);
  const [verifyBusy, setVerifyBusy] = useState(false);
  const [bundleCopyStatus, setBundleCopyStatus] = useState<string | null>(null);
  const [recentBundleDirs, setRecentBundleDirs] = useState<string[]>(() => loadRecentBundleDirs());
  const [handoffRes, setHandoffRes] = useState<EcosystemHandoffResult | null>(null);

  // Tab 3b: QC Force-Field Parameterization (`opv.qc_couplings.v1`), External .itp, 3dc & HPC
  const [qcCouplings, setQcCouplings] = useState<OpvQcCouplingsV1 | null>(null);
  const [externalItpText, setExternalItpText] = useState("");
  const [thinFilm3dc, setThinFilm3dc] = useState(false);
  const [hpcScheduler, setHpcScheduler] = useState("");

  // Tab 4: Multi-component Evaporation Slab (3dc + energygrps + freezegrps + evap_z_nm)
  const [slabReport, setSlabReport] = useState<SlabBuildReport | null>(null);
  const [energygrps, setEnergygrps] = useState<string[]>([]);
  const [freezegrps, setFreezegrps] = useState<string[]>([]);
  const [evapZNm, setEvapZNm] = useState<number | null>(null);

  if (!open) return null;

  const handleRunOcsrVerify = async (applyToCanvas: boolean) => {
    setBusy(true);
    setErrorMsg(null);
    try {
      const pceVal = Number(pcePct);
      const fracVal = Number(unit1MolFrac);
      const fn = async () =>
        molApi.opvOcsrExtract({
          image_path: imagePath.trim() || undefined,
          hint_name: hintName.trim() || undefined,
          manual_smiles: manualSmiles.trim() || undefined,
          role,
          doi: doi.trim(),
          blend_partner: blendPartner.trim() || undefined,
          pce_pct: Number.isFinite(pceVal) ? pceVal : undefined,
          polymer_class: polymerClass,
          repeat_unit_smiles: repeatUnitSmiles.trim() || undefined,
          unit2_smiles: polymerClass === "random_terpolymer" ? unit2Smiles.trim() || undefined : undefined,
          unit1_mol_frac:
            polymerClass === "random_terpolymer" && Number.isFinite(fracVal) ? fracVal : undefined,
          apply: applyToCanvas,
        });
      const res = applyToCanvas ? await runTask("文献结构核验并载入画布", fn) : await fn();
      if (res) {
        setVerifyReport(res.report);
        setExportedContractJson(JSON.stringify(res.report.contract, null, 2));
      }
    } catch (e) {
      setErrorMsg(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleExportCurrentAsContract = async () => {
    setBusy(true);
    setErrorMsg(null);
    try {
      const pceVal = Number(pcePct);
      const fracVal = Number(unit1MolFrac);
      const res = await molApi.opvExportMolecule({
        role,
        smiles: manualSmiles.trim(),
        polymer_class: polymerClass,
        repeat_unit_smiles: repeatUnitSmiles.trim() || undefined,
        unit2_smiles: polymerClass === "random_terpolymer" ? unit2Smiles.trim() || undefined : undefined,
        unit1_mol_frac:
          polymerClass === "random_terpolymer" && Number.isFinite(fracVal) ? fracVal : undefined,
        doi: doi.trim(),
        blend_partner: blendPartner.trim() || undefined,
        pce_pct: Number.isFinite(pceVal) ? pceVal : undefined,
        embed_xyz: true,
      });
      const formatted = JSON.stringify(res.contract, null, 2);
      setExportedContractJson(formatted);
      const blob = new Blob([formatted], { type: "application/json;charset=utf-8" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `${res.contract.molecule.name || "molecule"}.opv.molecule.v1.json`;
      a.click();
      URL.revokeObjectURL(url);
    } catch (e) {
      setErrorMsg(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleImportContractText = async () => {
    if (!exportedContractJson?.trim()) return;
    setBusy(true);
    setErrorMsg(null);
    try {
      const parsed = JSON.parse(exportedContractJson) as OpvMoleculeV1;
      const res = await runTask("导入 opv.molecule.v1 协议分子", () =>
        molApi.opvImportMolecule({ contract: parsed, apply: true })
      );
      if (res) {
        setVerifyReport(res.report);
      }
    } catch (e) {
      setErrorMsg(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleBuildDimer = async () => {
    setBusy(true);
    setErrorMsg(null);
    try {
      const res = await runTask("搭建给受体 3D π-π 堆积二聚体", () =>
        molApi.opvBuildDimer3D({
          d_pi_ang: dPiAng,
          slip_x_ang: slipXAng,
          slip_y_ang: slipYAng,
          twist_deg: twistDeg,
          acceptor_smiles: acceptorSmiles.trim() || undefined,
          acceptor_scaffold: acceptorScaffold.trim() || undefined,
        })
      );
      if (res) {
        setDimerReport(res.report);
        setLayoutMode("split");
      }
    } catch (e) {
      setErrorMsg(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleBuildBlendBox = async () => {
    setBusy(true);
    setErrorMsg(null);
    try {
      const res = await runTask("搭建 3D 周期性给受体共混晶胞盒", () =>
        molApi.opvBuildBlendBox3D({
          count_a: countA,
          count_b: countB,
          target_density_g_cm3: targetDensity,
          partner_smiles: partnerSmiles.trim() || undefined,
        })
      );
      if (res) {
        setBoxReport(res.report);
        setLayoutMode("3d");
      }
    } catch (e) {
      setErrorMsg(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleGenerateQcCard = async (download: boolean) => {
    setBusy(true);
    setErrorMsg(null);
    try {
      const res = await molApi.exportQcInput(qcEngine, undefined, qcMethod, qcBasis);
      setQcPreview(res.content);
      if (download) {
        const spec = QC_ENGINES.find((item) => item.id === qcEngine);
        const blob = new Blob([res.content], { type: "text/plain;charset=utf-8" });
        const url = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = url;
        a.download = `${summary?.name || "molforge"}_${qcEngine}.${spec?.ext || "inp"}`;
        a.click();
        URL.revokeObjectURL(url);
      }
    } catch (e) {
      setErrorMsg(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleExportMdBundle = async () => {
    if (!mdOutDir.trim()) {
      setErrorMsg("请填写本地绝对输出目录路径（例如输出到你的模拟运行目录）");
      return;
    }
    setBusy(true);
    setErrorMsg(null);
    try {
      const res = await molApi.opvExportMdBundle({
        out_dir: mdOutDir.trim(),
        engine: mdEngine,
        temp_k: tempK,
        dt_ps: dtPs,
        nsteps,
        include_lammps: true,
        source_smiles: manualSmiles.trim() || undefined,
        qc_couplings: qcCouplings ?? undefined,
        external_itp_text: externalItpText.trim() || undefined,
        thin_film_3dc: thinFilm3dc,
        hpc_scheduler: hpcScheduler || undefined,
        energygrps: energygrps.length > 0 ? energygrps : undefined,
        freezegrps: freezegrps.length > 0 ? freezegrps : undefined,
        evap_z_nm: evapZNm ?? undefined,
      });
      setMdBundleRes(res.result);
    } catch (e) {
      setErrorMsg(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleVerifyBundle = async (bundleDir: string) => {
    const trimmed = bundleDir.trim();
    if (!trimmed) {
      setErrorMsg("请先填写待核验的 dynamol.run_bundle.v1 本地绝对目录路径");
      return;
    }
    setVerifyBusy(true);
    setBundleVerify(null);
    setBundleCopyStatus(null);
    setErrorMsg(null);
    try {
      const res = await molApi.verifyOpvBundle(trimmed);
      setBundleVerify(res.report);
      setRecentBundleDirs((prev) => recordRecentBundleDir(prev, trimmed));
    } catch (e) {
      setErrorMsg(e instanceof Error ? e.message : String(e));
    } finally {
      setVerifyBusy(false);
    }
  };

  const handleCopyBundleReport = async (format: "markdown" | "json") => {
    if (!bundleVerify) return;
    const payload =
      format === "markdown"
        ? formatBundleVerificationMarkdown(bundleVerify)
        : JSON.stringify(bundleVerify, null, 2);
    try {
      if (!navigator.clipboard || typeof navigator.clipboard.writeText !== "function") {
        setBundleCopyStatus("剪贴板不可用");
        return;
      }
      await navigator.clipboard.writeText(payload);
      setBundleCopyStatus(format === "markdown" ? "已复制 Markdown" : "已复制 JSON");
    } catch {
      setBundleCopyStatus("剪贴板写入失败");
    }
  };

  const handleEcosystemHandoff = async (
    target: "molnova" | "wavecraft" | "dynamol" | "calchem",
    launch: boolean
  ) => {
    if (!mdOutDir.trim()) {
      setErrorMsg("请先填写本地绝对工作目录以落盘移交协议清单（molnova.scene.v1 / .xyz / bundle.json）");
      return;
    }
    setBusy(true);
    setErrorMsg(null);
    try {
      const res = await molApi.opvHandoff({
        target,
        out_dir: mdOutDir.trim(),
        launch,
      });
      setHandoffRes(res.result);
    } catch (e) {
      setErrorMsg(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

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
            <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
              {/* Left Pane */}
              <div
                className="p-3.5 rounded-xl border space-y-2.5"
                style={{ backgroundColor: "var(--bg-primary)", borderColor: "var(--border-subtle)" }}
              >
                <div className="text-[12px] font-semibold">左栏：文献源 / 可插拔 OCSR / 聚合物 n=1 标准</div>
                <div className="grid grid-cols-2 gap-2">
                  <div>
                    <label className="block text-[10.5px] mb-1" style={{ color: "var(--text-muted)" }}>
                      材料简称 / 内置 50 OPV 母核提示
                    </label>
                    <input
                      value={hintName}
                      onChange={(e) => setHintName(e.target.value)}
                      placeholder="如 Y6, PM6, IT-4F, BTP-eC9..."
                      className="studio-input w-full text-[11.5px]"
                    />
                  </div>
                  <div>
                    <label className="block text-[10.5px] mb-1" style={{ color: "var(--text-muted)" }}>
                      角色 (Role)
                    </label>
                    <select
                      value={role}
                      onChange={(e) => setRole(e.target.value as typeof role)}
                      className="studio-input w-full text-[11.5px]"
                    >
                      <option value="acceptor">Acceptor (受体)</option>
                      <option value="donor">Donor (给体)</option>
                      <option value="third_component">Third Component (第三组分)</option>
                      <option value="cil">CIL / ETL (界面层)</option>
                    </select>
                  </div>
                </div>

                <div>
                  <label className="block text-[10.5px] mb-1" style={{ color: "var(--text-muted)" }}>
                    文献分子截图 / PDF 绝对路径（可选，接入 MOLFORGE_OCSR_PYTHON DECIMER/MolScribe 或 OSRA）
                  </label>
                  <input
                    value={imagePath}
                    onChange={(e) => setImagePath(e.target.value)}
                    placeholder="留空则按母核名或候选 SMILES 执行 5-Gate + 16-Rule 核验"
                    className="studio-input w-full mono-num text-[11px]"
                  />
                </div>

                <div>
                  <label className="block text-[10.5px] mb-1" style={{ color: "var(--text-muted)" }}>
                    候选 / 修正 SMILES（支持双向实时重绘核验）
                  </label>
                  <input
                    value={manualSmiles}
                    onChange={(e) => setManualSmiles(e.target.value)}
                    placeholder="输入或修正 SMILES 后点击“视觉核验预览”..."
                    className="studio-input w-full mono-num text-[11px]"
                  />
                </div>

                <div className="grid grid-cols-3 gap-2">
                  <div>
                    <label className="block text-[10.5px] mb-1" style={{ color: "var(--text-muted)" }}>
                      DOI
                    </label>
                    <input
                      value={doi}
                      onChange={(e) => setDoi(e.target.value)}
                      className="studio-input w-full mono-num text-[11px]"
                    />
                  </div>
                  <div>
                    <label className="block text-[10.5px] mb-1" style={{ color: "var(--text-muted)" }}>
                      配对材料
                    </label>
                    <input
                      value={blendPartner}
                      onChange={(e) => setBlendPartner(e.target.value)}
                      className="studio-input w-full text-[11px]"
                    />
                  </div>
                  <div>
                    <label className="block text-[10.5px] mb-1" style={{ color: "var(--text-muted)" }}>
                      文献 PCE (%)
                    </label>
                    <input
                      value={pcePct}
                      onChange={(e) => setPcePct(e.target.value)}
                      className="studio-input w-full mono-num text-[11px]"
                    />
                  </div>
                </div>

                <div
                  className="p-2.5 rounded-lg border space-y-2"
                  style={{ borderColor: "var(--border-subtle)" }}
                >
                  <div className="flex items-center justify-between">
                    <span className="text-[11px] font-medium">OSC_AI_Lake 聚合物 n=1 重复单元标准</span>
                    <select
                      value={polymerClass}
                      onChange={(e) => setPolymerClass(e.target.value as typeof polymerClass)}
                      className="studio-input !h-6 text-[11px]"
                    >
                      <option value="small_molecule">小分子 (Small Molecule)</option>
                      <option value="homopolymer">均聚物 (n=1 H-capped)</option>
                      <option value="alternating_copolymer">D-A 交替共聚物 (n=1 D-A)</option>
                      <option value="random_terpolymer">无规三元共聚物 (摩尔分数加权)</option>
                    </select>
                  </div>
                  {polymerClass !== "small_molecule" && (
                    <input
                      value={repeatUnitSmiles}
                      onChange={(e) => setRepeatUnitSmiles(e.target.value)}
                      placeholder="n=1 H-封端重复单元 repeat_unit_smiles"
                      className="studio-input w-full mono-num text-[11px]"
                    />
                  )}
                  {polymerClass === "random_terpolymer" && (
                    <div className="grid grid-cols-3 gap-2">
                      <input
                        value={unit2Smiles}
                        onChange={(e) => setUnit2Smiles(e.target.value)}
                        placeholder="第二单元 unit2_smiles"
                        className="studio-input col-span-2 mono-num text-[11px]"
                      />
                      <input
                        value={unit1MolFrac}
                        onChange={(e) => setUnit1MolFrac(e.target.value)}
                        placeholder="单元1摩尔比 0.80"
                        className="studio-input mono-num text-[11px]"
                      />
                    </div>
                  )}
                </div>

                <div className="flex flex-wrap items-center gap-2 pt-1">
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handleRunOcsrVerify(false)}
                    className="studio-btn studio-btn-primary !h-7.5 !px-3 text-[11.5px]"
                  >
                    <FileSearch size={12.5} />
                    <span>视觉核验预览</span>
                  </button>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handleRunOcsrVerify(true)}
                    className="studio-btn !h-7.5 !px-3 text-[11.5px]"
                  >
                    <CheckCircle2 size={12.5} style={{ color: "var(--accent-primary)" }} />
                    <span>确认无误并载入主画布</span>
                  </button>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handleExportCurrentAsContract()}
                    className="studio-btn !h-7.5 !px-2.5 text-[11px]"
                  >
                    <Download size={12} />
                    <span>导出当前分子 opv.molecule.v1</span>
                  </button>
                </div>
              </div>

              {/* Right Pane */}
              <div
                className="p-3.5 rounded-xl border flex flex-col justify-between space-y-3"
                style={{ backgroundColor: "var(--bg-primary)", borderColor: "var(--border-subtle)" }}
              >
                <div>
                  <div className="flex items-center justify-between mb-2">
                    <span className="text-[12px] font-semibold">右栏：MolForge 2D 重绘 & 化学护栏对比</span>
                    {verifyReport && (
                      <span
                        className="px-2 py-0.5 rounded-full text-[10.5px] font-medium"
                        style={{
                          backgroundColor: verifyReport.ok
                            ? "rgba(16, 185, 129, 0.16)"
                            : "rgba(245, 158, 11, 0.16)",
                          color: verifyReport.ok ? "#34d399" : "#fbbf24",
                        }}
                      >
                        {verifyReport.ok ? "5-Gate & Linter PASS" : "需人工复核"}
                      </span>
                    )}
                  </div>

                  <div
                    className="rounded-xl border flex items-center justify-center p-2"
                    style={{ borderColor: "var(--border-subtle)", minHeight: 170 }}
                  >
                    {verifyReport ? (
                      <StructureThumbnail2D preview={verifyReport.preview_2d} width={360} height={160} />
                    ) : (
                      <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                        点击左侧“视觉核验预览”以并排比对原图/母核与 2D Kekulé 拓扑、分子式及 16 条 OSC 规范
                      </div>
                    )}
                  </div>

                  {verifyReport && (
                    <div className="mt-2.5 grid grid-cols-2 gap-2 text-[11px]">
                      <div className="p-2 rounded-lg border" style={{ borderColor: "var(--border-subtle)" }}>
                        <div style={{ color: "var(--text-muted)" }}>分子式 / 分子量</div>
                        <div className="mono-num font-semibold mt-0.5">
                          {verifyReport.formula} · {verifyReport.molecular_weight.toFixed(2)} Da
                        </div>
                      </div>
                      <div className="p-2 rounded-lg border" style={{ borderColor: "var(--border-subtle)" }}>
                        <div style={{ color: "var(--text-muted)" }}>拓扑 / OSC Linter</div>
                        <div className="mono-num font-semibold mt-0.5">
                          {verifyReport.num_atoms} 原子 / 环原子 {verifyReport.ring_atom_count} · 错误{" "}
                          {verifyReport.lint_report.error_count}
                        </div>
                      </div>
                      <div
                        className="col-span-2 p-2 rounded-lg border text-[10.5px]"
                        style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
                      >
                        识别通道: <strong>{verifyReport.contract.source.extraction_method}</strong> (置信度{" "}
                        {(verifyReport.contract.source.confidence * 100).toFixed(0)}%) · {verifyReport.diagnostic}
                      </div>
                    </div>
                  )}
                </div>

                <div>
                  <div className="flex items-center justify-between mb-1">
                    <span className="text-[10.5px]" style={{ color: "var(--text-muted)" }}>
                      opv.molecule.v1 协议载荷（可直接粘贴外部 JSON 导入）
                    </span>
                    <button
                      type="button"
                      disabled={busy || !exportedContractJson}
                      onClick={() => void handleImportContractText()}
                      className="studio-btn !h-6 !px-2 text-[10.5px]"
                    >
                      从下方 JSON 导入画布
                    </button>
                  </div>
                  <textarea
                    rows={5}
                    value={exportedContractJson ?? ""}
                    onChange={(e) => setExportedContractJson(e.target.value)}
                    placeholder='{"schema": "opv.molecule.v1", ...}'
                    className="studio-input w-full mono-num text-[10.5px] !h-auto py-1.5"
                  />
                </div>
              </div>
            </div>
          )}

          {tab === "builder3d" && (
            <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
              {/* Dimer Builder */}
              <div
                className="p-4 rounded-xl border space-y-3"
                style={{ backgroundColor: "var(--bg-primary)", borderColor: "var(--border-subtle)" }}
              >
                <div className="text-[12.5px] font-semibold">
                  给受体 Face-on π-π 堆积二聚体构建器 (Conjugated-Plane SVD Alignment)
                </div>
                <p className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                  自动将当前画布分子（给体）与受体（默认取聚合物工坊 Monomer B 缓存槽，或下方指定 SMILES/母核）按共轭主平面贴合，并施加防碰撞下界护栏（≥ 1.65 Å）。
                </p>
                <div className="grid grid-cols-2 gap-2.5">
                  <div>
                    <label className="block text-[10.5px] mb-1">π-π 平面间距 d (Å)</label>
                    <input
                      type="number"
                      step="0.05"
                      value={dPiAng}
                      onChange={(e) => setDPiAng(Number(e.target.value))}
                      className="studio-input w-full mono-num"
                    />
                  </div>
                  <div>
                    <label className="block text-[10.5px] mb-1">面内旋转角 Twist (°)</label>
                    <input
                      type="number"
                      step="5"
                      value={twistDeg}
                      onChange={(e) => setTwistDeg(Number(e.target.value))}
                      className="studio-input w-full mono-num"
                    />
                  </div>
                  <div>
                    <label className="block text-[10.5px] mb-1">滑移 Δx (Å)</label>
                    <input
                      type="number"
                      step="0.2"
                      value={slipXAng}
                      onChange={(e) => setSlipXAng(Number(e.target.value))}
                      className="studio-input w-full mono-num"
                    />
                  </div>
                  <div>
                    <label className="block text-[10.5px] mb-1">滑移 Δy (Å)</label>
                    <input
                      type="number"
                      step="0.2"
                      value={slipYAng}
                      onChange={(e) => setSlipYAng(Number(e.target.value))}
                      className="studio-input w-full mono-num"
                    />
                  </div>
                </div>
                <div className="grid grid-cols-2 gap-2">
                  <input
                    value={acceptorScaffold}
                    onChange={(e) => setAcceptorScaffold(e.target.value)}
                    placeholder="可选：受体母核名 (如 Y6, IT-4F)"
                    className="studio-input text-[11px]"
                  />
                  <input
                    value={acceptorSmiles}
                    onChange={(e) => setAcceptorSmiles(e.target.value)}
                    placeholder="可选：受体 SMILES (留空用槽 B)"
                    className="studio-input mono-num text-[11px]"
                  />
                </div>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void handleBuildDimer()}
                  className="studio-btn studio-btn-primary !h-8 !px-3.5 text-[11.5px]"
                >
                  <Layers size={13} />
                  <span>生成 3D π-π 二聚体并同步至双视口</span>
                </button>
                {dimerReport && (
                  <div
                    className="p-2.5 rounded-lg border mono-num text-[11px]"
                    style={{ borderColor: "var(--border-subtle)" }}
                  >
                    已生成 <strong>{dimerReport.donor_name}</strong> ({dimerReport.donor_atoms} 原子) +{" "}
                    <strong>{dimerReport.acceptor_name}</strong> ({dimerReport.acceptor_atoms} 原子) · 实际平面间距{" "}
                    {dimerReport.plane_separation_ang} Å · 最短分子间原子距{" "}
                    {dimerReport.min_intermolecular_distance_ang} Å
                  </div>
                )}
              </div>

              {/* Periodic Blend Box Builder */}
              <div
                className="p-4 rounded-xl border space-y-3"
                style={{ backgroundColor: "var(--bg-primary)", borderColor: "var(--border-subtle)" }}
              >
                <div className="text-[12.5px] font-semibold">
                  3D 周期性给受体共混盒构建器 (Packmol-Style Collision-Free Cell)
                </div>
                <p className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                  按目标初始密度自动解算立方晶胞边长并交错排布给体/受体分子，自动写入 <code>Cell(a,b,c)</code> 供 WebGPU 3D 视口渲染晶胞框并直通 DynaMol/GROMACS NPT 压盒。
                </p>
                <div className="grid grid-cols-3 gap-2.5">
                  <div>
                    <label className="block text-[10.5px] mb-1">组分 A (当前画布) 数</label>
                    <input
                      type="number"
                      min={1}
                      max={128}
                      value={countA}
                      onChange={(e) => setCountA(Number(e.target.value))}
                      className="studio-input w-full mono-num"
                    />
                  </div>
                  <div>
                    <label className="block text-[10.5px] mb-1">组分 B (受体/槽 B) 数</label>
                    <input
                      type="number"
                      min={0}
                      max={128}
                      value={countB}
                      onChange={(e) => setCountB(Number(e.target.value))}
                      className="studio-input w-full mono-num"
                    />
                  </div>
                  <div>
                    <label className="block text-[10.5px] mb-1">初始密度 (g/cm³)</label>
                    <input
                      type="number"
                      step="0.05"
                      value={targetDensity}
                      onChange={(e) => setTargetDensity(Number(e.target.value))}
                      className="studio-input w-full mono-num"
                    />
                  </div>
                </div>
                <input
                  value={partnerSmiles}
                  onChange={(e) => setPartnerSmiles(e.target.value)}
                  placeholder="可选：组分 B SMILES（留空自动读取聚合物工坊 Monomer B 槽）"
                  className="studio-input w-full mono-num text-[11px]"
                />
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void handleBuildBlendBox()}
                  className="studio-btn studio-btn-primary !h-8 !px-3.5 text-[11.5px]"
                >
                  <Box size={13} />
                  <span>构建 3D 周期共混晶胞盒</span>
                </button>
                {boxReport && (
                  <div
                    className="p-2.5 rounded-lg border mono-num text-[11px]"
                    style={{ borderColor: "var(--border-subtle)" }}
                  >
                    晶胞边长: <strong>{boxReport.box_length_ang.toFixed(2)} Å</strong> ({boxReport.box_length_nm.toFixed(3)} nm) · 总分子数{" "}
                    {boxReport.total_molecules} ({boxReport.total_atoms} 原子) · 实际密度{" "}
                    {boxReport.effective_density_g_cm3.toFixed(3)} g/cm³
                  </div>
                )}
              </div>
            </div>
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
            <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
              {/* 9-Engine Unified QC Input Generator */}
              <div
                className="p-4 rounded-xl border space-y-3"
                style={{ backgroundColor: "var(--bg-primary)", borderColor: "var(--border-subtle)" }}
              >
                <div className="text-[12.5px] font-semibold">
                  9 引擎统一量子化学输入卡编排 (CalChem / Gaussian / ORCA / REST / PySCF / xTB / Q-Chem / CP2K / VASP)
                </div>
                <div className="grid grid-cols-3 gap-2">
                  <div>
                    <label className="block text-[10.5px] mb-1">目标量化引擎</label>
                    <select
                      value={qcEngine}
                      onChange={(e) => setQcEngine(e.target.value as QcEngineExportId)}
                      className="studio-input w-full text-[11px]"
                    >
                      {QC_ENGINES.map((eng) => (
                        <option key={eng.id} value={eng.id}>
                          {eng.label}
                        </option>
                      ))}
                    </select>
                  </div>
                  <div>
                    <label className="block text-[10.5px] mb-1">泛函 / 方法</label>
                    <input
                      value={qcMethod}
                      onChange={(e) => setQcMethod(e.target.value)}
                      className="studio-input w-full mono-num text-[11px]"
                    />
                  </div>
                  <div>
                    <label className="block text-[10.5px] mb-1">基组 / 赝势</label>
                    <input
                      value={qcBasis}
                      onChange={(e) => setQcBasis(e.target.value)}
                      className="studio-input w-full mono-num text-[11px]"
                    />
                  </div>
                </div>
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handleGenerateQcCard(false)}
                    className="studio-btn !h-7.5 !px-3 text-[11px]"
                  >
                    预览输入卡
                  </button>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handleGenerateQcCard(true)}
                    className="studio-btn studio-btn-primary !h-7.5 !px-3 text-[11px]"
                  >
                    <Download size={12} />
                    <span>下载标准输入文件</span>
                  </button>
                </div>
                <textarea
                  rows={8}
                  readOnly
                  value={qcPreview ?? ""}
                  placeholder="点击“预览输入卡”生成对应引擎的完整电荷/自旋/笛卡尔或分数坐标输入文件..."
                  className="studio-input w-full mono-num text-[10.5px] !h-auto py-1.5"
                />
              </div>

              {/* dynamol.run_bundle.v1 + WaveCraft / MolNova Handoff */}
              <div
                className="p-4 rounded-xl border space-y-3"
                style={{ backgroundColor: "var(--bg-primary)", borderColor: "var(--border-subtle)" }}
              >
                <div className="text-[12.5px] font-semibold">
                  一键导出 dynamol.run_bundle.v1 & 移交 MolNova (600 DPI) / WaveCraft
                </div>
                <div>
                  <label className="block text-[10.5px] mb-1" style={{ color: "var(--text-muted)" }}>
                    本地输出目录绝对路径（自动生成 frame.gro / 相对路径 system.top / itp/*.itp / md.mdp / workflow.json / provenance.json / outputs/molnova_scene.json）
                  </label>
                  <input
                    value={mdOutDir}
                    onChange={(e) => setMdOutDir(e.target.value)}
                    placeholder="请输入本地绝对目录路径..."
                    className="studio-input w-full mono-num text-[11px]"
                  />
                </div>
                <div className="grid grid-cols-4 gap-2">
                  <div>
                    <label className="block text-[10.5px] mb-1">MD 引擎</label>
                    <select
                      value={mdEngine}
                      onChange={(e) => setMdEngine(e.target.value as typeof mdEngine)}
                      className="studio-input w-full text-[11px]"
                    >
                      <option value="dynamol">DynaMol</option>
                      <option value="gromacs">GROMACS</option>
                      <option value="lammps">LAMMPS</option>
                    </select>
                  </div>
                  <div>
                    <label className="block text-[10.5px] mb-1">温度 (K)</label>
                    <input
                      type="number"
                      value={tempK}
                      onChange={(e) => setTempK(Number(e.target.value))}
                      className="studio-input w-full mono-num text-[11px]"
                    />
                  </div>
                  <div>
                    <label className="block text-[10.5px] mb-1">步长 (ps)</label>
                    <input
                      type="number"
                      step="0.001"
                      value={dtPs}
                      onChange={(e) => setDtPs(Number(e.target.value))}
                      className="studio-input w-full mono-num text-[11px]"
                    />
                  </div>
                  <div>
                    <label className="block text-[10.5px] mb-1">总步数</label>
                    <input
                      type="number"
                      step="50000"
                      value={nsteps}
                      onChange={(e) => setNsteps(Number(e.target.value))}
                      className="studio-input w-full mono-num text-[11px]"
                    />
                  </div>
                </div>

                {(thinFilm3dc || energygrps.length > 0 || freezegrps.length > 0 || evapZNm !== null) && (
                  <div
                    className="flex flex-wrap items-center gap-1.5 px-2.5 py-1.5 rounded-lg border text-[10.5px] mono-num"
                    style={{ borderColor: "var(--border-subtle)", color: "var(--accent-primary)" }}
                  >
                    {thinFilm3dc && <span>3dc=on</span>}
                    {energygrps.length > 0 && <span>energygrps={energygrps.join(",")}</span>}
                    {freezegrps.length > 0 && <span>freezegrps={freezegrps.join(",")}</span>}
                    {evapZNm !== null && <span>evap_z={evapZNm.toFixed(3)} nm</span>}
                    <button
                      type="button"
                      onClick={() => {
                        setEnergygrps([]);
                        setFreezegrps([]);
                        setEvapZNm(null);
                      }}
                      className="ml-auto underline opacity-80 hover:opacity-100 cursor-pointer"
                    >
                      清除蒸发参数
                    </button>
                  </div>
                )}

                <div className="flex flex-wrap items-center gap-2">
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handleExportMdBundle()}
                    className="studio-btn studio-btn-primary !h-7.5 !px-3 text-[11.5px]"
                  >
                    <Send size={12} />
                    <span>一键导出 dynamol.run_bundle.v1</span>
                  </button>
                  <button
                    type="button"
                    aria-label="Verify existing bundle"
                    disabled={busy || verifyBusy}
                    onClick={() => void handleVerifyBundle(mdOutDir)}
                    className="studio-btn !h-7.5 !px-2.5 text-[11px]"
                  >
                    <ShieldCheck size={12} />
                    <span>{verifyBusy ? "核验中…" : "核验已有溯源包"}</span>
                  </button>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handleEcosystemHandoff("molnova", true)}
                    className="studio-btn !h-7.5 !px-2.5 text-[11px]"
                  >
                    <ExternalLink size={12} />
                    <span>移交 MolNova (600 DPI 场景)</span>
                  </button>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handleEcosystemHandoff("wavecraft", true)}
                    className="studio-btn !h-7.5 !px-2.5 text-[11px]"
                  >
                    <ExternalLink size={12} />
                    <span>移交 WaveCraft</span>
                  </button>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handleEcosystemHandoff("calchem", true)}
                    className="studio-btn !h-7.5 !px-2.5 text-[11px]"
                  >
                    <ExternalLink size={12} />
                    <span>移交 CalChem</span>
                  </button>
                </div>

                {recentBundleDirs.length > 0 && (
                  <div
                    aria-label="Recent verified bundle directories"
                    className="flex flex-wrap items-center gap-1.5 text-[10.5px]"
                  >
                    <span className="text-[10px]" style={{ color: "var(--text-muted)" }}>
                      最近核验目录:
                    </span>
                    {recentBundleDirs.map((dir) => (
                      <button
                        key={dir}
                        type="button"
                        aria-label={`Re-verify recent bundle ${dir}`}
                        disabled={busy || verifyBusy}
                        onClick={() => {
                          setMdOutDir(dir);
                          void handleVerifyBundle(dir);
                        }}
                        title={dir}
                        className="max-w-[260px] truncate rounded border px-2 py-0.5 font-mono text-[10px] hover:opacity-90 disabled:opacity-40"
                        style={{
                          borderColor: "var(--border-subtle)",
                          color: "var(--text-secondary)",
                        }}
                      >
                        {dir}
                      </button>
                    ))}
                    <button
                      type="button"
                      aria-label="Clear recent bundle directories"
                      onClick={() => {
                        clearRecentBundleDirs();
                        setRecentBundleDirs([]);
                      }}
                      className="rounded border px-1.5 py-0.5 text-[10px] text-rose-300 hover:border-rose-400"
                      style={{ borderColor: "var(--border-subtle)" }}
                    >
                      清空
                    </button>
                  </div>
                )}

                {mdBundleRes && (
                  <div
                    className="p-2.5 rounded-lg border space-y-1 text-[10.5px] mono-num"
                    style={{ borderColor: "var(--border-subtle)" }}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <div className="font-semibold text-emerald-400">
                        已落盘 {mdBundleRes.schema} ({mdBundleRes.files.length} 个文件，零绝对路径污染)
                      </div>
                      <button
                        type="button"
                        disabled={verifyBusy}
                        onClick={() => void handleVerifyBundle(mdBundleRes.bundle_dir)}
                        className="studio-btn !h-7 !px-2 text-[10.5px] shrink-0"
                      >
                        <ShieldCheck size={12} />
                        <span>{verifyBusy ? "核验中…" : "核验 SHA-256 溯源包"}</span>
                      </button>
                    </div>
                    {mdBundleRes.parameter_provenance && (
                      <div>
                        参数溯源: {mdBundleRes.parameter_provenance} · 二面角: {mdBundleRes.dihedrals_count ?? 0} · 1-4 Pairs: {mdBundleRes.pairs_count ?? 0}
                      </div>
                    )}
                    <div>2D/SMILES SHA-256: {mdBundleRes.sha256_chain.smiles_or_2d_sha256.slice(0, 20)}…</div>
                    <div>3D XYZ SHA-256: {mdBundleRes.sha256_chain.conformer_3d_xyz_sha256.slice(0, 20)}…</div>
                    <div>ITP 力场 SHA-256: {mdBundleRes.sha256_chain.forcefield_itp_sha256.slice(0, 20)}…</div>
                  </div>
                )}

                {bundleVerify && (
                  <div
                    className="p-2.5 rounded-lg border space-y-1 text-[10.5px] mono-num"
                    style={{
                      borderColor: bundleVerify.ok
                        ? "rgba(52,211,153,0.4)"
                        : "rgba(251,113,133,0.45)",
                      backgroundColor: bundleVerify.ok
                        ? "rgba(16,185,129,0.10)"
                        : "rgba(244,63,94,0.10)",
                    }}
                  >
                    <div className="flex items-start gap-1.5">
                      {bundleVerify.ok ? (
                        <CheckCircle2 size={13} style={{ color: "#34d399", marginTop: 1 }} />
                      ) : (
                        <AlertTriangle size={13} style={{ color: "#f87171", marginTop: 1 }} />
                      )}
                      <div className="space-y-1">
                        <div className={bundleVerify.ok ? "text-emerald-300" : "text-red-300"}>
                          {bundleVerify.ok
                            ? `SHA-256 溯源通过 · 已核验 ${bundleVerify.checked_files} 个文件`
                            : `溯源异常 · ${bundleVerify.mismatches} 处不匹配 / ${bundleVerify.missing_files} 处缺失`}
                        </div>
                        <div>核验目录: {bundleVerify.bundle_dir}</div>
                        <div className="flex flex-wrap gap-1">
                          {bundleVerify.schema_versions.map((schema) => (
                            <span
                              key={schema}
                              className="rounded border px-1.5 py-0.5"
                              style={{ borderColor: "var(--border-subtle)" }}
                            >
                              {schema}
                            </span>
                          ))}
                        </div>
                        {!bundleVerify.ok && (() => {
                          const unreadableChecks = bundleVerify.checks.filter(
                            (c) => c.status !== "ok" && c.status !== "mismatch" && c.status !== "missing"
                          );
                          return (
                            <>
                              <div
                                aria-label="OPV bundle failure summary"
                                className="flex flex-wrap gap-1 pt-0.5 text-[10px]"
                              >
                                {bundleVerify.checked_files === 0 && (
                                  <span className="rounded border border-rose-400/50 bg-rose-500/15 px-1.5 py-0.5 text-rose-200">
                                    无有效核验制品 (0 文件)
                                  </span>
                                )}
                                {unreadableChecks.length > 0 && (
                                  <span className="rounded border border-amber-400/50 bg-amber-500/15 px-1.5 py-0.5 text-amber-200">
                                    {unreadableChecks.length} 处不可读/畸形摘要
                                  </span>
                                )}
                                {bundleVerify.errors.length > 0 && (
                                  <span className="rounded border border-rose-400/50 bg-rose-500/15 px-1.5 py-0.5 text-rose-200">
                                    {bundleVerify.errors.length} 项清单/协议错误
                                  </span>
                                )}
                              </div>
                              <div className="text-red-400/90 space-y-0.5">
                                {bundleVerify.checks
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
                                {bundleVerify.errors.map((e, idx) => (
                                  <div key={`${e}:${idx}`} className="flex items-start gap-1">
                                    <span className="shrink-0 rounded border border-rose-400/40 bg-rose-500/10 px-1 text-[9px] font-semibold text-rose-200">
                                      {classifyBundleErrorTag(e)}
                                    </span>
                                    <span>{e}</span>
                                  </div>
                                ))}
                              </div>
                            </>
                          );
                        })()}
                        <div className="flex flex-wrap items-center gap-1.5 pt-1">
                          <button
                            type="button"
                            aria-label="Copy bundle report as Markdown"
                            onClick={() => void handleCopyBundleReport("markdown")}
                            className="rounded border px-1.5 py-0.5 text-[10px] hover:opacity-90"
                            style={{ borderColor: "var(--border-subtle)" }}
                          >
                            复制 Markdown
                          </button>
                          <button
                            type="button"
                            aria-label="Copy bundle report as JSON"
                            onClick={() => void handleCopyBundleReport("json")}
                            className="rounded border px-1.5 py-0.5 text-[10px] hover:opacity-90"
                            style={{ borderColor: "var(--border-subtle)" }}
                          >
                            复制 JSON
                          </button>
                          {bundleCopyStatus && (
                            <span role="status" className="text-[10px] text-sky-300">
                              {bundleCopyStatus}
                            </span>
                          )}
                        </div>
                      </div>
                    </div>
                  </div>
                )}

                {handoffRes && (
                  <div
                    className="p-2.5 rounded-lg border space-y-1 text-[10.5px] mono-num"
                    style={{ borderColor: "var(--border-subtle)" }}
                  >
                    <div>
                      目标: <strong>{handoffRes.target}</strong> ·{" "}
                      {handoffRes.launched
                        ? "已拉起本地进程"
                        : "已生成标准协议清单（可在终端执行下方命令）"}
                    </div>
                    <div style={{ color: "var(--text-muted)" }}>{handoffRes.cli_command}</div>
                  </div>
                )}
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
