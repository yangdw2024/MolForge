import React, { useState } from "react";
import {
  BarChart3,
  Bot,
  ChevronDown,
  ChevronUp,
  Cpu,
  Hash,
  Layers,
  PanelRight,
  Puzzle,
  Ruler,
  Sparkles,
  Table,
} from "lucide-react";
import type { GeometryMeasurement } from "./measurement";
import type { ViewLayoutMode } from "../../types/studio";

export interface EditorTopActionStripProps {
  layoutMode: ViewLayoutMode;
  setLayoutMode: (mode: ViewLayoutMode) => void;
  splitRatio: number;
  setSplitRatio: (ratio: number) => void;
  showAtomIds: boolean;
  setShowAtomIds: (value: boolean) => void;
  runSmiles: (smiles: string) => void | Promise<void>;
  onClean3D: () => void | Promise<void>;
  isCleaning: boolean;
  measurementResult: GeometryMeasurement | null;
  setAiDrawerOpen: (value: boolean) => void;
  inspectorOpen: boolean;
  setInspectorOpen: (value: boolean) => void;
  opvHubOpen: boolean;
  onOpvHub: () => void;
  toolLayerOpen: boolean;
  setToolLayerOpen: React.Dispatch<React.SetStateAction<boolean>>;
  fragmentsOpen: boolean;
  setFragmentsOpen: React.Dispatch<React.SetStateAction<boolean>>;
  coordinatesOpen: boolean;
  setCoordinatesOpen: React.Dispatch<React.SetStateAction<boolean>>;
  calculationOpen: boolean;
  setCalculationOpen: React.Dispatch<React.SetStateAction<boolean>>;
  orbitalsOpen: boolean;
  setOrbitalsOpen: React.Dispatch<React.SetStateAction<boolean>>;
  aiCopilotOpen: boolean;
  setAiCopilotOpen: React.Dispatch<React.SetStateAction<boolean>>;
}

