import React, { useState } from "react";
import { CheckCircle2, Cpu, FileCode2, SlidersHorizontal } from "lucide-react";
import { molApi } from "../../../services/api";
import type {
  ExternalItpSummary,
  OpvQcCouplingsV1,
} from "../../../types/studio";

interface QcForceFieldPanelProps {
  outDir: string;
  qcCouplings: OpvQcCouplingsV1 | null;
  onChangeQcCouplings: (val: OpvQcCouplingsV1 | null) => void;
  externalItpText: string;
  onChangeExternalItpText: (val: string) => void;
  thinFilm3dc: boolean;
  onChangeThinFilm3dc: (val: boolean) => void;
  hpcScheduler: string;
  onChangeHpcScheduler: (val: string) => void;
  onError: (msg: string | null) => void;
}

export const QcForceFieldPanel: React.FC<QcForceFieldPanelProps> = ({
  outDir,
  qcCouplings,
  onChangeQcCouplings,
  externalItpText,
  onChangeExternalItpText,
  thinFilm3dc,
  onChangeThinFilm3dc,
  hpcScheduler,
  onChangeHpcScheduler,
  onError,
}) => {
  const [busy, setBusy] = useState(false);

  // CalChem CLI runner state
  const [xc, setXc] = useState("b3lyp");
  const [basis, setBasis] = useState("sto-3g");
  const [useGpu, setUseGpu] = useState(false);
  const [writeFchk, setWriteFchk] = useState(true);

  // Dihedral RB PES fitter state
  const [ai, setAi] = useState(1);
  const [aj, setAj] = useState(2);
  const [ak, setAk] = useState(3);
  const [al, setAl] = useState(4);
  const [scanText, setScanText] = useState(
    "0, 0.0\n30, 3.2\n60, 8.5\n90, 14.1\n120, 9.0\n150, 3.1\n180, 0.4"
  );
  const [energiesInKcal, setEnergiesInKcal] = useState(false);

  // External .itp validation & QC refinement state
  const [itpSummary, setItpSummary] = useState<ExternalItpSummary | null>(null);
  const [refineMsg, setRefineMsg] = useState<string | null>(null);

  const handleRefineItpWithQc = async () => {
    if (!externalItpText.trim()) {
      onError("请先在文本框中粘贴基础 .itp 拓扑，再执行 QC 电荷/RB 参数回灌");
      return;
    }
    if (!qcCouplings) {
      onError("请先运行 CalChem CLI 或拟合 RB 二面角，以生成可回灌的 opv.qc_couplings.v1");
      return;
    }
    setBusy(true);
    setRefineMsg(null);
    onError(null);
    try {
      const res = await molApi.refineItp(externalItpText, qcCouplings, 0);
      onChangeExternalItpText(res.result.refined_itp);
      setRefineMsg(
        `已回灌 ${res.result.charges_patched} 个电荷与 ${res.result.dihedrals_patched} 条 RB 二面角 (Q=${res.result.net_charge_after.toFixed(5)}, SHA256=${res.result.refined_itp_sha256.slice(0, 12)}…)`
      );
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleRunCalchemCli = async () => {
    if (!outDir.trim()) {
      onError("请先在 Tab 3 或下方填写本地绝对输出目录路径，用于存放 CalChem 计算输出与 .fchk");
      return;
    }
    setBusy(true);
    onError(null);
    try {
      const res = await molApi.opvQcCouplings({
        out_dir: outDir.trim(),
        xc: xc.trim() || "b3lyp",
        basis: basis.trim() || "sto-3g",
        gpu: useGpu,
        write_fchk: writeFchk,
      });
      onChangeQcCouplings(res.couplings);
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleFitDihedralRb = async () => {
    setBusy(true);
    onError(null);
    try {
      const points: Array<[number, number]> = [];
      for (const rawLine of scanText.split(/\r?\n/)) {
        const line = rawLine.trim();
        if (!line || line.startsWith("#")) continue;
        const parts = line.split(/[,\s]+/).map(Number);
        if (parts.length >= 2 && Number.isFinite(parts[0]) && Number.isFinite(parts[1])) {
          points.push([parts[0], parts[1]]);
        }
      }
      if (points.length < 6) {
        onError("至少需要 6 个 (二面角°, 能量) 扫描点才能拟合 6 项 Ryckaert-Bellemans 参数");
        return;
      }
      const res = await molApi.opvFitDihedralRb({
        points,
        energies_in_kcal: energiesInKcal,
      });
      const newFit = {
        ai,
        aj,
        ak,
        al,
        rb_coeffs_kj_mol: res.rb_coeffs_kj_mol,
        rmse_kj_mol: res.rmse_kj_mol,
        source: `${xc.toUpperCase()}/${basis}`,
      };
      const base: OpvQcCouplingsV1 = qcCouplings ?? {
        schema: "opv.qc_couplings.v1",
        molecule_name: "current_molecule",
        engine: "calchem",
        engine_version: "0.9.0",
        method: `${xc.toUpperCase()}/${basis}`,
        charge_model: "RESP",
        atomic_charges: [],
        dihedral_fits: [],
      };
      onChangeQcCouplings({
        ...base,
        dihedral_fits: [...base.dihedral_fits, newFit],
      });
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleValidateItp = async () => {
    if (!externalItpText.trim()) {
      setItpSummary(null);
      return;
    }
    setBusy(true);
    onError(null);
    try {
      const res = await molApi.opvImportItp({ itp_text: externalItpText });
      setItpSummary(res.summary);
    } catch (e) {
      setItpSummary(null);
      onError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="space-y-4">
      {/* Section 1: CalChem v0.9.0 Live CLI Bridge */}
      <div
        className="p-3.5 rounded-xl border space-y-2.5"
        style={{ backgroundColor: "var(--bg-primary)", borderColor: "var(--border-subtle)" }}
      >
        <div className="flex items-center justify-between">
          <div className="text-[12px] font-semibold flex items-center gap-1.5">
            <Cpu size={13.5} style={{ color: "var(--accent-primary)" }} />
            <span>1. CalChem v0.9.0 实时量子化学参数化 (opv.qc_couplings.v1)</span>
          </div>
          {qcCouplings && (
            <span className="text-[10.5px] text-emerald-400 flex items-center gap-1">
              <CheckCircle2 size={12} />
              已挂载 ({qcCouplings.charge_model}, {qcCouplings.dihedral_fits.length} RB 拟合)
            </span>
          )}
        </div>
        <div className="grid grid-cols-4 gap-2 items-end">
          <div>
            <label className="block text-[10.5px] mb-1">泛函 (XC)</label>
            <input
              value={xc}
              onChange={(e) => setXc(e.target.value)}
              className="studio-input w-full text-[11px]"
            />
          </div>
          <div>
            <label className="block text-[10.5px] mb-1">基组 (Basis)</label>
            <input
              value={basis}
              onChange={(e) => setBasis(e.target.value)}
              className="studio-input w-full text-[11px]"
            />
          </div>
          <label className="flex items-center gap-1.5 text-[11px] pb-1.5 cursor-pointer">
            <input
              type="checkbox"
              checked={useGpu}
              onChange={(e) => setUseGpu(e.target.checked)}
            />
            <span>启用 GPU</span>
          </label>
          <label className="flex items-center gap-1.5 text-[11px] pb-1.5 cursor-pointer">
            <input
              type="checkbox"
              checked={writeFchk}
              onChange={(e) => setWriteFchk(e.target.checked)}
            />
            <span>输出 .fchk (WaveCraft)</span>
          </label>
        </div>
        <div className="flex items-center gap-2">
          <button
            type="button"
            disabled={busy}
            onClick={() => void handleRunCalchemCli()}
            className="studio-btn studio-btn-primary !h-7.5 !px-3 text-[11px]"
          >
            运行 CalChem CLI 提取电荷/能级
          </button>
          {qcCouplings && (
            <button
              type="button"
              onClick={() => onChangeQcCouplings(null)}
              className="studio-btn !h-7.5 !px-2.5 text-[11px]"
            >
              清空已挂载参数
            </button>
          )}
        </div>
        {qcCouplings && (
          <div
            className="p-2 rounded-lg border text-[10.5px] mono-num space-y-0.5"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            <div>
              引擎: {qcCouplings.engine} {qcCouplings.engine_version} · 方法: {qcCouplings.method}
            </div>
            {qcCouplings.total_energy_hartree != null && (
              <div>
                E_total = {qcCouplings.total_energy_hartree.toFixed(6)} Ha · Gap ={" "}
                {qcCouplings.gap_ev != null ? `${qcCouplings.gap_ev.toFixed(3)} eV` : "-"} · 电荷数:{" "}
                {qcCouplings.atomic_charges.length}
              </div>
            )}
            {qcCouplings.fchk_path && <div>WaveCraft .fchk: {qcCouplings.fchk_path}</div>}
          </div>
        )}
      </div>

      {/* Section 2: 6-Term Ryckaert-Bellemans Dihedral PES Fitter */}
      <div
        className="p-3.5 rounded-xl border space-y-2.5"
        style={{ backgroundColor: "var(--bg-primary)", borderColor: "var(--border-subtle)" }}
      >
        <div className="text-[12px] font-semibold flex items-center gap-1.5">
          <SlidersHorizontal size={13.5} style={{ color: "var(--accent-primary)" }} />
          <span>2. 柔性二面角 6 项 Ryckaert-Bellemans (funct=3) 最小二乘拟合</span>
        </div>
        <div className="grid grid-cols-5 gap-2 items-end">
          <div>
            <label className="block text-[10.5px] mb-1">ai (1-based)</label>
            <input
              type="number"
              min={1}
              value={ai}
              onChange={(e) => setAi(Number(e.target.value))}
              className="studio-input w-full mono-num text-[11px]"
            />
          </div>
          <div>
            <label className="block text-[10.5px] mb-1">aj</label>
            <input
              type="number"
              min={1}
              value={aj}
              onChange={(e) => setAj(Number(e.target.value))}
              className="studio-input w-full mono-num text-[11px]"
            />
          </div>
          <div>
            <label className="block text-[10.5px] mb-1">ak</label>
            <input
              type="number"
              min={1}
              value={ak}
              onChange={(e) => setAk(Number(e.target.value))}
              className="studio-input w-full mono-num text-[11px]"
            />
          </div>
          <div>
            <label className="block text-[10.5px] mb-1">al</label>
            <input
              type="number"
              min={1}
              value={al}
              onChange={(e) => setAl(Number(e.target.value))}
              className="studio-input w-full mono-num text-[11px]"
            />
          </div>
          <label className="flex items-center gap-1.5 text-[11px] pb-1.5 cursor-pointer">
            <input
              type="checkbox"
              checked={energiesInKcal}
              onChange={(e) => setEnergiesInKcal(e.target.checked)}
            />
            <span>能量单位 kcal/mol</span>
          </label>
        </div>
        <textarea
          rows={3}
          value={scanText}
          onChange={(e) => setScanText(e.target.value)}
          placeholder="每行: 二面角(deg), 相对能量(kJ/mol 或 Hartree)"
          className="studio-input w-full mono-num text-[11px]"
        />
        <button
          type="button"
          disabled={busy}
          onClick={() => void handleFitDihedralRb()}
          className="studio-btn !h-7.5 !px-3 text-[11px]"
        >
          拟合 RB 系数并注入当前力场
        </button>
      </div>

      {/* Section 3: External .itp Importer & DynaMol 3dc / HPC Scheduler */}
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
        <div
          className="p-3.5 rounded-xl border space-y-2"
          style={{ backgroundColor: "var(--bg-primary)", borderColor: "var(--border-subtle)" }}
        >
          <div className="text-[12px] font-semibold flex items-center gap-1.5">
            <FileCode2 size={13.5} style={{ color: "var(--accent-primary)" }} />
            <span>3. 外部专业力场 .itp 导入 (Sobtop / Multiwfn / OpenFF)</span>
          </div>
          <textarea
            rows={4}
            value={externalItpText}
            onChange={(e) => onChangeExternalItpText(e.target.value)}
            placeholder="粘贴 Sobtop / OpenFF / acpype 生成的 .itp 内容（留空则使用内置化学环境 GAFF2 + QC 覆盖）..."
            className="studio-input w-full min-h-[104px] mono-num text-[10.5px] leading-relaxed"
          />
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleValidateItp()}
              className="studio-btn !h-7 !px-2.5 text-[11px]"
            >
              校验外部 .itp 拓扑与电中性
            </button>
            <button
              type="button"
              disabled={busy || !qcCouplings || !externalItpText.trim()}
              onClick={() => void handleRefineItpWithQc()}
              className="studio-btn studio-btn-primary !h-7 !px-2.5 text-[11px]"
              title="将已挂载的 CalChem/QC 电荷与 RB 系数自动回灌至 .itp 并保留 sp² 反常二面角"
            >
              一键回灌 QC 参数至 .itp
            </button>
          </div>
          {refineMsg && (
            <div className="text-[10.5px] mono-num text-cyan-300">{refineMsg}</div>
          )}
          {itpSummary && (
            <div className="text-[10.5px] mono-num text-emerald-400">
              有效 ({itpSummary.source_hint}): {itpSummary.moleculetype_name} ·{" "}
              {itpSummary.atom_count} 原子 · Q={itpSummary.net_charge.toFixed(4)} ·{" "}
              {itpSummary.dihedrals_count} 二面角 · {itpSummary.pairs_count} 1-4 pairs
            </div>
          )}
        </div>

        <div
          className="p-3.5 rounded-xl border space-y-2.5"
          style={{ backgroundColor: "var(--bg-primary)", borderColor: "var(--border-subtle)" }}
        >
          <div className="text-[12px] font-semibold">
            4. DynaMol v1.18+ 薄膜 3dc 与 HPC 集群作业闭环
          </div>
          <label className="flex items-center gap-2 text-[11.5px] cursor-pointer">
            <input
              type="checkbox"
              checked={thinFilm3dc}
              onChange={(e) => onChangeThinFilm3dc(e.target.checked)}
            />
            <span>启用 OPV 薄膜 Slab 静电修正 (ewald-geometry = 3dc)</span>
          </label>
          <div>
            <label className="block text-[10.5px] mb-1">
              HPC 调度器脚本 (submit_hpc.sh + verify_provenance.py)
            </label>
            <select
              value={hpcScheduler}
              onChange={(e) => onChangeHpcScheduler(e.target.value)}
              className="studio-input w-full text-[11px]"
            >
              <option value="">不生成 HPC 提交脚本（仅本地运行）</option>
              <option value="slurm">Slurm (sbatch + GPU)</option>
              <option value="pbs">PBS / Torque (qsub)</option>
              <option value="lsf">LSF (bsub)</option>
            </select>
          </div>
          <div className="text-[10.5px]" style={{ color: "var(--text-muted)" }}>
            配置将自动随导出 dynamol.run_bundle.v1 一起落盘，并写入诚实的参数溯源标签 (parameter_provenance)。
          </div>
        </div>
      </div>
    </div>
  );
};
