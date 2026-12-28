import React, { useEffect, useState } from "react";
import { ArrowRight, CheckCircle2, CloudFog, Layers, Sparkles } from "lucide-react";
import { molApi } from "../../../services/api";
import { useStudioStore } from "../../../store/useStudioStore";
import type { SlabBuildReport, SolventSpec } from "../../../types/studio";

interface EvapSlabPanelProps {
  slabReport: SlabBuildReport | null;
  onSlabBuilt: (report: SlabBuildReport) => void;
  onApplyToMdExport: (opts: {
    thinFilm3dc: boolean;
    energygrps: string[];
    freezegrps: string[];
    evapZNm: number;
  }) => void;
  onError: (msg: string | null) => void;
}

const FALLBACK_SOLVENTS: SolventSpec[] = [
  { id: "cf", name: "Chloroform (CF)", resname: "CLF", formula: "CHCl3", boiling_point_c: 61.2, liquid_density_g_cm3: 1.49, role: "solvent" },
  { id: "cb", name: "Chlorobenzene (CB)", resname: "CLB", formula: "C6H5Cl", boiling_point_c: 131.7, liquid_density_g_cm3: 1.11, role: "solvent" },
  { id: "oxy", name: "o-Xylene (o-XY)", resname: "OXY", formula: "C8H10", boiling_point_c: 144.4, liquid_density_g_cm3: 0.88, role: "solvent" },
  { id: "cn", name: "1-Chloronaphthalene (CN)", resname: "CLN", formula: "C10H7Cl", boiling_point_c: 259.3, liquid_density_g_cm3: 1.19, role: "additive" },
  { id: "dio", name: "1,8-Diiodooctane (DIO)", resname: "DIO", formula: "C8H16I2", boiling_point_c: 332.5, liquid_density_g_cm3: 1.84, role: "additive" },
];

