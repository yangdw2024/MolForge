import React, { useRef, useState } from "react";
import { Download, SlidersHorizontal } from "lucide-react";
import type { QcParsedOrbitalResult, TightBindingResult } from "../../types/studio";
import {
  CHART_PALETTES,
  CHART_THEMES,
  exportSvgAsPng,
  exportSvgElement,
  type ChartThemeId,
} from "../../utils/chartTheme";

interface Props {
  tbResult: TightBindingResult | null;
  qcParsed: QcParsedOrbitalResult | null;
  activeName: string;
}

export const EnergyLadderChart: React.FC<Props> = ({ tbResult, qcParsed, activeName }) => {
  const svgRef = useRef<SVGSVGElement | null>(null);
  const [hoveredCol, setHoveredCol] = useState<string | null>(null);
  const [themeId, setThemeId] = useState<ChartThemeId>("acs-bold");
  const [paletteId, setPaletteId] = useState<string>("okabe-ito");
  const [showGrid, setShowGrid] = useState<boolean>(true);
  const [styleOpen, setStyleOpen] = useState<boolean>(false);

  const theme = CHART_THEMES[themeId];
  const palette = CHART_PALETTES.find((p) => p.id === paletteId) ?? CHART_PALETTES[0];

  const columns: Array<{
    name: string;
    homo: number;
    lumo: number;
    color: string;
    marker: "circle" | "square" | "triangle" | "diamond";
    source: string;
  }> = [];

  if (tbResult && typeof tbResult.homo_ev === "number" && typeof tbResult.lumo_ev === "number") {
    columns.push({
      name: tbResult.molecule_name || activeName,
      homo: tbResult.homo_ev,
      lumo: tbResult.lumo_ev,
      color: palette.colors[0],
      marker: "circle",
      source: tbResult.method || "Tight-Binding 实时实算",
    });
  }
  if (qcParsed) {
    columns.push({
      name: `${qcParsed.kind.toUpperCase()} 导入结果`,
      homo: qcParsed.homo_ev,
      lumo: qcParsed.lumo_ev,
      color: palette.colors[3] ?? palette.colors[0],
      marker: "diamond",
      source: qcParsed.method,
    });
  }

  const refs = tbResult?.references ?? [
    { name: "PM6 (经典给体)", homo_ev: -5.5, lumo_ev: -3.61, color: palette.colors[1] },
    { name: "Y6 (经典受体)", homo_ev: -5.65, lumo_ev: -4.1, color: palette.colors[2] },
  ];
  refs.slice(0, 3).forEach((r, idx) => {
    columns.push({
      name: r.name.split(" ")[0],
      homo: r.homo_ev,
      lumo: r.lumo_ev,
      color: palette.colors[(idx + 1) % palette.colors.length],
      marker: idx === 0 ? "square" : "triangle",
      source: "OSC 基准材料库",
    });
  });

  const w = 680;
  const h = 300;
  const padL = 66;
  const padR = 24;
  const padT = 26;
  const padB = 42;
  const plotW = w - padL - padR;
  const plotH = h - padT - padB;

  const allE = columns.flatMap((c) => [c.homo, c.lumo]);
  const eMin = Math.floor(Math.min(-7.2, ...allE) * 2) / 2 - 0.3;
  const eMax = Math.ceil(Math.max(-1.8, ...allE) * 2) / 2 + 0.3;
  const yOf = (ev: number) => padT + ((eMax - ev) / Math.max(1e-4, eMax - eMin)) * plotH;
  const ticks: number[] = [];
  for (let v = Math.ceil(eMin); v <= Math.floor(eMax); v += 1) ticks.push(v);

  const safeSlug = activeName.replace(/\s+/g, "_");

  return (
    <div
      className="studio-surface p-3 space-y-2.5"
      onContextMenu={(e) => {
        e.preventDefault();
        setStyleOpen((v) => !v);
      }}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h3 className="text-[13px] font-semibold">前线分子轨道能级阶梯图 (HOMO / LUMO Energy Ladder)</h3>
          <p className="text-[11px]" style={{ color: "var(--text-secondary)" }}>
            纵轴：真空能级相对能量 (eV) · 出版级白底解耦（右键图表切换 ACS / Nature / 透明底 / 色盲配色）
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-1.5">
          <button type="button" onClick={() => setStyleOpen((v) => !v)} className="studio-btn !h-7 !px-2">
            <SlidersHorizontal size={12} />
            <span>风格</span>
          </button>
          <button
            type="button"
            onClick={() => svgRef.current && exportSvgElement(svgRef.current, `${safeSlug}_energy_ladder.svg`)}
            className="studio-btn !h-7 !px-2.5"
          >
            <Download size={12.5} />
            <span>SVG</span>
          </button>
          <button
            type="button"
            onClick={() =>
              svgRef.current &&
              exportSvgAsPng(svgRef.current, `${safeSlug}_energy_ladder_2x.png`, 2, theme.bg)
            }
            className="studio-btn !h-7 !px-2.5"
          >
            <Download size={12.5} />
            <span>PNG</span>
          </button>
        </div>
      </div>

      {styleOpen && (
        <div
          className="studio-inset p-2.5 flex flex-wrap items-center gap-3 text-[11.5px]"
          style={{ borderColor: "var(--border-strong)" }}
        >
          <label className="flex items-center gap-1.5">
            <span style={{ color: "var(--text-secondary)" }}>预设</span>
            <select
              value={themeId}
              onChange={(e) => {
                const next = e.target.value as ChartThemeId;
                setThemeId(next);
                setShowGrid(CHART_THEMES[next].showGridDefault);
              }}
              className="studio-input !h-6.5 text-[11px]"
            >
              {Object.values(CHART_THEMES).map((t) => (
                <option key={t.id} value={t.id}>
                  {t.label}
                </option>
              ))}
            </select>
          </label>
          <label className="flex items-center gap-1.5">
            <span style={{ color: "var(--text-secondary)" }}>配色</span>
            <select
              value={paletteId}
              onChange={(e) => setPaletteId(e.target.value)}
              className="studio-input !h-6.5 text-[11px]"
            >
              {CHART_PALETTES.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.label}
                </option>
              ))}
            </select>
          </label>
          <label className="flex items-center gap-1 cursor-pointer">
            <input type="checkbox" checked={showGrid} onChange={(e) => setShowGrid(e.target.checked)} />
            <span>网格</span>
          </label>
        </div>
      )}

      <div className="w-full max-w-full overflow-auto rounded-lg" style={{ border: "1px solid var(--border-subtle)" }}>
        <svg
          ref={svgRef}
          width={w}
          height={h}
          viewBox={`0 0 ${w} ${h}`}
          className="w-full h-auto block"
          style={{
            background:
              theme.bg === "transparent"
                ? "repeating-conic-gradient(#e2e8f0 0% 25%, #ffffff 0% 50%) 50% / 12px 12px"
                : theme.bg,
          }}
        >
          {theme.bg !== "transparent" && <rect x={0} y={0} width={w} height={h} fill={theme.bg} />}
          {theme.boxed && (
            <rect x={padL} y={padT} width={plotW} height={plotH} fill="none" stroke={theme.axisColor} strokeWidth={1.3} />
          )}

          {/* Y Axis Title & Ticks */}
          <text
            x={18}
            y={h / 2}
            transform={`rotate(-90 18 ${h / 2})`}
            textAnchor="middle"
            fontSize={12}
            fontFamily={theme.fontFamily}
            fontWeight={theme.fontWeight}
            fill={theme.fg}
          >
            Orbital Energy (eV)
          </text>
          {ticks.map((ev) => {
            const y = yOf(ev);
            return (
              <g key={ev}>
                {showGrid && (
                  <line x1={padL} y1={y} x2={w - padR} y2={y} stroke={theme.gridColor} strokeDasharray="3 3" strokeWidth={0.9} />
                )}
                <text
                  x={padL - 8}
                  y={y + 4}
                  textAnchor="end"
                  fontSize={10.5}
                  fontFamily={theme.fontFamily}
                  fontWeight={theme.fontWeight}
                  fill={theme.muted}
                >
                  {ev.toFixed(1)}
                </text>
              </g>
            );
          })}

          {/* Columns */}
          {columns.map((c, idx) => {
            const colW = plotW / Math.max(1, columns.length);
            const cx = padL + colW * (idx + 0.5);
            const barHalf = Math.min(44, colW * 0.28);
            const yH = yOf(c.homo);
            const yL = yOf(c.lumo);
            const gap = (c.lumo - c.homo).toFixed(2);
            const isHov = hoveredCol === c.name;

            return (
              <g
                key={`${c.name}-${idx}`}
                onMouseEnter={() => setHoveredCol(c.name)}
                onMouseLeave={() => setHoveredCol(null)}
                style={{ opacity: hoveredCol && !isHov ? 0.5 : 1 }}
              >
                <line x1={cx} y1={yL} x2={cx} y2={yH} stroke={c.color} strokeDasharray="3 2.5" strokeWidth={1.3} />
                <line x1={cx - barHalf} y1={yL} x2={cx + barHalf} y2={yL} stroke={c.color} strokeWidth={3.4} strokeLinecap="round" />
                <line x1={cx - barHalf} y1={yH} x2={cx + barHalf} y2={yH} stroke={c.color} strokeWidth={3.4} strokeLinecap="round" />
                {c.marker === "circle" && <circle cx={cx} cy={yL} r={3.8} fill={c.color} />}
                {c.marker === "square" && <rect x={cx - 3.5} y={yL - 3.5} width={7} height={7} fill={c.color} />}
                {c.marker === "triangle" && <polygon points={`${cx},${yL - 4.5} ${cx - 4},${yL + 3.5} ${cx + 4},${yL + 3.5}`} fill={c.color} />}
                {c.marker === "diamond" && <polygon points={`${cx},${yL - 4.5} ${cx + 4.5},${yL} ${cx},${yL + 4.5} ${cx - 4.5},${yL}`} fill={c.color} />}

                <text x={cx} y={yL - 8} textAnchor="middle" fontSize={10.5} fontWeight={700} fill={c.color} fontFamily={theme.fontFamily}>
                  L {c.lumo.toFixed(2)}
                </text>
                <text x={cx} y={yH + 14} textAnchor="middle" fontSize={10.5} fontWeight={700} fill={c.color} fontFamily={theme.fontFamily}>
                  H {c.homo.toFixed(2)}
                </text>
                <text x={cx} y={(yH + yL) * 0.5 + 3} textAnchor="middle" fontSize={10} fontWeight={theme.fontWeight} fill={theme.fg} fontFamily={theme.fontFamily}>
                  Eg={gap} eV
                </text>
                <text x={cx} y={h - 14} textAnchor="middle" fontSize={11.5} fontWeight={theme.fontWeight} fill={theme.fg} fontFamily={theme.fontFamily}>
                  {c.name}
                </text>
              </g>
            );
          })}
        </svg>
      </div>
    </div>
  );
};
