import React, { useState } from "react";
import { CheckCircle2, Download, FileSearch } from "lucide-react";
import { molApi } from "../../../services/api";
import { StructureThumbnail2D } from "../../common/StructureThumbnail2D";
import type { OpvMoleculeV1, VisualVerifyReport } from "../../../types/studio";

export interface OpvVisualVerifyPanelProps {
  busy: boolean;
  onBusyChange: (busy: boolean) => void;
  onError: (msg: string | null) => void;
  runTask: <T>(label: string, fn: () => Promise<T>) => Promise<T | null | undefined>;
  manualSmiles?: string;
  onManualSmilesChange?: (smiles: string) => void;
}

export const OpvVisualVerifyPanel: React.FC<OpvVisualVerifyPanelProps> = ({
  busy,
  onBusyChange,
  onError,
  runTask,
  manualSmiles: controlledManualSmiles,
  onManualSmilesChange,
}) => {
  const [imagePath, setImagePath] = useState("");
  const [hintName, setHintName] = useState("Y6");
  const [localManualSmiles, setLocalManualSmiles] = useState("");
  const manualSmiles = controlledManualSmiles ?? localManualSmiles;
  const setManualSmiles = (next: string) => {
    setLocalManualSmiles(next);
    onManualSmilesChange?.(next);
  };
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

  const handleRunOcsrVerify = async (applyToCanvas: boolean) => {
    onBusyChange(true);
    onError(null);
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
          unit2_smiles:
            polymerClass === "random_terpolymer" ? unit2Smiles.trim() || undefined : undefined,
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
      onError(e instanceof Error ? e.message : String(e));
    } finally {
      onBusyChange(false);
    }
  };

  const handleExportCurrentAsContract = async () => {
    onBusyChange(true);
    onError(null);
    try {
      const pceVal = Number(pcePct);
      const fracVal = Number(unit1MolFrac);
      const res = await molApi.opvExportMolecule({
        role,
        smiles: manualSmiles.trim(),
        polymer_class: polymerClass,
        repeat_unit_smiles: repeatUnitSmiles.trim() || undefined,
        unit2_smiles:
          polymerClass === "random_terpolymer" ? unit2Smiles.trim() || undefined : undefined,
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
      onError(e instanceof Error ? e.message : String(e));
    } finally {
      onBusyChange(false);
    }
  };

  const handleImportContractText = async () => {
    if (!exportedContractJson?.trim()) return;
    onBusyChange(true);
    onError(null);
    try {
      const parsed = JSON.parse(exportedContractJson) as OpvMoleculeV1;
      const res = await runTask("导入 opv.molecule.v1 协议分子", () =>
        molApi.opvImportMolecule({ contract: parsed, apply: true })
      );
      if (res) {
        setVerifyReport(res.report);
      }
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e));
    } finally {
      onBusyChange(false);
    }
  };

  return (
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
  );
};
