import React, { useRef, useState } from "react";
import { Download, SlidersHorizontal } from "lucide-react";
import type { AnalysisRunResult } from "../../types/studio";
import {
  CHART_PALETTES,
  CHART_THEMES,
  exportSvgAsPng,
  exportSvgElement,
  type ChartThemeId,
} from "../../utils/chartTheme";

interface Props {
  result: AnalysisRunResult | null;
}

export const AnalysisPlotChart: React.FC<Props> = ({ result }) => {
  const svgRef = useRef<SVGSVGElement | null>(null);
  const [themeId, setThemeId] = useState<ChartThemeId>("acs-bold");
  const [paletteId, setPaletteId] = useState<string>("okabe-ito");
  const [showGrid, setShowGrid] = useState<boolean>(true);
  const [reverseX, setReverseX] = useState<boolean>(false);
  const [reverseY, setReverseY] = useState<boolean>(false);
  const [styleOpen, setStyleOpen] = useState<boolean>(false);

  const theme = CHART_THEMES[themeId];
  const palette = CHART_PALETTES.find((p) => p.id === paletteId) ?? CHART_PALETTES[0];
  const lineColor = palette.colors[0];

  if (!result) {
    return (
      <div className="studio-surface p-8 text-center space-y-1.5">
        <div className="text-[13px] font-semibold">尚未运行分析项</div>
        <p className="text-[12px]" style={{ color: "var(--text-secondary)" }}>
          请从左侧分析方法目录中选择任意模块（如 CORE-01 / PROP-MPP / WFN-12）执行实算或解析。
        </p>
      </div>
    );
  }

  const hasPlot = result.plot_x.length > 0 && result.plot_y.length === result.plot_x.length;

  const exportCsv = () => {
    if (!hasPlot) return;
    const rows = [`${result.x_label || "x"},${result.y_label || "y"}`];
    for (let i = 0; i < result.plot_x.length; i++) {
      rows.push(`${result.plot_x[i]},${result.plot_y[i]}`);
    }
    const blob = new Blob([rows.join("\n")], { type: "text/csv;charset=utf-8" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = `${result.analysis_id}_curve.csv`;
    a.click();
    URL.revokeObjectURL(a.href);
  };

  const exportLatex = () => {
    if (!hasPlot) return;
    const sample = result.plot_x.slice(0, 60);
    const lines = [
      "\\begin{table}[htbp]",
      "\\centering",
      `\\caption{${result.analysis_id}: ${result.title}}`,
      "\\begin{tabular}{rr}",
      "\\toprule",
      `${result.x_label || "x"} & ${result.y_label || "y"} \\\\`,
      "\\midrule",
      ...sample.map((x, i) => `${x.toFixed(4)} & ${result.plot_y[i].toFixed(4)} \\\\`),
      "\\bottomrule",
      "\\end{tabular}",
      "\\end{table}",
    ];
    const blob = new Blob([lines.join("\n")], { type: "text/x-tex;charset=utf-8" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = `${result.analysis_id}_table.tex`;
    a.click();
    URL.revokeObjectURL(a.href);
  };

  const w = 640;
  const h = 260;
  const padL = 62;
  const padR = 22;
  const padT = 22;
  const padB = 42;
  const plotW = w - padL - padR;
  const plotH = h - padT - padB;
  const clipId = `mf-clip-${result.analysis_id.replace(/[^a-zA-Z0-9_-]/g, "")}`;

  let pathD = "";
  let pts: Array<{ x: number; y: number; rawX: number; rawY: number }> = [];
  let minX = 0, maxX = 1, minY = 0, maxY = 1;

  if (hasPlot) {
    minX = Math.min(...result.plot_x);
    maxX = Math.max(...result.plot_x);
    minY = Math.min(...result.plot_y);
    maxY = Math.max(...result.plot_y);
    const spanX = Math.max(1e-6, maxX - minX);
    const spanY = Math.max(1e-6, maxY - minY);
    pts = result.plot_x.map((vx, i) => {
      const tx = (vx - minX) / spanX;
      const ty = (result.plot_y[i] - minY) / spanY;
      return {
        x: padL + (reverseX ? 1 - tx : tx) * plotW,
        y: padT + (reverseY ? ty : 1 - ty) * plotH,
        rawX: vx,
        rawY: result.plot_y[i],
      };
    });
    pathD = pts
      .map((p, i) => `${i === 0 ? "M" : "L"} ${p.x.toFixed(1)} ${p.y.toFixed(1)}`)
      .join(" ");
  }

  return (
    <div
      className="studio-surface p-3 space-y-2.5"
      onContextMenu={(e) => {
        if (hasPlot) {
          e.preventDefault();
          setStyleOpen((v) => !v);
        }
      }}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <div className="flex items-center gap-2">
            <span
              className="mono-num text-[11px] px-1.5 py-0.5 rounded font-semibold"
              style={{ backgroundColor: "var(--accent-soft)", color: "var(--accent-primary)" }}
            >
              {result.analysis_id}
            </span>
            <h3 className="text-[13px] font-semibold">{result.title}</h3>
          </div>
          <p className="text-[11.5px] mt-0.5" style={{ color: "var(--text-secondary)" }}>
            状态：{result.status} · 出版级白底解耦出图（右键图表可调参）
          </p>
        </div>

        {hasPlot && (
          <div className="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              onClick={() => setStyleOpen((v) => !v)}
              className="studio-btn !h-7 !px-2"
              title="切换出版主题、色盲友好配色与正反轴"
            >
              <SlidersHorizontal size={12} />
              <span>风格</span>
            </button>
            <button type="button" onClick={exportCsv} className="studio-btn !h-7 !px-2">
              <Download size={12} />
              <span>CSV</span>
            </button>
            <button type="button" onClick={exportLatex} className="studio-btn !h-7 !px-2">
              <Download size={12} />
              <span>LaTeX</span>
            </button>
            <button
              type="button"
              onClick={() => svgRef.current && exportSvgElement(svgRef.current, `${result.analysis_id}_plot.svg`)}
              className="studio-btn !h-7 !px-2"
            >
              <Download size={12} />
              <span>SVG</span>
            </button>
            <button
              type="button"
              onClick={() =>
                svgRef.current &&
                exportSvgAsPng(svgRef.current, `${result.analysis_id}_plot_2x.png`, 2, theme.bg)
              }
              className="studio-btn !h-7 !px-2"
            >
              <Download size={12} />
              <span>PNG</span>
            </button>
          </div>
        )}
      </div>

      {hasPlot && styleOpen && (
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
          <label className="flex items-center gap-1 cursor-pointer">
            <input type="checkbox" checked={reverseX} onChange={(e) => setReverseX(e.target.checked)} />
            <span>X 反轴</span>
          </label>
          <label className="flex items-center gap-1 cursor-pointer">
            <input type="checkbox" checked={reverseY} onChange={(e) => setReverseY(e.target.checked)} />
            <span>Y 反轴</span>
          </label>
        </div>
      )}

      {hasPlot ? (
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
            <defs>
              <clipPath id={clipId}>
                <rect x={padL} y={padT} width={plotW} height={plotH} />
              </clipPath>
            </defs>
            {theme.bg !== "transparent" && <rect x={0} y={0} width={w} height={h} fill={theme.bg} />}

            {showGrid &&
              [0.25, 0.5, 0.75].map((f) => (
                <g key={f}>
                  <line x1={padL} y1={padT + f * plotH} x2={w - padR} y2={padT + f * plotH} stroke={theme.gridColor} strokeWidth={1} strokeDasharray="3 3" />
                  <line x1={padL + f * plotW} y1={padT} x2={padL + f * plotW} y2={h - padB} stroke={theme.gridColor} strokeWidth={1} strokeDasharray="3 3" />
                </g>
              ))}

            {theme.boxed ? (
              <rect x={padL} y={padT} width={plotW} height={plotH} fill="none" stroke={theme.axisColor} strokeWidth={1.3} />
            ) : (
              <>
                <line x1={padL} y1={h - padB} x2={w - padR} y2={h - padB} stroke={theme.axisColor} strokeWidth={1.3} />
                <line x1={padL} y1={padT} x2={padL} y2={h - padB} stroke={theme.axisColor} strokeWidth={1.3} />
              </>
            )}

            <g clipPath={`url(#${clipId})`}>
              <path d={pathD} fill="none" stroke={lineColor} strokeWidth={theme.lineWidth} strokeLinecap="round" strokeLinejoin="round" />
              {pts.length <= 80 &&
                pts.map((p, i) => (
                  <circle key={i} cx={p.x} cy={p.y} r={3.2} fill={lineColor}>
                    <title>{`(${p.rawX.toFixed(3)}, ${p.rawY.toFixed(3)})`}</title>
                  </circle>
                ))}
            </g>

            <text
              x={(padL + w - padR) / 2}
              y={h - 11}
              textAnchor="middle"
              fontSize={12}
              fontFamily={theme.fontFamily}
              fontWeight={theme.fontWeight}
              fill={theme.fg}
            >
              {result.x_label || "Index"}
            </text>
            <text
              x={16}
              y={(padT + h - padB) / 2}
              transform={`rotate(-90 16 ${(padT + h - padB) / 2})`}
              textAnchor="middle"
              fontSize={12}
              fontFamily={theme.fontFamily}
              fontWeight={theme.fontWeight}
              fill={theme.fg}
            >
              {result.y_label || "Value"}
            </text>
            <text x={padL - 7} y={padT + 9} textAnchor="end" fontSize={10.5} fontFamily={theme.fontFamily} fontWeight={theme.fontWeight} fill={theme.muted}>
              {(reverseY ? minY : maxY).toFixed(2)}
            </text>
            <text x={padL - 7} y={h - padB} textAnchor="end" fontSize={10.5} fontFamily={theme.fontFamily} fontWeight={theme.fontWeight} fill={theme.muted}>
              {(reverseY ? maxY : minY).toFixed(2)}
            </text>
            <text x={padL} y={h - padB + 15} textAnchor="start" fontSize={10.5} fontFamily={theme.fontFamily} fontWeight={theme.fontWeight} fill={theme.muted}>
              {(reverseX ? maxX : minX).toFixed(2)}
            </text>
            <text x={w - padR} y={h - padB + 15} textAnchor="end" fontSize={10.5} fontFamily={theme.fontFamily} fontWeight={theme.fontWeight} fill={theme.muted}>
              {(reverseX ? minX : maxX).toFixed(2)}
            </text>
          </svg>
        </div>
      ) : (
        <div className="studio-inset p-4 text-[12px]" style={{ color: "var(--text-secondary)" }}>
          该分析返回结构化数值指标（无二维曲线序列）。摘要：
          <span className="font-medium" style={{ color: "var(--text-primary)" }}>
            {result.summary}
          </span>
        </div>
      )}
    </div>
  );
};
