import React, { useState } from "react";
import { Box, Layers } from "lucide-react";
import { molApi } from "../../../services/api";
import type {
  BlendBoxReport,
  DimerBuildReport,
  ViewLayoutMode,
} from "../../../types/studio";

export interface OpvDimerBlendPanelProps {
  busy: boolean;
  onBusyChange: (busy: boolean) => void;
  onError: (msg: string | null) => void;
  runTask: <T>(label: string, fn: () => Promise<T>) => Promise<T | null | undefined>;
  onLayoutModeChange: (mode: ViewLayoutMode) => void;
}

export const OpvDimerBlendPanel: React.FC<OpvDimerBlendPanelProps> = ({
  busy,
  onBusyChange,
  onError,
  runTask,
  onLayoutModeChange,
}) => {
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

  const handleBuildDimer = async () => {
    onBusyChange(true);
    onError(null);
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
        onLayoutModeChange("split");
      }
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e));
    } finally {
      onBusyChange(false);
    }
  };

  const handleBuildBlendBox = async () => {
    onBusyChange(true);
    onError(null);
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
        onLayoutModeChange("3d");
      }
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e));
    } finally {
      onBusyChange(false);
    }
  };

  return (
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
  );
};
