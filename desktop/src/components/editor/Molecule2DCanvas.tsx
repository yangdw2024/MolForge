import React, { useEffect, useMemo, useRef, useState } from "react";
import { AlertTriangle, Download, RotateCcw, RotateCw } from "lucide-react";
import type {
  Atom2DItem,
  Bond2DItem,
  BondStereo,
  CanvasAnnotation,
  EditTool,
  LintIssue,
  RingTemplateSpec,
  Style2DMetrics,
} from "../../types/studio";
import { CanvasContextMenu, type ContextMenuTarget } from "./CanvasContextMenu";
import {
  dashBars,
  doubleBondSideSign,
  formatAtomLabel,
  perceiveDoubleBondEZ,
  perceiveStereocenterRS,
  pointInPolygon,
  rotatePoint2D,
  styleStrokeWidth,
  wavyPath,
  wedgePolygonPoints,
} from "./render2d";

interface Props {
  atoms: Atom2DItem[];
  bonds: Bond2DItem[];
  annotations?: CanvasAnnotation[];
  styleMetrics?: Style2DMetrics;
  lintIssues?: LintIssue[];
  truncated: boolean;
  totalAtoms: number;
  selectedIndices: number[];
  onSelectIndices: (indices: number[]) => void;
  darkTheme: boolean;
  showAtomIds: boolean;
  activeTool: EditTool;
  activeElementZ: number;
  activeRing: RingTemplateSpec;
  onAddAtom: (params: { atomic_num: number; bond_to?: number; pos_2d?: [number, number] }) => void;
  onChangeElement: (atomId: number, atomicNum: number) => void;
  onAddBond: (atomA: number, atomB: number) => void;
  onCycleBond: (bondId: number) => void;
  onSetBondOrder?: (bondId: number, order: number) => void;
  onSetBondStereo?: (bondId: number, stereo: BondStereo) => void;
  onSetAtomCharge?: (atomId: number, charge: number) => void;
  onSetAtomProps2D?: (params: {
    atom_id: number;
    label_override?: string | null;
    attachment_point?: number | null;
    lock_2d?: boolean;
  }) => void;
  onAddChain?: (params: { start_atom?: number; origin: [number, number]; angle_rad: number; length: number }) => void;
  onDuplicateSelection?: (atomIds: number[]) => void;
  onMoveAtoms2D?: (moves: Array<{ atom_id: number; x2: number; y2: number }>) => void;
  onAddAnnotation?: (annotation: CanvasAnnotation) => void;
  onDeleteAtom: (atomId: number) => void;
  onDeleteBond: (bondId: number) => void;
  onAddRing: (params: { attach_to?: number; center_2d?: [number, number] }) => void;
  onInsertFragment: (anchorAtomId?: number) => void;
  onMoveAtom: (atomId: number, pos2d: [number, number]) => void;
  onClean3D?: () => void;
  onDeClash2D?: () => void;
  onExportCdxml?: () => void;
  onFitCamera?: () => void;
  onOpenPeriodicTable?: () => void;
}

const TOOL_HINTS: Record<EditTool, string> = {
  select: "点击选择 · 拖动调整 · Shift+多选 · 右键属性/立体键",
  marquee: "拖拉矩形框多选原子 · Ctrl+D 复制选区",
  lasso: "自由圈选不规则片段",
  atom: "点击原子生长 · 点击空白新建 · 悬停按 C/N/O/S/F/P/H 换元素",
  bond: "先后点击两原子建键 · 点击已有键切换单/双/三/芳香键",
  wedge: "点击化学键设为楔形实键 (Wedge)",
  dash: "点击化学键设为楔形虚键 (Dash)",
  wavy: "点击化学键设为波浪键 (Wavy/Either)",
  dative: "点击化学键设为配位键 (Dative)",
  chain: "按住拖拽生成锯齿无环脂肪链（实时显示碳数）",
  ring: "点击原子并环对接 · 点击空白处放置当前环模板",
  bracket: "拖拉框选重复单元添加聚合物方括号 [ ]n",
  arrow: "按住拖拽绘制反应箭头",
  text: "点击空白处放置文本注释",
  fragment: "点击目标原子接枝当前 3D 化学片段 · 点击空白独立插入",
  erase: "点击任意原子或化学键擦除（完整支持撤销）",
};

