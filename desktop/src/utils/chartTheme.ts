/**
 * Publication-grade 2D chart theme & colorblind-safe palette system.
 * Completely decoupled from dark/light UI themes so exported SVGs/PNGs
 * always render cleanly in ACS/Nature manuscripts, PPT, and Illustrator.
 */

export type ChartThemeId = "acs-bold" | "nature-minimal" | "transparent-dark" | "dark-talk";

export interface ChartThemeSpec {
  id: ChartThemeId;
  label: string;
  bg: string; // "transparent" for alpha background
  fg: string;
  muted: string;
  axisColor: string;
  gridColor: string;
  boxed: boolean;
  showGridDefault: boolean;
  fontFamily: string;
  fontWeight: number;
  lineWidth: number;
}

export const CHART_THEMES: Record<ChartThemeId, ChartThemeSpec> = {
  "acs-bold": {
    id: "acs-bold",
    label: "ACS 粗体（默认）",
    bg: "#ffffff",
    fg: "#0f172a",
    muted: "#334155",
    axisColor: "#0f172a",
    gridColor: "#e2e8f0",
    boxed: true,
    showGridDefault: true,
    fontFamily: "Arial, Helvetica, sans-serif",
    fontWeight: 700,
    lineWidth: 2.2,
  },
  "nature-minimal": {
    id: "nature-minimal",
    label: "Nature 极简",
    bg: "#ffffff",
    fg: "#111827",
    muted: "#4b5563",
    axisColor: "#111827",
    gridColor: "#f1f5f9",
    boxed: false,
    showGridDefault: false,
    fontFamily: "Helvetica, Arial, sans-serif",
    fontWeight: 600,
    lineWidth: 1.9,
  },
  "transparent-dark": {
    id: "transparent-dark",
    label: "透明黑字（PPT）",
    bg: "transparent",
    fg: "#0f172a",
    muted: "#334155",
    axisColor: "#0f172a",
    gridColor: "rgba(15,23,42,0.14)",
    boxed: true,
    showGridDefault: false,
    fontFamily: "Arial, Helvetica, sans-serif",
    fontWeight: 700,
    lineWidth: 2.2,
  },
  "dark-talk": {
    id: "dark-talk",
    label: "暗色汇报",
    bg: "#0f172a",
    fg: "#f1f5f9",
    muted: "#94a3b8",
    axisColor: "#cbd5e1",
    gridColor: "rgba(148,163,184,0.22)",
    boxed: false,
    showGridDefault: true,
    fontFamily: "Arial, Helvetica, sans-serif",
    fontWeight: 600,
    lineWidth: 2.2,
  },
};

export interface ChartPaletteSpec {
  id: string;
  label: string;
  colors: string[];
}

export const CHART_PALETTES: ChartPaletteSpec[] = [
  { id: "okabe-ito", label: "Okabe-Ito (色盲友好)", colors: ["#0072B2", "#D55E00", "#009E73", "#CC79A7", "#E69F00"] },
  { id: "classic-br", label: "经典蓝 / 红", colors: ["#1D4ED8", "#DC2626", "#059669", "#7C3AED", "#D97706"] },
  { id: "origin", label: "Origin 墨黑 / 深红", colors: ["#111827", "#B91C1C", "#1D4ED8", "#047857", "#B45309"] },
  { id: "teal-purple", label: "青 / 紫", colors: ["#0D9488", "#7C3AED", "#2563EB", "#DB2777", "#D97706"] },
  { id: "green-rose", label: "绿 / 玫红", colors: ["#059669", "#E11D48", "#0284C7", "#9333EA", "#CA8A04"] },
  { id: "indigo-amber", label: "靛蓝 / 琥珀金", colors: ["#4338CA", "#D97706", "#0F766E", "#BE123C", "#0284C7"] },
];

export function exportSvgElement(svg: SVGSVGElement, filename: string): void {
  const xml = new XMLSerializer().serializeToString(svg);
  const blob = new Blob([xml], { type: "image/svg+xml;charset=utf-8" });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = filename;
  a.click();
  URL.revokeObjectURL(a.href);
}

export function exportSvgAsPng(
  svg: SVGSVGElement,
  filename: string,
  scale = 2,
  bgColor = "#ffffff"
): void {
  const w = Number(svg.getAttribute("width")) || svg.viewBox.baseVal.width || 640;
  const h = Number(svg.getAttribute("height")) || svg.viewBox.baseVal.height || 300;
  const xml = new XMLSerializer().serializeToString(svg);
  const svgBlob = new Blob([xml], { type: "image/svg+xml;charset=utf-8" });
  const url = URL.createObjectURL(svgBlob);
  const img = new Image();
  img.onload = () => {
    const canvas = document.createElement("canvas");
    canvas.width = Math.round(w * scale);
    canvas.height = Math.round(h * scale);
    const ctx = canvas.getContext("2d");
    if (ctx) {
      if (bgColor !== "transparent") {
        ctx.fillStyle = bgColor;
        ctx.fillRect(0, 0, canvas.width, canvas.height);
      }
      ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
      const a = document.createElement("a");
      a.href = canvas.toDataURL("image/png");
      a.download = filename;
      a.click();
    }
    URL.revokeObjectURL(url);
  };
  img.onerror = () => URL.revokeObjectURL(url);
  img.src = url;
}
