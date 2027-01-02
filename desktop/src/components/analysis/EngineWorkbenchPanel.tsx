import React, { useState } from "react";
import { Cpu, FileCode2, Play } from "lucide-react";
import { molApi } from "../../services/api";
import type {
  AnalysisRunResult,
  CalChemRunResult,
  ExternalEngineStatus,
  GromacsPipelineResult,
  MultiwfnRunResult,
} from "../../types/studio";

type EngineTab = "calchem" | "xtb" | "orca_g16" | "multiwfn" | "gromacs";

export interface EngineWorkbenchPanelProps {
  enginesStatus: ExternalEngineStatus[];
  calchemBasisSets: string[];
  calchemResult: CalChemRunResult | null;
  multiwfnResult: MultiwfnRunResult | null;
  gromacsResult: GromacsPipelineResult | null;
  summaryName: string;
  onCalchemResult: (result: CalChemRunResult) => void;
  onMultiwfnResult: (result: MultiwfnRunResult, analysis: AnalysisRunResult) => void;
  onGromacsResult: (result: GromacsPipelineResult) => void;
  refreshScene: () => Promise<void>;
  submitBackgroundJob: (
    kind: string,
    label: string,
    params?: Record<string, unknown>
  ) => Promise<void>;
  setRoute: (route: "jobs") => void;
  pushNotification: (level: "success" | "error", title: string, detail?: string) => void;
}

