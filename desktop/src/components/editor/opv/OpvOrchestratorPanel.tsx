import React, { useState } from "react";
import { Download, ExternalLink, Send, ShieldCheck } from "lucide-react";
import { molApi, type BundleVerificationReport } from "../../../services/api";
import {
  OpvBundleVerifyPanel,
  formatBundleVerificationMarkdown,
} from "./OpvBundleVerifyPanel";
import type {
  EcosystemHandoffResult,
  MdBundleExportResult,
  OpvQcCouplingsV1,
  QcEngineExportId,
} from "../../../types/studio";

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

export const QC_ENGINES: Array<{ id: QcEngineExportId; label: string; ext: string }> = [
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

export interface OpvOrchestratorPanelProps {
  moleculeName?: string;
  busy: boolean;
  onBusyChange: (busy: boolean) => void;
  onError: (msg: string | null) => void;
  manualSmiles: string;
  mdOutDir: string;
  onMdOutDirChange: (dir: string) => void;
  mdEngine: "dynamol" | "gromacs" | "lammps";
  onMdEngineChange: (engine: "dynamol" | "gromacs" | "lammps") => void;
  qcCouplings: OpvQcCouplingsV1 | null;
  externalItpText: string;
  thinFilm3dc: boolean;
  hpcScheduler: string;
  energygrps: string[];
  freezegrps: string[];
  evapZNm: number | null;
  onClearEvapParams: () => void;
}

export const OpvOrchestratorPanel: React.FC<OpvOrchestratorPanelProps> = ({
  moleculeName,
  busy,
  onBusyChange,
  onError,
  manualSmiles,
  mdOutDir,
  onMdOutDirChange,
  mdEngine,
  onMdEngineChange,
  qcCouplings,
  externalItpText,
  thinFilm3dc,
  hpcScheduler,
  energygrps,
  freezegrps,
  evapZNm,
  onClearEvapParams,
}) => {
  const [qcEngine, setQcEngine] = useState<QcEngineExportId>("calchem");
  const [qcMethod, setQcMethod] = useState("B3LYP");
  const [qcBasis, setQcBasis] = useState("def2-SVP");
  const [qcPreview, setQcPreview] = useState<string | null>(null);

  const [tempK, setTempK] = useState(300.0);
  const [dtPs, setDtPs] = useState(0.002);
  const [nsteps, setNsteps] = useState(500000);
  const [mdBundleRes, setMdBundleRes] = useState<MdBundleExportResult | null>(null);
  const [bundleVerify, setBundleVerify] = useState<BundleVerificationReport | null>(null);
  const [verifyBusy, setVerifyBusy] = useState(false);
  const [bundleCopyStatus, setBundleCopyStatus] = useState<string | null>(null);
  const [recentBundleDirs, setRecentBundleDirs] = useState<string[]>(() => loadRecentBundleDirs());
  const [handoffRes, setHandoffRes] = useState<EcosystemHandoffResult | null>(null);

  const handleGenerateQcCard = async (download: boolean) => {
    onBusyChange(true);
    onError(null);
    try {
      const res = await molApi.exportQcInput(qcEngine, undefined, qcMethod, qcBasis);
      setQcPreview(res.content);
      if (download) {
        const spec = QC_ENGINES.find((item) => item.id === qcEngine);
        const blob = new Blob([res.content], { type: "text/plain;charset=utf-8" });
        const url = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = url;
        a.download = `${moleculeName || "molforge"}_${qcEngine}.${spec?.ext || "inp"}`;
        a.click();
        URL.revokeObjectURL(url);
      }
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e));
    } finally {
      onBusyChange(false);
    }
  };

  const handleExportMdBundle = async () => {
    if (!mdOutDir.trim()) {
      onError("请填写本地绝对输出目录路径（例如输出到你的模拟运行目录）");
      return;
    }
    onBusyChange(true);
    onError(null);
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
      onError(e instanceof Error ? e.message : String(e));
    } finally {
      onBusyChange(false);
    }
  };

  const handleVerifyBundle = async (bundleDir: string) => {
    const trimmed = bundleDir.trim();
    if (!trimmed) {
      onError("请先填写待核验的 dynamol.run_bundle.v1 本地绝对目录路径");
      return;
    }
    setVerifyBusy(true);
    setBundleVerify(null);
    setBundleCopyStatus(null);
    onError(null);
    try {
      const res = await molApi.verifyOpvBundle(trimmed);
      setBundleVerify(res.report);
      setRecentBundleDirs((prev) => recordRecentBundleDir(prev, trimmed));
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e));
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
      onError("请先填写本地绝对工作目录以落盘移交协议清单（molnova.scene.v1 / .xyz / bundle.json）");
      return;
    }
    onBusyChange(true);
    onError(null);
    try {
      const res = await molApi.opvHandoff({
        target,
        out_dir: mdOutDir.trim(),
        launch,
      });
      setHandoffRes(res.result);
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e));
    } finally {
      onBusyChange(false);
    }
  };

  return (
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
            onChange={(e) => onMdOutDirChange(e.target.value)}
            placeholder="请输入本地绝对目录路径..."
            className="studio-input w-full mono-num text-[11px]"
          />
        </div>
        <div className="grid grid-cols-4 gap-2">
          <div>
            <label className="block text-[10.5px] mb-1">MD 引擎</label>
            <select
              value={mdEngine}
              onChange={(e) => onMdEngineChange(e.target.value as typeof mdEngine)}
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
              onClick={onClearEvapParams}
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
                  onMdOutDirChange(dir);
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
          <OpvBundleVerifyPanel
            report={bundleVerify}
            copyStatus={bundleCopyStatus}
            onCopyReport={(format) => void handleCopyBundleReport(format)}
          />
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
  );
};