export const EvapSlabPanel: React.FC<EvapSlabPanelProps> = ({
  slabReport,
  onSlabBuilt,
  onApplyToMdExport,
  onError,
}) => {
  const summary = useStudioStore((s) => s.summary);
  const runTask = useStudioStore((s) => s.runTask);
  const setLayoutMode = useStudioStore((s) => s.setLayoutMode);

  const [solvents, setSolvents] = useState<SolventSpec[]>(FALLBACK_SOLVENTS);
  const [busy, setBusy] = useState(false);

  const [donorCount, setDonorCount] = useState(2);
  const [acceptorCount, setAcceptorCount] = useState(2);
  const [acceptorPreset, setAcceptorPreset] = useState("caffeine");
  const [acceptorXyz, setAcceptorXyz] = useState("");
  const [guestCount, setGuestCount] = useState(0);
  const [guestXyz, setGuestXyz] = useState("");

  const [solventId, setSolventId] = useState("cf");
  const [solventCount, setSolventCount] = useState(12);
  const [additiveId, setAdditiveId] = useState("dio");
  const [additiveCount, setAdditiveCount] = useState(1);

  const [targetDensity, setTargetDensity] = useState(0.55);
  const [vacuumGapAng, setVacuumGapAng] = useState(30.0);
  const [freezeSubstrate, setFreezeSubstrate] = useState(false);
  const [appliedToast, setAppliedToast] = useState(false);

  useEffect(() => {
    let active = true;
    molApi
      .listOpvSolvents()
      .then((res) => {
        if (active && res.items?.length) setSolvents(res.items);
      })
      .catch(() => {
        // Fallback specs keep panel usable in offline/unit-test environments
      });
    return () => {
      active = false;
    };
  }, []);

  const primarySolvents = solvents.filter((s) => s.role === "solvent");
  const additives = solvents.filter((s) => s.role === "additive");
  const totalMols =
    donorCount +
    (acceptorCount > 0 ? acceptorCount : 0) +
    (guestCount > 0 ? guestCount : 0) +
    (solventId ? solventCount : 0) +
    (additiveId ? additiveCount : 0);

  const handleBuildSlab = async () => {
    if (totalMols === 0) {
      onError("请至少保留 1 个分子组分");
      return;
    }
    if (totalMols > 256) {
      onError(`总分子数 (${totalMols}) 超过交互式安全上限 256`);
      return;
    }
    setBusy(true);
    setAppliedToast(false);
    onError(null);
    try {
      const res = await runTask("构建多组分溶剂蒸发薄膜盒 (3dc)", () =>
        molApi.buildEvapSlab3D({
          donor_count: donorCount,
          acceptor_count: acceptorCount,
          acceptor_xyz: acceptorXyz.trim() || undefined,
          acceptor_preset: !acceptorXyz.trim() && acceptorCount > 0 ? acceptorPreset : undefined,
          guest_count: guestCount,
          guest_xyz: guestXyz.trim() || undefined,
          solvent_id: solventId && solventCount > 0 ? solventId : undefined,
          solvent_count: solventId ? solventCount : 0,
          additive_id: additiveId && additiveCount > 0 ? additiveId : undefined,
          additive_count: additiveId ? additiveCount : 0,
          target_density_g_cm3: targetDensity,
          vacuum_gap_ang: vacuumGapAng,
        })
      );
      if (res?.report) {
        onSlabBuilt(res.report);
        setLayoutMode("3d");
      }
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleSendToOrchestrator = () => {
    if (!slabReport) return;
    onApplyToMdExport({
      thinFilm3dc: true,
      energygrps: slabReport.energygrps,
      freezegrps: freezeSubstrate ? ["SUBSTRATE"] : [],
      evapZNm: slabReport.evap_z_nm,
    });
    setAppliedToast(true);
  };

  return (
    <div data-testid="evap-slab-panel" className="space-y-4">
      <div
        className="p-3.5 rounded-xl border space-y-3"
        style={{ backgroundColor: "var(--bg-primary)", borderColor: "var(--border-subtle)" }}
      >
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="text-[12.5px] font-semibold flex items-center gap-1.5">
            <CloudFog size={14} style={{ color: "var(--accent-primary)" }} />
            <span>多组分溶剂蒸发薄膜盒 (`3dc` Slab · Donor + Acceptor + Guest + Solvent + Additive)</span>
          </div>
          <span
            className="px-2 py-0.5 rounded-full text-[10.5px] mono-num border"
            style={{
              borderColor: totalMols > 256 ? "rgba(239,68,68,0.5)" : "var(--border-subtle)",
              color: totalMols > 256 ? "#fca5a5" : "var(--text-secondary)",
            }}
          >
            当前画布作为给体: {summary?.name ?? "未命名"} · 总分子 {totalMols}/256
          </span>
        </div>

        {/* Component Counts & Specs */}
        <div className="grid grid-cols-2 lg:grid-cols-5 gap-2.5">
          <div>
            <label className="block text-[10.5px] mb-1" style={{ color: "var(--text-muted)" }}>
              给体 Donor 分子数
            </label>
            <input
              type="number"
              min={0}
              max={64}
              value={donorCount}
              onChange={(e) => setDonorCount(Math.max(0, Number(e.target.value) || 0))}
              className="studio-input w-full mono-num text-[11.5px]"
            />
          </div>

          <div>
            <label className="block text-[10.5px] mb-1" style={{ color: "var(--text-muted)" }}>
              受体 Acceptor 分子数
            </label>
            <input
              type="number"
              min={0}
              max={64}
              value={acceptorCount}
              onChange={(e) => setAcceptorCount(Math.max(0, Number(e.target.value) || 0))}
              className="studio-input w-full mono-num text-[11.5px]"
            />
          </div>

          <div>
            <label className="block text-[10.5px] mb-1" style={{ color: "var(--text-muted)" }}>
              第三组分 Guest 分子数
            </label>
            <input
              type="number"
              min={0}
              max={32}
              value={guestCount}
              onChange={(e) => setGuestCount(Math.max(0, Number(e.target.value) || 0))}
              className="studio-input w-full mono-num text-[11.5px]"
            />
          </div>

          <div>
            <label className="block text-[10.5px] mb-1" style={{ color: "var(--text-muted)" }}>
              主溶剂 Solvent (数)
            </label>
            <div className="flex gap-1">
              <select
                value={solventId}
                onChange={(e) => setSolventId(e.target.value)}
                className="studio-input flex-1 min-w-0 text-[11px] !px-1.5"
              >
                <option value="">无</option>
                {primarySolvents.map((s) => (
                  <option key={s.id} value={s.id}>
                    {s.resname} ({s.boiling_point_c}°C)
                  </option>
                ))}
              </select>
              <input
                type="number"
                min={0}
                max={200}
                value={solventCount}
                onChange={(e) => setSolventCount(Math.max(0, Number(e.target.value) || 0))}
                className="studio-input w-14 mono-num text-[11px] !px-1.5"
              />
            </div>
          </div>

          <div>
            <label className="block text-[10.5px] mb-1" style={{ color: "var(--text-muted)" }}>
              添加剂 Additive (数)
            </label>
            <div className="flex gap-1">
              <select
                value={additiveId}
                onChange={(e) => setAdditiveId(e.target.value)}
                className="studio-input flex-1 min-w-0 text-[11px] !px-1.5"
              >
                <option value="">无</option>
                {additives.map((a) => (
                  <option key={a.id} value={a.id}>
                    {a.resname} ({a.boiling_point_c}°C)
                  </option>
                ))}
              </select>
              <input
                type="number"
                min={0}
                max={50}
                value={additiveCount}
                onChange={(e) => setAdditiveCount(Math.max(0, Number(e.target.value) || 0))}
                className="studio-input w-14 mono-num text-[11px] !px-1.5"
              />
            </div>
          </div>
        </div>

        {/* Built-in Solvent Reference Pills */}
        <div className="flex flex-wrap gap-1.5 text-[10px]">
          {solvents.map((s) => {
            const active = solventId === s.id || additiveId === s.id;
            return (
              <span
                key={s.id}
                className="px-2 py-0.5 rounded border mono-num"
                style={{
                  borderColor: active ? "var(--accent-primary)" : "var(--border-subtle)",
                  color: active ? "var(--accent-primary)" : "var(--text-muted)",
                }}
              >
                {s.resname}: {s.formula} · bp {s.boiling_point_c}°C · ρ={s.liquid_density_g_cm3}
              </span>
            );
          })}
        </div>

        {/* Optional Acceptor & Guest Geometry Inputs */}
        <div className="grid grid-cols-1 lg:grid-cols-2 gap-3">
          <div className="space-y-1.5">
            <div className="flex items-center justify-between text-[10.5px]">
              <label style={{ color: "var(--text-muted)" }}>受体几何来源（优先 XYZ，留空用内置预设）</label>
              <select
                value={acceptorPreset}
                onChange={(e) => setAcceptorPreset(e.target.value)}
                className="studio-input !h-6 text-[10.5px] !py-0"
              >
                <option value="caffeine">预设: caffeine</option>
                <option value="benzene">预设: benzene</option>
                <option value="naphthalene">预设: naphthalene</option>
                <option value="thiophene">预设: thiophene</option>
              </select>
            </div>
            <textarea
              rows={2}
              value={acceptorXyz}
              onChange={(e) => setAcceptorXyz(e.target.value)}
              placeholder="可选：粘贴受体 Y6/L8-BO 的 .xyz 坐标..."
              className="studio-input w-full mono-num text-[10.5px]"
            />
          </div>

          <div className="space-y-1.5">
            <label className="block text-[10.5px]" style={{ color: "var(--text-muted)" }}>
              第三组分 Guest .xyz（仅当 Guest 分子数 &gt; 0 时启用）
            </label>
            <textarea
              rows={2}
              value={guestXyz}
              onChange={(e) => setGuestXyz(e.target.value)}
              placeholder="可选：粘贴三元器件第三组分 .xyz 坐标..."
              className="studio-input w-full mono-num text-[10.5px]"
            />
          </div>
        </div>

        {/* Density, Vacuum Gap & Freeze */}
        <div className="grid grid-cols-1 sm:grid-cols-3 gap-3 items-end">
          <div>
            <label className="block text-[10.5px] mb-1" style={{ color: "var(--text-muted)" }}>
              初始液膜目标密度 (g/cm³)
            </label>
            <input
              type="number"
              step="0.05"
              min={0.05}
              max={1.5}
              value={targetDensity}
              onChange={(e) => setTargetDensity(Number(e.target.value) || 0.55)}
              className="studio-input w-full mono-num text-[11.5px]"
            />
          </div>
          <div>
            <label className="block text-[10.5px] mb-1" style={{ color: "var(--text-muted)" }}>
              顶部 Z 真空层厚度 (Å, 用于 `3dc` 蒸发)
            </label>
            <input
              type="number"
              step="5"
              min={0}
              max={200}
              value={vacuumGapAng}
              onChange={(e) => setVacuumGapAng(Math.max(0, Number(e.target.value) || 0))}
              className="studio-input w-full mono-num text-[11.5px]"
            />
          </div>
          <label className="flex items-center gap-2 text-[11px] pb-1.5 cursor-pointer">
            <input
              type="checkbox"
              checked={freezeSubstrate}
              onChange={(e) => setFreezeSubstrate(e.target.checked)}
            />
            <span>同步写入 `freezegrps = SUBSTRATE`</span>
          </label>
        </div>

        {/* Actions */}
        <div className="flex flex-wrap items-center gap-2 pt-1">
          <button
            type="button"
            disabled={busy || totalMols === 0 || totalMols > 256}
            onClick={() => void handleBuildSlab()}
            className="studio-btn studio-btn-primary !h-8 !px-3.5 text-[11.5px]"
          >
            <Sparkles size={13} />
            <span>{busy ? "构建中..." : "构建 3D 多组分蒸发薄膜盒"}</span>
          </button>

          {slabReport && (
            <button
              type="button"
              onClick={handleSendToOrchestrator}
              className="studio-btn !h-8 !px-3 text-[11.5px]"
              style={{ borderColor: "var(--accent-primary)", color: "var(--accent-primary)" }}
            >
              <ArrowRight size={13} />
              <span>回填至 MD 导出 (含 3dc + energygrps + evap_z)</span>
            </button>
          )}

          {appliedToast && (
            <span className="text-[11px] text-emerald-400 flex items-center gap-1">
              <CheckCircle2 size={12} />
              已同步至 Tab 6 导出参数
            </span>
          )}
        </div>
      </div>

      {/* Live Build Report Card */}
      {slabReport && (
        <div
          className="p-3.5 rounded-xl border space-y-2.5"
          style={{ backgroundColor: "var(--bg-primary)", borderColor: "var(--border-subtle)" }}
        >
          <div className="flex items-center justify-between text-[12px] font-semibold">
            <span className="flex items-center gap-1.5 text-emerald-400">
              <Layers size={13.5} />
              <span>蒸发薄膜盒构建完成（已载入 3D WebGPU 视口）</span>
            </span>
            <span className="mono-num text-[11px]" style={{ color: "var(--text-secondary)" }}>
              {slabReport.blend_report.total_molecules} 分子 · {slabReport.blend_report.total_atoms} 原子
            </span>
          </div>

          <div className="grid grid-cols-2 sm:grid-cols-4 gap-2 text-[11px] mono-num">
            <div className="p-2 rounded-lg border" style={{ borderColor: "var(--border-subtle)" }}>
              <div className="text-[9.5px]" style={{ color: "var(--text-muted)" }}>晶胞尺寸 (Å)</div>
              <div className="font-semibold">
                {slabReport.box_a_ang.toFixed(1)} × {slabReport.box_b_ang.toFixed(1)} × {slabReport.box_c_ang.toFixed(1)}
              </div>
            </div>
            <div className="p-2 rounded-lg border" style={{ borderColor: "var(--border-subtle)" }}>
              <div className="text-[9.5px]" style={{ color: "var(--text-muted)" }}>蒸发移除面 Z</div>
              <div className="font-semibold" style={{ color: "var(--accent-primary)" }}>
                {slabReport.evap_z_nm.toFixed(3)} nm
              </div>
            </div>
            <div className="p-2 rounded-lg border" style={{ borderColor: "var(--border-subtle)" }}>
              <div className="text-[9.5px]" style={{ color: "var(--text-muted)" }}>液膜实际密度</div>
              <div className="font-semibold">
                {slabReport.blend_report.effective_density_g_cm3.toFixed(3)} g/cm³
              </div>
            </div>
            <div className="p-2 rounded-lg border" style={{ borderColor: "var(--border-subtle)" }}>
              <div className="text-[9.5px]" style={{ color: "var(--text-muted)" }}>energygrps</div>
              <div className="font-semibold truncate" title={slabReport.energygrps.join(" ")}>
                {slabReport.energygrps.join(" / ")}
              </div>
            </div>
          </div>

          <div className="flex flex-wrap gap-1.5 text-[10.5px] mono-num">
            {slabReport.blend_report.components.map((c, idx) => (
              <span
                key={`${c.resname}-${idx}`}
                className="px-2 py-0.5 rounded border"
                style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
              >
                {c.name} ({c.resname}) × {c.count} ({c.atoms_per_molecule}a/mol)
              </span>
            ))}
          </div>
        </div>
      )}
    </div>
  );
};