export const EditorTopActionStrip: React.FC<EditorTopActionStripProps> = ({
  layoutMode,
  setLayoutMode,
  splitRatio,
  setSplitRatio,
  showAtomIds,
  setShowAtomIds,
  runSmiles,
  onClean3D,
  isCleaning,
  measurementResult,
  setAiDrawerOpen,
  inspectorOpen,
  setInspectorOpen,
  opvHubOpen,
  onOpvHub,
  toolLayerOpen,
  setToolLayerOpen,
  fragmentsOpen,
  setFragmentsOpen,
  coordinatesOpen,
  setCoordinatesOpen,
  calculationOpen,
  setCalculationOpen,
  orbitalsOpen,
  setOrbitalsOpen,
  aiCopilotOpen,
  setAiCopilotOpen,
}) => {
  const [smilesInput, setSmilesInput] = useState("");
  const [topBarCollapsed, setTopBarCollapsed] = useState(false);

  const hudButton = (
    label: string,
    title: string,
    icon: React.ReactNode,
    active: boolean,
    onClick: () => void,
  ) => (
    <button
      type="button"
      onClick={onClick}
      className="studio-btn !h-6.5 !px-2 text-[11px]"
      style={active ? { borderColor: "var(--accent-primary)", color: "var(--accent-primary)" } : undefined}
      title={title}
    >
      {icon}
      <span>{label}</span>
    </button>
  );

  if (topBarCollapsed) {
    return (
      <div className="absolute top-2 left-3 z-20 pointer-events-auto">
        <button
          type="button"
          onClick={() => setTopBarCollapsed(false)}
          className="studio-btn !h-7 !px-3 rounded-full border backdrop-blur-xl flex items-center gap-1.5 text-[11px] font-medium shadow-lg"
          style={{
            backgroundColor: "color-mix(in srgb, var(--bg-secondary) 85%, transparent)",
            borderColor: "var(--border-subtle)",
            color: "var(--accent-primary)",
          }}
          title="展开工作区控制栏"
        >
          <span>展开控制栏</span>
          <ChevronDown size={12} />
        </button>
      </div>
    );
  }

  return (
    <div className="absolute top-2 left-2.5 right-2.5 z-20 flex flex-wrap items-center justify-between gap-2 pointer-events-none">
      <div
        className="pointer-events-auto flex items-center gap-1.5 px-2 py-1 rounded-xl border backdrop-blur-2xl"
        style={{
          backgroundColor: "color-mix(in srgb, var(--bg-secondary) 88%, transparent)",
          borderColor: "var(--border-subtle)",
          boxShadow: "0 12px 32px rgba(0, 0, 0, 0.35)",
        }}
      >
        <form
          className="flex items-center gap-1"
          onSubmit={(event) => {
            event.preventDefault();
            const smiles = smilesInput.trim();
            if (!smiles) return;
            void runSmiles(smiles);
            setSmilesInput("");
          }}
        >
          <input
            type="text"
            value={smilesInput}
            onChange={(event) => setSmilesInput(event.target.value)}
            placeholder="输入 SMILES 生成分子..."
            className="studio-input w-[135px] xl:w-[170px] mono-num !h-6.5 text-[11px]"
          />
          <button type="submit" className="studio-btn studio-btn-primary !h-6.5 !px-2.5 text-[11px]">
            生成
          </button>
        </form>

        <div className="h-4 border-r border-[var(--border-subtle)] mx-0.5" />
        <button
          type="button"
          onClick={() => void onClean3D()}
          disabled={isCleaning}
          className="studio-btn !h-6.5 !px-2 text-[11px]"
          title="RDKit / 纯 Rust 3D 力场几何优化 (Ctrl+Shift+K)"
        >
          <Sparkles size={12} style={{ color: "var(--accent-primary)" }} className={isCleaning ? "animate-spin" : ""} />
          <span>3D 优化</span>
        </button>
        <button
          type="button"
          onClick={() => setShowAtomIds(!showAtomIds)}
          className="studio-btn !h-6.5 !px-2 text-[11px]"
          style={showAtomIds ? { borderColor: "var(--accent-primary)", color: "var(--accent-primary)" } : undefined}
          title="显隐原子序号 (#ID)"
        >
          <Hash size={11.5} />
          <span>#ID</span>
        </button>
        {measurementResult && (
          <div
            className="mono-num text-[11px] font-semibold px-2 py-0.5 rounded-lg border flex items-center gap-1.5"
            style={{ backgroundColor: "var(--accent-soft)", borderColor: "var(--accent-primary)", color: "var(--accent-primary)" }}
          >
            <Ruler size={12} />
            <span>{measurementResult.label}: <strong>{measurementResult.value}</strong></span>
          </div>
        )}
      </div>

      <div
        className="pointer-events-auto flex items-center gap-1 px-2 py-1 rounded-xl border backdrop-blur-2xl"
        style={{
          backgroundColor: "color-mix(in srgb, var(--bg-secondary) 88%, transparent)",
          borderColor: "var(--border-subtle)",
          boxShadow: "0 12px 32px rgba(0, 0, 0, 0.35)",
        }}
      >
        <div className="flex items-center p-0.5 rounded-lg" style={{ backgroundColor: "var(--bg-primary)", border: "1px solid var(--border-subtle)" }}>
          {([
            { id: "2d", label: "2D 画布" },
            { id: "split", label: "2D+3D" },
            { id: "3d", label: "3D 视口" },
          ] as const).map((opt) => (
            <button
              key={opt.id}
              type="button"
              onClick={() => setLayoutMode(opt.id)}
              className="h-5.5 px-2 rounded-md text-[11px] font-medium cursor-pointer transition-colors whitespace-nowrap"
              style={{ backgroundColor: layoutMode === opt.id ? "var(--accent-primary)" : "transparent", color: layoutMode === opt.id ? "var(--accent-contrast)" : "var(--text-secondary)" }}
            >
              {opt.label}
            </button>
          ))}
        </div>
        {layoutMode === "split" && (
          <div className="flex items-center gap-0.5 p-0.5 rounded-lg" style={{ backgroundColor: "var(--bg-primary)", border: "1px solid var(--border-subtle)" }} title="水平分栏比例预设（也可直接拖拽中缝或双击复位）">
            {([
              { label: "65:35", ratio: 0.65 },
              { label: "50:50", ratio: 0.5 },
              { label: "35:65", ratio: 0.35 },
            ] as const).map((preset) => {
              const active = Math.abs(splitRatio - preset.ratio) < 0.03;
              return (
                <button key={preset.label} type="button" onClick={() => setSplitRatio(preset.ratio)} className="h-5.5 px-1.5 rounded text-[10px] mono-num font-medium cursor-pointer whitespace-nowrap" style={{ backgroundColor: active ? "var(--accent-soft)" : "transparent", color: active ? "var(--accent-primary)" : "var(--text-muted)" }}>
                  {preset.label}
                </button>
              );
            })}
          </div>
        )}
        <div className="h-4 border-r border-[var(--border-subtle)] mx-0.5" />
        {hudButton("OPV 中枢", "OPV 8 仓生态调度中枢 (文献识图 Diff / 3D 二聚体与共混盒 / DynaMol·MolNova·WaveCraft)", <Sparkles size={11.5} style={{ color: "var(--accent-primary)" }} />, opvHubOpen, onOpvHub)}
        {hudButton("工具", "显隐左侧化学工具栈", <Layers size={11.5} />, toolLayerOpen, () => setToolLayerOpen((v) => !v))}
        {hudButton("碎片库", "OSC 碎片与片段库 HUD", <Puzzle size={11.5} style={{ color: "var(--accent-primary)" }} />, fragmentsOpen, () => setFragmentsOpen((v) => !v))}
        {hudButton("坐标", "笛卡尔空间坐标表 HUD", <Table size={11.5} />, coordinatesOpen, () => setCoordinatesOpen((v) => !v))}
        {hudButton("计算", "量子化学计算设置 HUD", <Cpu size={11.5} />, calculationOpen, () => setCalculationOpen((v) => !v))}
        {hudButton("能级", "前线轨道能级阶梯 HUD", <BarChart3 size={11.5} />, orbitalsOpen, () => setOrbitalsOpen((v) => !v))}
        {hudButton("AI", "AI 科学计算副驾驶 HUD (DeepSeek)", <Bot size={12} style={{ color: "var(--accent-primary)" }} />, aiCopilotOpen, () => setAiCopilotOpen((v) => !v))}
        {hudButton("属性", "显示/隐藏右侧属性检查器", <PanelRight size={11.5} />, inspectorOpen, () => { setAiDrawerOpen(false); setInspectorOpen(!inspectorOpen); })}
        <button type="button" onClick={() => setTopBarCollapsed(true)} className="studio-btn !h-6.5 !px-1.5" title="折叠顶部控制栏"><ChevronUp size={11.5} /></button>
      </div>
    </div>
  );
};