export const EngineWorkbenchPanel: React.FC<EngineWorkbenchPanelProps> = ({
  enginesStatus,
  calchemBasisSets,
  calchemResult,
  multiwfnResult,
  gromacsResult,
  summaryName,
  onCalchemResult,
  onMultiwfnResult,
  onGromacsResult,
  refreshScene,
  submitBackgroundJob,
  setRoute,
  pushNotification,
}) => {
  const [engineTab, setEngineTab] = useState<EngineTab>("calchem");
  const [ccMethod, setCcMethod] = useState("rhf");
  const [ccBasis, setCcBasis] = useState("sto-3g");
  const [extEngine, setExtEngine] = useState<"orca" | "gaussian">("orca");
  const [extKeywords, setExtKeywords] = useState("! HF STO-3G");
  const [mwfnTask, setMwfnTask] = useState("WFN-12");
  const [gmxTemp, setGmxTemp] = useState(298.15);
  const [gmxSteps, setGmxSteps] = useState(500000);
  const [activeGmxTab, setActiveGmxTab] = useState("minim.mdp");
  const [engineBusy, setEngineBusy] = useState(false);

  const engineAvailable = (id: string) =>
    enginesStatus.find((engine) => engine.id === id)?.available ?? false;

  const runCalchem = async () => {
    setEngineBusy(true);
    try {
      const res = await molApi.runCalchem({ mode: "sp", method: ccMethod, basis: ccBasis });
      onCalchemResult(res);
      if (res.ok && res.total_energy_hartree != null) {
        pushNotification("success", "CalChem SCF 计算完成", `E = ${res.total_energy_hartree.toFixed(6)} Hartree`);
      } else {
        pushNotification("error", "CalChem SCF 未成功", res.error ?? "无能量输出");
      }
    } catch (err) {
      pushNotification("error", "CalChem SCF 失败", String(err));
    } finally {
      setEngineBusy(false);
    }
  };

  const runXtb = async () => {
    setEngineBusy(true);
    try {
      const res = await molApi.runXtb({ gfn_level: 2, apply_geometry: true });
      await refreshScene();
      if (res.ok && res.energy_hartree != null) {
        pushNotification("success", "GFN2-xTB 优化已收敛", `E = ${res.energy_hartree.toFixed(6)} Hartree`);
      } else {
        pushNotification("error", "GFN2-xTB 未成功", res.error ?? "无能量输出");
      }
    } catch (err) {
      pushNotification("error", "GFN2-xTB 优化失败", String(err));
    } finally {
      setEngineBusy(false);
    }
  };

  const runMultiwfn = async () => {
    setEngineBusy(true);
    try {
      let inpFile: string | undefined;
      if (mwfnTask !== "WFN-12" && window.molforgeDesktop) {
        const dlg = await window.molforgeDesktop.dialogs.openQcLogFile();
        if (dlg.cancelled || !dlg.filePath) {
          setEngineBusy(false);
          return;
        }
        inpFile = dlg.filePath;
      }
      const res = await molApi.runMultiwfn({ analysis_id: mwfnTask, input_file: inpFile });
      onMultiwfnResult(res, {
        analysis_id: res.analysis_id,
        title: `Multiwfn 3.8 实算 (${res.input_file})`,
        status: res.ok ? "completed" : "failed",
        summary: res.message,
        metrics: res.metrics,
        plot_x: res.plot_x,
        plot_y: res.plot_y,
        x_label: res.x_label,
        y_label: res.y_label,
      });
      pushNotification(res.ok ? "success" : "error", res.ok ? "Multiwfn 实算完成" : "Multiwfn 未产出真实数据", res.message);
    } catch (err) {
      pushNotification("error", "Multiwfn 运行失败", String(err));
    } finally {
      setEngineBusy(false);
    }
  };

  const runGromacs = async () => {
    setEngineBusy(true);
    try {
      const res = await molApi.generateGromacs({ temp_k: gmxTemp, nsteps_md: gmxSteps });
      onGromacsResult(res);
      pushNotification("success", "已生成 GROMACS MDP 与跑批脚本");
    } catch (err) {
      pushNotification("error", "GROMACS 输入生成失败", String(err));
    } finally {
      setEngineBusy(false);
    }
  };

  return (
    <section data-testid="engine-execution-deck" className="studio-surface p-3 space-y-3 text-[12px]">
      <div className="flex flex-wrap items-center justify-between gap-2 border-b pb-2" style={{ borderColor: "var(--border-subtle)" }}>
        <div className="flex items-center gap-1.5 font-semibold">
          <Cpu size={14} style={{ color: "var(--accent-primary)" }} />
          <span>真实科学计算引擎控制台</span>
        </div>
        <div className="flex flex-wrap items-center gap-1">
          {([
            { id: "calchem", label: "CalChem 从头算", ok: engineAvailable("calchem") },
            { id: "xtb", label: "GFN2-xTB 优化", ok: engineAvailable("xtb") },
            { id: "orca_g16", label: "ORCA / Gaussian", ok: engineAvailable("orca") || engineAvailable("gaussian") },
            { id: "multiwfn", label: "Multiwfn 波函数", ok: engineAvailable("multiwfn") },
            { id: "gromacs", label: "GROMACS MD", ok: engineAvailable("gromacs") },
          ] as const).map((tab) => (
            <button
              key={tab.id}
              type="button"
              data-testid={`engine-tab-${tab.id}`}
              onClick={() => setEngineTab(tab.id)}
              className="h-7 px-2.5 rounded-md text-[11.5px] flex items-center gap-1.5 cursor-pointer"
              style={{
                backgroundColor: engineTab === tab.id ? "var(--accent-soft)" : "var(--bg-secondary)",
                color: engineTab === tab.id ? "var(--accent-primary)" : "var(--text-secondary)",
                border: `1px solid ${engineTab === tab.id ? "var(--accent-primary)" : "var(--border-subtle)"}`,
              }}
            >
              <span className="w-1.5 h-1.5 rounded-full" style={{ backgroundColor: tab.ok ? "var(--accent-primary)" : "var(--text-muted)" }} />
              <span>{tab.label}</span>
            </button>
          ))}
        </div>
      </div>

      {engineTab === "calchem" && (
        <div className="space-y-2">
          <div className="flex flex-wrap items-center gap-2">
            <select value={ccMethod} onChange={(e) => setCcMethod(e.target.value)} className="studio-input !h-7">
              <option value="rhf">RHF (闭壳层 Hartree-Fock)</option>
              <option value="b3lyp">B3LYP (VWN-RPA 杂化 DFT)</option>
              <option value="b3lyp5">B3LYP5 (VWN-5 杂化 DFT)</option>
              <option value="pbe0">PBE0 (25% HF 杂化 DFT)</option>
              <option value="pbe">PBE (纯泛函 GGA)</option>
              <option value="blyp">BLYP (纯泛函 GGA)</option>
              <option value="cam-b3lyp">CAM-B3LYP (长程分离杂化)</option>
              <option value="wb97x-d">ωB97X-D (长程分离色散)</option>
              <option value="uhf">UHF (开壳层非限制 HF)</option>
              <option value="uks">UKS (开壳层非限制 DFT)</option>
            </select>
            <select value={ccBasis} onChange={(e) => setCcBasis(e.target.value)} className="studio-input !h-7">
              {calchemBasisSets.map((basis) => <option key={basis} value={basis}>{basis}</option>)}
            </select>
            <button type="button" data-testid="run-calchem-sp-btn" disabled={engineBusy || !engineAvailable("calchem")} onClick={() => void runCalchem()} className="studio-btn studio-btn-primary !h-7">
              <Play size={12} /><span>执行 SCF 单点能</span>
            </button>
            <button type="button" disabled={engineBusy || !engineAvailable("calchem")} onClick={() => { void submitBackgroundJob("calchem_opt", `CalChem 优化 (${ccMethod.toUpperCase()}/${ccBasis})`, { method: ccMethod, basis: ccBasis }); setRoute("jobs"); }} className="studio-btn !h-7">
              <span>提交量子几何优化 (后台)</span>
            </button>
          </div>
          {calchemResult?.ok && <div className="studio-inset p-2.5 grid grid-cols-2 md:grid-cols-4 gap-2 mono-num text-[11.5px]">
            <div><span style={{ color: "var(--text-muted)" }}>总能量: </span>{calchemResult.total_energy_hartree?.toFixed(6)} Eh</div>
            <div><span style={{ color: "var(--text-muted)" }}>HOMO: </span>{calchemResult.homo_ev != null ? calchemResult.homo_ev.toFixed(3) : "—"} eV</div>
            <div><span style={{ color: "var(--text-muted)" }}>LUMO: </span>{calchemResult.lumo_ev != null ? calchemResult.lumo_ev.toFixed(3) : "—"} eV</div>
            <div><span style={{ color: "var(--text-muted)" }}>偶极 / 基函数: </span>{calchemResult.dipole_magnitude_debye != null ? calchemResult.dipole_magnitude_debye.toFixed(3) : "—"} D / {calchemResult.n_ao ?? "—"}</div>
          </div>}
        </div>
      )}

      {engineTab === "xtb" && <div className="flex flex-wrap items-center justify-between gap-2">
        <div style={{ color: "var(--text-secondary)" }}>调用本机 `xtb.exe` 执行 GFN2-xTB 解析梯度几何优化，收敛后通过 CommandBus 写回 3D 坐标（支持 Ctrl+Z 撤销）。</div>
        <button type="button" data-testid="run-xtb-opt-btn" disabled={engineBusy || !engineAvailable("xtb")} onClick={() => void runXtb()} className="studio-btn studio-btn-primary !h-7"><Play size={12} /><span>立即执行 xTB 几何优化</span></button>
      </div>}

      {engineTab === "orca_g16" && <div className="flex flex-wrap items-center gap-2">
        <select value={extEngine} onChange={(e) => { const value = e.target.value as "orca" | "gaussian"; setExtEngine(value); setExtKeywords(value === "orca" ? "! HF STO-3G" : "#p HF/STO-3G"); }} className="studio-input !h-7">
          <option value="orca">ORCA 6.1.1 ({engineAvailable("orca") ? "已就绪" : "未找到"})</option>
          <option value="gaussian">Gaussian 16 ({engineAvailable("gaussian") ? "已就绪" : "未找到"})</option>
        </select>
        <input type="text" value={extKeywords} onChange={(e) => setExtKeywords(e.target.value)} className="studio-input !h-7 flex-1 min-w-[200px] mono-num" placeholder="输入方法与基组关键字..." />
        <button type="button" disabled={!engineAvailable(extEngine)} onClick={() => { void submitBackgroundJob(extEngine === "orca" ? "orca_sp" : "gaussian_sp", `${extEngine.toUpperCase()} · ${extKeywords} (${summaryName || ""})`, { keywords: extKeywords }); setRoute("jobs"); }} className="studio-btn studio-btn-primary !h-7"><Play size={12} /><span>提交至后台实算队列</span></button>
      </div>}

      {engineTab === "multiwfn" && <div className="space-y-2">
        <div className="flex flex-wrap items-center gap-2">
          <select value={mwfnTask} onChange={(e) => setMwfnTask(e.target.value)} className="studio-input !h-7">
            <option value="WFN-12">WFN-12 · NCI/RDG 弱相互作用散点（坐标=promolecular；选 .fchk/.wfn=波函数）</option>
            <option value="WFN-01">WFN-01 · 定量表面静电势 ESP（选 .fchk/.wfn/.molden，输出 Vs/MPI/面积）</option>
            <option value="WFN-06">WFN-06 · Mayer 键级实算（选 .fchk/.wfn/.molden）</option>
            <option value="WFN-08">WFN-08 · ADCH 原子电荷实算（选 .fchk/.wfn/.molden）</option>
          </select>
          <button type="button" data-testid="run-multiwfn-doc-btn" disabled={engineBusy || !engineAvailable("multiwfn")} onClick={() => void runMultiwfn()} className="studio-btn studio-btn-primary !h-7"><Play size={12} /><span>调用 Multiwfn.exe 实算</span></button>
        </div>
        {multiwfnResult && <div className="studio-inset p-2 mono-num text-[11px]" style={{ color: "var(--text-secondary)" }}>{multiwfnResult.message} · {multiwfnResult.stdout_tail}</div>}
      </div>}

      {engineTab === "gromacs" && <div className="space-y-2">
        <div className="flex flex-wrap items-center gap-2">
          <label className="flex items-center gap-1"><span>温度 (K)</span><input type="number" value={gmxTemp} onChange={(e) => setGmxTemp(Number(e.target.value))} className="studio-input !h-7 w-20 mono-num" /></label>
          <label className="flex items-center gap-1"><span>MD 步数</span><input type="number" value={gmxSteps} onChange={(e) => setGmxSteps(Number(e.target.value))} className="studio-input !h-7 w-24 mono-num" /></label>
          <button type="button" disabled={engineBusy} onClick={() => void runGromacs()} className="studio-btn studio-btn-primary !h-7"><FileCode2 size={12} /><span>生成 .mdp 与 gmx.exe 运行脚本</span></button>
        </div>
        {gromacsResult && <div className="space-y-1.5">
          <div className="flex gap-1">{Object.keys(gromacsResult.files).map((fname) => <button key={fname} type="button" onClick={() => setActiveGmxTab(fname)} className="studio-btn !h-6 !px-2 text-[11px]" style={activeGmxTab === fname ? { borderColor: "var(--accent-primary)", color: "var(--accent-primary)" } : undefined}>{fname}</button>)}</div>
          <pre className="p-2.5 rounded-lg mono-num text-[11px] max-h-[150px] studio-scroll" style={{ backgroundColor: "var(--bg-primary)", border: "1px solid var(--border-subtle)", userSelect: "text" }}>{gromacsResult.files[activeGmxTab] || ""}</pre>
        </div>}
      </div>}
    </section>
  );
};