export const Molecule2DCanvas: React.FC<Props> = ({
  atoms,
  bonds,
  annotations = [],
  styleMetrics,
  lintIssues = [],
  truncated,
  totalAtoms,
  selectedIndices,
  onSelectIndices,
  darkTheme,
  showAtomIds,
  activeTool,
  activeElementZ,
  activeRing,
  onAddAtom,
  onChangeElement,
  onAddBond,
  onCycleBond,
  onSetBondOrder,
  onSetBondStereo,
  onSetAtomCharge,
  onSetAtomProps2D,
  onAddChain,
  onDuplicateSelection,
  onMoveAtoms2D,
  onAddAnnotation,
  onDeleteAtom,
  onDeleteBond,
  onAddRing,
  onInsertFragment,
  onMoveAtom,
  onClean3D,
  onDeClash2D,
  onExportCdxml,
  onFitCamera,
  onOpenPeriodicTable,
}) => {
  const [zoom, setZoom] = useState(1.0);
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const [bondStartAtom, setBondStartAtom] = useState<number | null>(null);
  const [dragAtom, setDragAtom] = useState<{
    atomId: number;
    index: number;
    x2: number;
    y2: number;
    moved: boolean;
  } | null>(null);
  const [marquee, setMarquee] = useState<{ x1: number; y1: number; x2: number; y2: number } | null>(null);
  const [lassoPts, setLassoPts] = useState<Array<[number, number]>>([]);
  const [chainDrag, setChainDrag] = useState<{
    startAtom?: number;
    origin: [number, number];
    current: [number, number];
  } | null>(null);
  const [annDrag, setAnnDrag] = useState<{
    kind: "bracket" | "arrow";
    start: [number, number];
    current: [number, number];
  } | null>(null);
  const [panning, setPanning] = useState<{ x: number; y: number } | null>(null);
  const [contextMenuTarget, setContextMenuTarget] = useState<ContextMenuTarget | null>(null);
  const [hoveredAtom, setHoveredAtom] = useState<Atom2DItem | null>(null);
  const [showStereoLabels, setShowStereoLabels] = useState(true);
  const [rotateDrag, setRotateDrag] = useState<{
    cx: number;
    cy: number;
    startAngle: number;
    deltaAngle: number;
  } | null>(null);
  const svgRef = useRef<SVGSVGElement | null>(null);

  const hoverRef = useRef<number | null>(null);
  const changeElRef = useRef(onChangeElement);
  const atomsRef = useRef(atoms);
  const selectedRef = useRef(selectedIndices);
  const dupRef = useRef(onDuplicateSelection);
  hoverRef.current = hoveredAtom ? hoveredAtom.atom_id : null;
  changeElRef.current = onChangeElement;
  atomsRef.current = atoms;
  selectedRef.current = selectedIndices;
  dupRef.current = onDuplicateSelection;

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.isContentEditable)) return;

      // Ctrl+D duplicate selected atoms (ChemDraw workflow)
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "d" && selectedRef.current.length > 0 && dupRef.current) {
        e.preventDefault();
        const ids = selectedRef.current
          .map((i) => atomsRef.current[i]?.atom_id)
          .filter((id): id is number => id !== undefined);
        if (ids.length > 0) dupRef.current(ids);
        return;
      }

      if (e.ctrlKey || e.metaKey || e.altKey) return;
      const hovId = hoverRef.current;
      const hov = hovId === null ? null : atomsRef.current.find((a) => a.atom_id === hovId) || null;
      if (!hov) return;
      const k = e.key.toLowerCase();
      const map: Record<string, number> = {
        c: 6, n: 7, o: 8, s: 16, f: 9, p: 15, h: 1, b: 5,
      };
      if (map[k]) {
        e.preventDefault();
        e.stopImmediatePropagation();
        changeElRef.current(hov.atom_id, map[k]);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  const bounds = useMemo(() => {
    if (!atoms.length) return { cx: 0, cy: 0, span: 10 };
    let minX = Infinity;
    let maxX = -Infinity;
    let minY = Infinity;
    let maxY = -Infinity;
    for (const a of atoms) {
      if (a.x2 < minX) minX = a.x2;
      if (a.x2 > maxX) maxX = a.x2;
      if (a.y2 < minY) minY = a.y2;
      if (a.y2 > maxY) maxY = a.y2;
    }
    const span = Math.max(4.5, Math.max(maxX - minX, maxY - minY) * 1.48);
    return { cx: 0.5 * (minX + maxX), cy: 0.5 * (minY + maxY), span };
  }, [atoms]);

  const handleFlip = (axis: "h" | "v") => {
    if (!onMoveAtoms2D || !atoms.length) return;
    const pool = selectedIndices.length > 0 ? selectedIndices.map((i) => atoms[i]).filter(Boolean) : atoms;
    if (!pool.length) return;
    const cx = pool.reduce((s, a) => s + a.x2, 0) / pool.length;
    const cy = pool.reduce((s, a) => s + a.y2, 0) / pool.length;
    const moves = pool.map((a) => ({
      atom_id: a.atom_id,
      x2: axis === "h" ? 2 * cx - a.x2 : a.x2,
      y2: axis === "v" ? 2 * cy - a.y2 : a.y2,
    }));
    onMoveAtoms2D(moves);
  };

  if (truncated) {
    return (
      <div
        className="h-full flex flex-col items-center justify-center p-6 text-center"
        style={{ backgroundColor: "var(--bg-primary)" }}
      >
        <div
          className="w-11 h-11 rounded-xl flex items-center justify-center mb-3"
          style={{ backgroundColor: "var(--semantic-warning-soft)", color: "var(--semantic-warning)" }}
        >
          <AlertTriangle size={20} />
        </div>
        <div className="text-[13px] font-semibold">超大体系 2D 矢量画布已自动熔断保护</div>
        <p className="text-[12px] mt-1 max-w-xs" style={{ color: "var(--text-secondary)" }}>
          当前分子包含 <span className="mono-num font-semibold">{totalAtoms.toLocaleString()}</span> 个原子，请使用右侧 WebGPU 3D 视口浏览。
        </p>
      </div>
    );
  }

  const w = 520;
  const h = 520;
  const pxScale = (Math.min(w, h) / bounds.span) * zoom;
  const strokeW = styleStrokeWidth(styleMetrics);
  const toScreen = (x: number, y: number) => ({
    sx: w * 0.5 + pan.x + (x - bounds.cx) * pxScale,
    sy: h * 0.5 + pan.y - (y - bounds.cy) * pxScale,
  });
  const toMol = (clientX: number, clientY: number): [number, number] => {
    const svg = svgRef.current;
    if (!svg) return [0, 0];
    const rect = svg.getBoundingClientRect();
    const vx = ((clientX - rect.left) / Math.max(1, rect.width)) * w;
    const vy = ((clientY - rect.top) / Math.max(1, rect.height)) * h;
    return [
      bounds.cx + (vx - w * 0.5 - pan.x) / pxScale,
      bounds.cy - (vy - h * 0.5 - pan.y) / pxScale,
    ];
  };

  const bondStroke = darkTheme ? "#CBD8E6" : "#0F172A";
  const bg = darkTheme ? "#0B1220" : "#FAFBFD";
  const labelPillBg = darkTheme ? "#0B1220" : "#FAFBFD";
  const isStereoTool = activeTool === "wedge" || activeTool === "dash" || activeTool === "wavy" || activeTool === "dative";

  const chainLengthPreview = chainDrag
    ? Math.max(1, Math.min(32, Math.round(Math.hypot(chainDrag.current[0] - chainDrag.origin[0], chainDrag.current[1] - chainDrag.origin[1]) / 1.3)))
    : 0;

  const selectedSet = new Set(selectedIndices);
  const getDisplayPos = (a: Atom2DItem): [number, number] => {
    if (dragAtom && dragAtom.index === a.index) return [dragAtom.x2, dragAtom.y2];
    if (rotateDrag && selectedSet.has(a.index)) {
      return rotatePoint2D(a.x2, a.y2, rotateDrag.cx, rotateDrag.cy, rotateDrag.deltaAngle);
    }
    return [a.x2, a.y2];
  };

  const selectionBox = (() => {
    if (selectedIndices.length < 2 || !onMoveAtoms2D) return null;
    let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
    let sumX = 0, sumY = 0, count = 0;
    for (const idx of selectedIndices) {
      const a = atoms[idx];
      if (!a) continue;
      sumX += a.x2;
      sumY += a.y2;
      count += 1;
      const [px, py] = getDisplayPos(a);
      const sp = toScreen(px, py);
      if (sp.sx < minX) minX = sp.sx;
      if (sp.sx > maxX) maxX = sp.sx;
      if (sp.sy < minY) minY = sp.sy;
      if (sp.sy > maxY) maxY = sp.sy;
    }
    if (count < 2) return null;
    return {
      minX: minX - 14,
      maxX: maxX + 14,
      minY: minY - 14,
      maxY: maxY + 14,
      cx: sumX / count,
      cy: sumY / count,
      handleX: 0.5 * (minX + maxX),
      handleY: minY - 34,
    };
  })();

  const exportPublication2D = (format: "svg" | "png600", transparent = false) => {
    const svg = svgRef.current;
    if (!svg) return;
    const clone = svg.cloneNode(true) as SVGSVGElement;
    clone.setAttribute("xmlns", "http://www.w3.org/2000/svg");
    clone.querySelectorAll("[data-ui-overlay='true']").forEach((el) => el.remove());
    clone.querySelectorAll("[data-label-pill='true']").forEach((el) => {
      if (transparent) el.remove();
      else el.setAttribute("fill", "#FFFFFF");
    });
    if (!transparent) {
      const rect = document.createElementNS("http://www.w3.org/2000/svg", "rect");
      rect.setAttribute("width", String(w));
      rect.setAttribute("height", String(h));
      rect.setAttribute("fill", "#FFFFFF");
      clone.insertBefore(rect, clone.firstChild);
    }
    // Force crisp publication black-on-white/transparent ink for export
    clone.querySelectorAll("line, polyline, path, polygon").forEach((el) => {
      const stroke = el.getAttribute("stroke");
      if (stroke && stroke !== "transparent" && stroke !== "none" && !stroke.startsWith("#EF4444")) {
        el.setAttribute("stroke", "#0F172A");
      }
      const fill = el.getAttribute("fill");
      if (fill && fill !== "none" && !fill.startsWith("rgba")) {
        el.setAttribute("fill", "#0F172A");
      }
    });
    const xml = new XMLSerializer().serializeToString(clone);
    const baseName = "molforge_2d_pub";
    if (format === "svg") {
      const blob = new Blob([xml], { type: "image/svg+xml;charset=utf-8" });
      const a = document.createElement("a");
      a.href = URL.createObjectURL(blob);
      a.download = `${baseName}${transparent ? "_transparent" : ""}.svg`;
      a.click();
      URL.revokeObjectURL(a.href);
      return;
    }
    // Single-column 3.25 in * 600 DPI = 1950 px square publication PNG
    const px = 1950;
    const img = new Image();
    const svgBlob = new Blob([xml], { type: "image/svg+xml;charset=utf-8" });
    const url = URL.createObjectURL(svgBlob);
    img.onload = () => {
      const canvas = document.createElement("canvas");
      canvas.width = px;
      canvas.height = px;
      const ctx = canvas.getContext("2d");
      if (ctx) {
        if (!transparent) {
          ctx.fillStyle = "#FFFFFF";
          ctx.fillRect(0, 0, px, px);
        }
        ctx.drawImage(img, 0, 0, px, px);
        canvas.toBlob((pngBlob) => {
          if (pngBlob) {
            const a = document.createElement("a");
            a.href = URL.createObjectURL(pngBlob);
            a.download = `${baseName}_600dpi${transparent ? "_transparent" : ""}.png`;
            a.click();
            URL.revokeObjectURL(a.href);
          }
          URL.revokeObjectURL(url);
        }, "image/png");
      } else {
        URL.revokeObjectURL(url);
      }
    };
    img.src = url;
  };

  return (
    <div
      className="relative h-full w-full select-none overflow-hidden"
      style={{
        backgroundColor: bg,
        backgroundImage: "radial-gradient(var(--grid-dot) 1px, transparent 1px)",
        backgroundSize: "18px 18px",
      }}
    >
      {/* Bottom Hint & Fit Bar */}
      <div className="absolute bottom-2.5 left-14 right-2.5 z-10 flex items-center justify-between gap-2 pointer-events-none">
        <div
          className="px-2.5 py-1 rounded-md text-[11px] pointer-events-auto truncate"
          style={{
            backgroundColor: "var(--bg-secondary)",
            color: "var(--text-secondary)",
            border: "1px solid var(--border-subtle)",
          }}
        >
          {activeTool === "ring"
            ? `${activeRing.label} · ${TOOL_HINTS.ring}`
            : chainDrag
            ? `无环碳链 C=${chainLengthPreview}`
            : rotateDrag
            ? `旋转选区 ${(rotateDrag.deltaAngle * 180 / Math.PI).toFixed(1)}°`
            : TOOL_HINTS[activeTool]}
        </div>
        <div className="flex items-center gap-1 pointer-events-auto shrink-0">
          <button
            type="button"
            onClick={() => setShowStereoLabels((v) => !v)}
            className="studio-btn !h-7 !px-2 text-[10.5px]"
            style={showStereoLabels ? { borderColor: "var(--accent-primary)", color: "var(--accent-primary)" } : undefined}
            title="开关 2D 实时 (R)/(S) 与 (E)/(Z) 立体化学徽章"
          >
            <span>R/S</span>
          </button>
          <button
            type="button"
            onClick={(e) => exportPublication2D("svg", e.shiftKey)}
            className="studio-btn !h-7 !px-2 text-[10.5px]"
            title="导出真矢量出版级 SVG（Shift+点击导出透明底）"
          >
            <Download size={11} />
            <span>SVG</span>
          </button>
          <button
            type="button"
            onClick={(e) => exportPublication2D("png600", e.shiftKey)}
            className="studio-btn !h-7 !px-2 text-[10.5px]"
            title="导出 600 DPI 出版级 2D PNG（1950 px；Shift+点击导出透明底）"
          >
            <span>600 DPI</span>
          </button>
          <button
            type="button"
            onClick={() => {
              setZoom(1.0);
              setPan({ x: 0, y: 0 });
            }}
            className="studio-btn !h-7 !px-2"
            title="居中适应二维画布"
          >
            <RotateCcw size={12} />
            <span>居中</span>
          </button>
        </div>
      </div>

      <svg
        ref={svgRef}
        data-testid="canvas-2d"
        viewBox={`0 0 ${w} ${h}`}
        className={`w-full h-full ${activeTool === "select" ? "cursor-default" : "cursor-crosshair"}`}
        onWheel={(e) => {
          e.preventDefault();
          const f = Math.exp(-e.deltaY * 0.0011);
          setZoom((z) => Math.max(0.25, Math.min(8, z * f)));
        }}
        onMouseDown={(e) => {
          if (e.button === 1 || e.button === 2 || (e.button === 0 && e.altKey)) {
            setPanning({ x: e.clientX, y: e.clientY });
          } else if (e.button === 0 && e.target === svgRef.current) {
            setBondStartAtom(null);
            const pt = toMol(e.clientX, e.clientY);
            if (activeTool === "atom") onAddAtom({ atomic_num: activeElementZ, pos_2d: pt });
            else if (activeTool === "ring") onAddRing({ center_2d: pt });
            else if (activeTool === "fragment") onInsertFragment(undefined);
            else if (activeTool === "marquee") setMarquee({ x1: pt[0], y1: pt[1], x2: pt[0], y2: pt[1] });
            else if (activeTool === "lasso") setLassoPts([pt]);
            else if (activeTool === "chain") setChainDrag({ origin: pt, current: pt });
            else if (activeTool === "bracket" || activeTool === "arrow") {
              setAnnDrag({ kind: activeTool, start: pt, current: pt });
            } else if (activeTool === "text" && onAddAnnotation) {
              const txt = window.prompt("输入注释文本：", "R = alkyl");
              if (txt && txt.trim()) {
                onAddAnnotation({ kind: "text", id: 0, pos: pt, text: txt.trim(), font_size: 12, bold: false });
              }
            } else if (activeTool === "select") onSelectIndices([]);
          }
        }}
        onMouseMove={(e) => {
          const pt = toMol(e.clientX, e.clientY);
          if (rotateDrag) {
            const ang = Math.atan2(pt[1] - rotateDrag.cy, pt[0] - rotateDrag.cx);
            setRotateDrag({ ...rotateDrag, deltaAngle: ang - rotateDrag.startAngle });
          } else if (dragAtom) {
            setDragAtom({ ...dragAtom, x2: pt[0], y2: pt[1], moved: true });
          } else if (marquee) {
            setMarquee({ ...marquee, x2: pt[0], y2: pt[1] });
          } else if (lassoPts.length > 0) {
            setLassoPts((prev) => [...prev, pt]);
          } else if (chainDrag) {
            setChainDrag({ ...chainDrag, current: pt });
          } else if (annDrag) {
            setAnnDrag({ ...annDrag, current: pt });
          } else if (panning) {
            const dx = e.clientX - panning.x;
            const dy = e.clientY - panning.y;
            setPanning({ x: e.clientX, y: e.clientY });
            setPan((p) => ({ x: p.x + dx, y: p.y + dy }));
          }
        }}
        onMouseUp={() => {
          if (rotateDrag && onMoveAtoms2D) {
            if (Math.abs(rotateDrag.deltaAngle) > 0.005) {
              const moves = selectedIndices
                .map((idx) => atoms[idx])
                .filter((a): a is Atom2DItem => Boolean(a))
                .map((a) => {
                  const [x2, y2] = rotatePoint2D(a.x2, a.y2, rotateDrag.cx, rotateDrag.cy, rotateDrag.deltaAngle);
                  return { atom_id: a.atom_id, x2, y2 };
                });
              if (moves.length > 0) onMoveAtoms2D(moves);
            }
            setRotateDrag(null);
          }
          if (dragAtom?.moved) {
            onMoveAtom(dragAtom.atomId, [dragAtom.x2, dragAtom.y2]);
          }
          if (marquee) {
            const minX = Math.min(marquee.x1, marquee.x2);
            const maxX = Math.max(marquee.x1, marquee.x2);
            const minY = Math.min(marquee.y1, marquee.y2);
            const maxY = Math.max(marquee.y1, marquee.y2);
            const picked = atoms
              .filter((a) => a.x2 >= minX && a.x2 <= maxX && a.y2 >= minY && a.y2 <= maxY)
              .map((a) => a.index);
            onSelectIndices(picked);
            setMarquee(null);
          }
          if (lassoPts.length >= 3) {
            const picked = atoms.filter((a) => pointInPolygon(a.x2, a.y2, lassoPts)).map((a) => a.index);
            onSelectIndices(picked);
            setLassoPts([]);
          } else if (lassoPts.length > 0) {
            setLassoPts([]);
          }
          if (chainDrag && onAddChain) {
            const dx = chainDrag.current[0] - chainDrag.origin[0];
            const dy = chainDrag.current[1] - chainDrag.origin[1];
            const len = Math.max(2, Math.min(32, Math.round(Math.hypot(dx, dy) / 1.3)));
            onAddChain({
              start_atom: chainDrag.startAtom,
              origin: chainDrag.origin,
              angle_rad: Math.atan2(dy, dx),
              length: len,
            });
            setChainDrag(null);
          }
          if (annDrag && onAddAnnotation) {
            if (annDrag.kind === "bracket") {
              const sub = window.prompt("聚合物角标 (如 n / m / 19:1)：", "n") || "n";
              onAddAnnotation({
                kind: "bracket",
                id: 0,
                min: [Math.min(annDrag.start[0], annDrag.current[0]), Math.min(annDrag.start[1], annDrag.current[1])],
                max: [Math.max(annDrag.start[0], annDrag.current[0]), Math.max(annDrag.start[1], annDrag.current[1])],
                subscript: sub,
                shape: "square",
              });
            } else {
              onAddAnnotation({
                kind: "arrow",
                id: 0,
                start: annDrag.start,
                end: annDrag.current,
                style: "single",
              });
            }
            setAnnDrag(null);
          }
          setDragAtom(null);
          setPanning(null);
        }}
        onContextMenu={(e) => {
          e.preventDefault();
          setContextMenuTarget({ type: "canvas", x: e.clientX, y: e.clientY });
        }}
      >
        <defs>
          <marker id="mf-arrow-head" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
            <path d="M 0 0 L 10 5 L 0 10 z" fill={bondStroke} />
          </marker>
        </defs>

        {/* Persisted Annotations: Brackets / Arrows / Text */}
        {annotations.map((ann) => {
          if (ann.kind === "bracket") {
            const p1 = toScreen(ann.min[0], ann.max[1]);
            const p2 = toScreen(ann.max[0], ann.min[1]);
            const tick = 8;
            return (
              <g key={`ann-${ann.id}`} stroke={bondStroke} strokeWidth={1.6} fill="none">
                <polyline points={`${p1.sx + tick},${p1.sy} ${p1.sx},${p1.sy} ${p1.sx},${p2.sy} ${p1.sx + tick},${p2.sy}`} />
                <polyline points={`${p2.sx - tick},${p1.sy} ${p2.sx},${p1.sy} ${p2.sx},${p2.sy} ${p2.sx - tick},${p2.sy}`} />
                <text x={p2.sx + 4} y={p2.sy + 4} fontSize={12} fontStyle="italic" fontWeight={700} fill={bondStroke} stroke="none">
                  {ann.subscript}
                </text>
              </g>
            );
          }
          if (ann.kind === "arrow") {
            const s = toScreen(ann.start[0], ann.start[1]);
            const e = toScreen(ann.end[0], ann.end[1]);
            return (
              <g key={`ann-${ann.id}`}>
                <line
                  x1={s.sx}
                  y1={s.sy}
                  x2={e.sx}
                  y2={e.sy}
                  stroke={bondStroke}
                  strokeWidth={1.8}
                  markerEnd="url(#mf-arrow-head)"
                  markerStart={ann.style === "resonance" || ann.style === "reversible" ? "url(#mf-arrow-head)" : undefined}
                />
                {ann.label_top && (
                  <text x={0.5 * (s.sx + e.sx)} y={0.5 * (s.sy + e.sy) - 7} fontSize={11} textAnchor="middle" fill={bondStroke}>
                    {ann.label_top}
                  </text>
                )}
              </g>
            );
          }
          const tp = toScreen(ann.pos[0], ann.pos[1]);
          return (
            <text
              key={`ann-${ann.id}`}
              x={tp.sx}
              y={tp.sy}
              fontSize={ann.font_size || 12}
              fontWeight={ann.bold ? 700 : 500}
              fill={bondStroke}
            >
              {ann.text}
            </text>
          );
        })}

        {/* Bonds */}
        {bonds.map((b) => {
          const a = atoms[b.i];
          const c = atoms[b.j];
          if (!a || !c) return null;
          const [ax, ay] = getDisplayPos(a);
          const [cx, cy] = getDisplayPos(c);
          const p1 = toScreen(ax, ay);
          const p2 = toScreen(cx, cy);
          const dx = p2.sx - p1.sx;
          const dy = p2.sy - p1.sy;
          const len = Math.hypot(dx, dy) || 1;
          const sideSign = doubleBondSideSign(b.i, b.j, atoms, bonds);
          const nx = (-dy / len) * 3.8 * sideSign;
          const ny = (dx / len) * 3.8 * sideSign;
          const stereo = b.stereo ?? "none";

          const onBondClick = (ev: React.MouseEvent) => {
            ev.stopPropagation();
            if (activeTool === "erase") onDeleteBond(b.bond_id);
            else if (isStereoTool && onSetBondStereo) onSetBondStereo(b.bond_id, activeTool as BondStereo);
            else if (activeTool === "bond" || activeTool === "select") onCycleBond(b.bond_id);
          };

          return (
            <g
              key={b.bond_id}
              onClick={onBondClick}
              onContextMenu={(ev) => {
                ev.preventDefault();
                ev.stopPropagation();
                setContextMenuTarget({ type: "bond", bond: b, x: ev.clientX, y: ev.clientY });
              }}
              className="cursor-pointer"
            >
              <line x1={p1.sx} y1={p1.sy} x2={p2.sx} y2={p2.sy} stroke="transparent" strokeWidth={12} />
              {stereo === "wedge" ? (
                <polygon points={wedgePolygonPoints(p1, p2, 4.0)} fill={bondStroke} />
              ) : stereo === "dash" ? (
                dashBars(p1, p2, 4.0, 6).map((bar, bi) => (
                  <line key={bi} x1={bar.x1} y1={bar.y1} x2={bar.x2} y2={bar.y2} stroke={bondStroke} strokeWidth={1.35} strokeLinecap="round" />
                ))
              ) : stereo === "wavy" || stereo === "either" ? (
                <path d={wavyPath(p1, p2, 2.5)} fill="none" stroke={bondStroke} strokeWidth={strokeW * 0.85} strokeLinecap="round" />
              ) : stereo === "dative" ? (
                <line x1={p1.sx} y1={p1.sy} x2={p2.sx} y2={p2.sy} stroke={bondStroke} strokeWidth={strokeW} markerEnd="url(#mf-arrow-head)" />
              ) : stereo === "bold" ? (
                <line x1={p1.sx} y1={p1.sy} x2={p2.sx} y2={p2.sy} stroke={bondStroke} strokeWidth={strokeW * 2.1} strokeLinecap="round" />
              ) : b.order === 2 ? (
                <>
                  <line x1={p1.sx} y1={p1.sy} x2={p2.sx} y2={p2.sy} stroke={bondStroke} strokeWidth={strokeW} strokeLinecap="round" />
                  <line
                    x1={p1.sx + nx + dx * 0.12}
                    y1={p1.sy + ny + dy * 0.12}
                    x2={p2.sx + nx - dx * 0.12}
                    y2={p2.sy + ny - dy * 0.12}
                    stroke={bondStroke}
                    strokeWidth={strokeW * 0.9}
                    strokeLinecap="round"
                  />
                  {showStereoLabels && (() => {
                    const ez = perceiveDoubleBondEZ(b, atoms, bonds);
                    if (!ez) return null;
                    return (
                      <text
                        x={0.5 * (p1.sx + p2.sx) - nx * 1.9}
                        y={0.5 * (p1.sy + p2.sy) - ny * 1.9}
                        fontSize={8.5}
                        fontWeight={700}
                        fontStyle="italic"
                        textAnchor="middle"
                        dominantBaseline="central"
                        fill="var(--accent-primary)"
                        pointerEvents="none"
                      >
                        ({ez})
                      </text>
                    );
                  })()}
                </>
              ) : b.order === 3 ? (
                <>
                  <line x1={p1.sx} y1={p1.sy} x2={p2.sx} y2={p2.sy} stroke={bondStroke} strokeWidth={strokeW * 0.9} />
                  <line x1={p1.sx + nx} y1={p1.sy + ny} x2={p2.sx + nx} y2={p2.sy + ny} stroke={bondStroke} strokeWidth={strokeW * 0.75} />
                  <line x1={p1.sx - nx} y1={p1.sy - ny} x2={p2.sx - nx} y2={p2.sy - ny} stroke={bondStroke} strokeWidth={strokeW * 0.75} />
                </>
              ) : b.aromatic || b.order === 4 ? (
                <>
                  <line x1={p1.sx} y1={p1.sy} x2={p2.sx} y2={p2.sy} stroke={bondStroke} strokeWidth={strokeW} strokeLinecap="round" />
                  <line
                    x1={p1.sx + nx * 0.9 + dx * 0.1}
                    y1={p1.sy + ny * 0.9 + dy * 0.1}
                    x2={p2.sx + nx * 0.9 - dx * 0.1}
                    y2={p2.sy + ny * 0.9 - dy * 0.1}
                    stroke={bondStroke}
                    strokeWidth={strokeW * 0.72}
                    strokeDasharray="3.5 3"
                  />
                </>
              ) : (
                <line x1={p1.sx} y1={p1.sy} x2={p2.sx} y2={p2.sy} stroke={bondStroke} strokeWidth={strokeW} strokeLinecap="round" />
              )}
            </g>
          );
        })}

        {/* Linter 2D Clash Red-Dot Overlays */}
        {lintIssues
          .filter((li) => li.point_2d && li.code === "CLASH_2D")
          .map((li, idx) => {
            const p = toScreen(li.point_2d![0], li.point_2d![1]);
            return (
              <g key={`clash-${idx}`} pointerEvents="none">
                <circle cx={p.sx} cy={p.sy} r={11} fill="rgba(239,68,68,0.22)" stroke="#EF4444" strokeWidth={1.6} />
                <circle cx={p.sx} cy={p.sy} r={3.2} fill="#EF4444" />
              </g>
            );
          })}

        {/* Atoms */}
        {atoms.map((a) => {
          const [ax, ay] = getDisplayPos(a);
          const { sx, sy } = toScreen(ax, ay);
          const isSelected = selectedIndices.includes(a.index);
          const isBondSrc = bondStartAtom === a.atom_id;
          const fmt = formatAtomLabel(a, bonds, atoms, isSelected);
          const rs = showStereoLabels ? perceiveStereocenterRS(a, atoms, bonds) : null;
          let textColor = `rgb(${a.color[0]},${a.color[1]},${a.color[2]})`;
          if (a.symbol === "C" && !a.label_override) {
            textColor = darkTheme ? "#E2E8F0" : "#0F172A";
          } else if (!darkTheme) {
            if (a.symbol === "H") textColor = "#475569";
            else if (a.symbol === "S") textColor = "#B45309";
            else if (a.symbol === "F" || a.symbol === "Cl") textColor = "#047857";
          }

          return (
            <g
              key={a.atom_id}
              transform={`translate(${sx},${sy})`}
              className="cursor-pointer"
              onMouseEnter={() => setHoveredAtom(a)}
              onMouseLeave={() => setHoveredAtom(null)}
              onContextMenu={(ev) => {
                ev.preventDefault();
                ev.stopPropagation();
                setContextMenuTarget({ type: "atom", atom: a, x: ev.clientX, y: ev.clientY });
              }}
              onMouseDown={(ev) => {
                ev.stopPropagation();
                if (activeTool === "select" && ev.button === 0) {
                  setDragAtom({ atomId: a.atom_id, index: a.index, x2: a.x2, y2: a.y2, moved: false });
                } else if (activeTool === "chain" && ev.button === 0) {
                  setChainDrag({ startAtom: a.atom_id, origin: [a.x2, a.y2], current: [a.x2, a.y2] });
                }
              }}
              onClick={(ev) => {
                ev.stopPropagation();
                if (activeTool === "erase") {
                  onDeleteAtom(a.atom_id);
                  return;
                }
                if (activeTool === "atom") {
                  if (isSelected) onChangeElement(a.atom_id, activeElementZ);
                  else onAddAtom({ atomic_num: activeElementZ, bond_to: a.atom_id });
                  return;
                }
                if (activeTool === "bond") {
                  if (bondStartAtom === null) setBondStartAtom(a.atom_id);
                  else if (bondStartAtom === a.atom_id) setBondStartAtom(null);
                  else {
                    onAddBond(bondStartAtom, a.atom_id);
                    setBondStartAtom(null);
                  }
                  return;
                }
                if (activeTool === "ring") {
                  onAddRing({ attach_to: a.atom_id });
                  return;
                }
                if (activeTool === "fragment") {
                  onInsertFragment(a.atom_id);
                  return;
                }
                if (ev.shiftKey) {
                  onSelectIndices(
                    isSelected ? selectedIndices.filter((x) => x !== a.index) : [...selectedIndices, a.index]
                  );
                } else {
                  onSelectIndices([a.index]);
                }
              }}
            >
              {(isSelected || isBondSrc || a.lock_2d) && (
                <circle
                  r={12.5}
                  fill={isBondSrc ? "rgba(107,169,237,0.22)" : isSelected ? "rgba(49,183,165,0.22)" : "transparent"}
                  stroke={isBondSrc ? "#6BA9ED" : isSelected ? "#31B7A5" : "#F59E0B"}
                  strokeWidth={isSelected || isBondSrc ? 1.6 : 1.1}
                  strokeDasharray={a.lock_2d && !isSelected ? "2 2" : undefined}
                />
              )}
              <circle r={10} fill="transparent" />
              {fmt.show && (
                <>
                  <circle data-label-pill="true" r={fmt.text.length > 2 ? 10 : 7.5} fill={labelPillBg} />
                  <text
                    textAnchor="middle"
                    dominantBaseline="central"
                    fontSize={fmt.text.length > 2 ? 9.5 : a.symbol === "H" ? 10 : 12}
                    fontWeight={700}
                    fill={textColor}
                    fontFamily="Arial, Helvetica, 'Microsoft YaHei', sans-serif"
                  >
                    {fmt.text}
                    {a.formal_charge !== 0
                      ? a.formal_charge > 0
                        ? `+${a.formal_charge > 1 ? a.formal_charge : ""}`
                        : `${a.formal_charge < -1 ? a.formal_charge : "-"}`
                      : ""}
                  </text>
                </>
              )}
              {rs && (
                <text
                  x={10}
                  y={10}
                  fontSize={8.5}
                  fontWeight={700}
                  fontStyle="italic"
                  fill="#8B5CF6"
                  pointerEvents="none"
                >
                  ({rs})
                </text>
              )}
              {a.attachment_point && (
                <text x={-10} y={-8} fontSize={8.5} fontWeight={700} fill="#10B981">
                  {a.attachment_point === 1 ? "H*" : "T*"}
                </text>
              )}
              {showAtomIds && (
                <text x={8} y={-7} fontSize={8.5} fill="var(--accent-primary)" className="mono-num">
                  {a.display_id}
                </text>
              )}
            </g>
          );
        })}

        {/* Active Marquee / Lasso / Chain / Annotation / Rotation Handle Previews */}
        {selectionBox && (
          <g data-ui-overlay="true">
            <rect
              x={selectionBox.minX}
              y={selectionBox.minY}
              width={Math.max(4, selectionBox.maxX - selectionBox.minX)}
              height={Math.max(4, selectionBox.maxY - selectionBox.minY)}
              fill="rgba(59,130,246,0.04)"
              stroke="#3B82F6"
              strokeWidth={1.1}
              strokeDasharray="4 3"
              pointerEvents="none"
            />
            <line
              x1={selectionBox.handleX}
              y1={selectionBox.minY}
              x2={selectionBox.handleX}
              y2={selectionBox.handleY + 7}
              stroke="#3B82F6"
              strokeWidth={1.2}
              pointerEvents="none"
            />
            <g
              transform={`translate(${selectionBox.handleX},${selectionBox.handleY})`}
              className="cursor-grab"
              onMouseDown={(ev) => {
                ev.stopPropagation();
                const pt = toMol(ev.clientX, ev.clientY);
                setRotateDrag({
                  cx: selectionBox.cx,
                  cy: selectionBox.cy,
                  startAngle: Math.atan2(pt[1] - selectionBox.cy, pt[0] - selectionBox.cx),
                  deltaAngle: 0,
                });
              }}
            >
              <circle r={8} fill="var(--bg-secondary)" stroke="#3B82F6" strokeWidth={1.4} />
              <RotateCw size={9} x={-4.5} y={-4.5} color="#3B82F6" />
            </g>
          </g>
        )}
        {marquee && (() => {
          const p1 = toScreen(Math.min(marquee.x1, marquee.x2), Math.max(marquee.y1, marquee.y2));
          const p2 = toScreen(Math.max(marquee.x1, marquee.x2), Math.min(marquee.y1, marquee.y2));
          return (
            <rect
              x={p1.sx}
              y={p1.sy}
              width={Math.max(1, p2.sx - p1.sx)}
              height={Math.max(1, p2.sy - p1.sy)}
              fill="rgba(59,130,246,0.12)"
              stroke="#3B82F6"
              strokeWidth={1.2}
              strokeDasharray="4 3"
            />
          );
        })()}
        {lassoPts.length > 1 && (
          <polyline
            points={lassoPts.map((pt) => {
              const s = toScreen(pt[0], pt[1]);
              return `${s.sx},${s.sy}`;
            }).join(" ")}
            fill="rgba(59,130,246,0.10)"
            stroke="#3B82F6"
            strokeWidth={1.3}
            strokeDasharray="3 2"
          />
        )}
        {chainDrag && (() => {
          const p1 = toScreen(chainDrag.origin[0], chainDrag.origin[1]);
          const p2 = toScreen(chainDrag.current[0], chainDrag.current[1]);
          return (
            <line x1={p1.sx} y1={p1.sy} x2={p2.sx} y2={p2.sy} stroke="var(--accent-primary)" strokeWidth={1.8} strokeDasharray="5 3" />
          );
        })()}
        {annDrag && (() => {
          const p1 = toScreen(annDrag.start[0], annDrag.start[1]);
          const p2 = toScreen(annDrag.current[0], annDrag.current[1]);
          if (annDrag.kind === "bracket") {
            return (
              <rect
                x={Math.min(p1.sx, p2.sx)}
                y={Math.min(p1.sy, p2.sy)}
                width={Math.abs(p2.sx - p1.sx)}
                height={Math.abs(p2.sy - p1.sy)}
                fill="none"
                stroke="var(--accent-primary)"
                strokeWidth={1.4}
                strokeDasharray="4 3"
              />
            );
          }
          return (
            <line x1={p1.sx} y1={p1.sy} x2={p2.sx} y2={p2.sy} stroke="var(--accent-primary)" strokeWidth={1.8} markerEnd="url(#mf-arrow-head)" />
          );
        })()}
      </svg>

      <CanvasContextMenu
        target={contextMenuTarget}
        onClose={() => setContextMenuTarget(null)}
        onChangeElement={onChangeElement}
        onDeleteAtom={onDeleteAtom}
        onSetBondOrder={onSetBondOrder}
        onSetBondStereo={onSetBondStereo}
        onSetAtomCharge={onSetAtomCharge}
        onSetAtomProps2D={onSetAtomProps2D}
        onDeleteBond={onDeleteBond}
        onClean3D={onClean3D}
        onDeClash2D={onDeClash2D}
        onFlipH={() => handleFlip("h")}
        onFlipV={() => handleFlip("v")}
        onDuplicate={
          onDuplicateSelection && selectedIndices.length > 0
            ? () => {
                const ids = selectedIndices
                  .map((i) => atoms[i]?.atom_id)
                  .filter((id): id is number => id !== undefined);
                if (ids.length > 0) onDuplicateSelection(ids);
              }
            : undefined
        }
        onExportCdxml={onExportCdxml}
        onFitCamera={onFitCamera}
        onSelectAll={() => onSelectIndices(atoms.map((_, i) => i))}
        onOpenPeriodicTable={onOpenPeriodicTable}
      />
    </div>
  );
};
