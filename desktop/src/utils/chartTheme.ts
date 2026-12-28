/**
 * Publication-grade 2D chart theme & colorblind-safe palette system
 * implementing the cross-repo `ecofig.style.v1` contract (aligned with WaveCraft
 * and ACS/JPCL/Nature manuscript standards).
 *
 * Completely decoupled from dark/light UI themes so exported SVGs/PNGs
 * always render cleanly in manuscripts, PPT, and Illustrator.
 */

export const ECOFIG_STYLE_SCHEMA = "ecofig.style.v1" as const;

export type ChartThemeId =
  | "acs-bold"
  | "nature-minimal"
  | "transparent-dark"
  | "transparent-pub"
  | "cn-thesis"
  | "dark-talk";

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
    showGridDefault: false, // ecofig.style.v1: closed box, clean no-grid default
    fontFamily: "Arial, Helvetica, 'Microsoft YaHei', sans-serif",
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
  "transparent-pub": {
    id: "transparent-pub",
    label: "出版透明底（ecofig）",
    bg: "transparent",
    fg: "#000000",
    muted: "#1e293b",
    axisColor: "#000000",
    gridColor: "rgba(0,0,0,0.12)",
    boxed: true,
    showGridDefault: false,
    fontFamily: "Arial, Helvetica, sans-serif",
    fontWeight: 700,
    lineWidth: 2.2,
  },
  "cn-thesis": {
    id: "cn-thesis",
    label: "中文硕博论文（宋体+TNR）",
    bg: "#ffffff",
    fg: "#000000",
    muted: "#334155",
    axisColor: "#000000",
    gridColor: "#e5e7eb",
    boxed: true,
    showGridDefault: false,
    fontFamily: "'Times New Roman', SimSun, 'Songti SC', serif",
    fontWeight: 700,
    lineWidth: 2.0,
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
  {
    id: "okabe-ito",
    label: "Okabe-Ito (色盲友好)",
    colors: ["#0072B2", "#D55E00", "#009E73", "#CC79A7", "#E69F00", "#56B4E9", "#334155"],
  },
  { id: "classic-br", label: "经典蓝 / 红", colors: ["#0284C7", "#E11D48", "#10B981", "#7C3AED", "#D97706"] },
  { id: "origin", label: "Origin 墨黑 / 深红", colors: ["#111827", "#B91C1C", "#1D4ED8", "#047857", "#B45309"] },
  { id: "teal-purple", label: "青 / 紫", colors: ["#0D9488", "#7C3AED", "#2563EB", "#DB2777", "#D97706"] },
  { id: "green-rose", label: "绿 / 玫红", colors: ["#059669", "#E11D48", "#0284C7", "#9333EA", "#CA8A04"] },
  { id: "indigo-amber", label: "靛蓝 / 琥珀金", colors: ["#4338CA", "#D97706", "#0F766E", "#BE123C", "#0284C7"] },
];

export interface EcoFigStyleV1 {
  schema: typeof ECOFIG_STYLE_SCHEMA;
  preset: ChartThemeId;
  palette: string;
  colors: string[];
  dpi: number;
  width_in: number;
  height_in: number;
  theme: ChartThemeSpec;
}

export function exportEcoFigStyleV1(
  preset: ChartThemeId = "acs-bold",
  paletteId = "okabe-ito",
  widthIn = 3.25,
  heightIn = 2.45,
  dpi = 600
): EcoFigStyleV1 {
  const theme = CHART_THEMES[preset] ?? CHART_THEMES["acs-bold"];
  const pal = CHART_PALETTES.find((p) => p.id === paletteId) ?? CHART_PALETTES[0];
  return {
    schema: ECOFIG_STYLE_SCHEMA,
    preset: theme.id,
    palette: pal.id,
    colors: [...pal.colors],
    dpi,
    width_in: widthIn,
    height_in: heightIn,
    theme: { ...theme },
  };
}

export function parseEcoFigStyleV1(rawJson: string): EcoFigStyleV1 {
  const obj = JSON.parse(rawJson) as Partial<EcoFigStyleV1> & {
    presetId?: string;
    paletteId?: string;
    primaryColor?: string;
    secondaryColor?: string;
    accentColor?: string;
  };
  if (obj.schema !== ECOFIG_STYLE_SCHEMA) {
    throw new Error(`Invalid ecofig style schema: expected '${ECOFIG_STYLE_SCHEMA}'`);
  }
  const rawPreset = obj.preset ?? obj.presetId;
  const presetKey = (rawPreset && rawPreset in CHART_THEMES ? rawPreset : "acs-bold") as ChartThemeId;
  const rawPalette = obj.palette ?? obj.paletteId;
  const palId = rawPalette && CHART_PALETTES.some((p) => p.id === rawPalette) ? rawPalette : "okabe-ito";
  const base = exportEcoFigStyleV1(
    presetKey,
    palId,
    typeof obj.width_in === "number" && obj.width_in > 0 ? obj.width_in : 3.25,
    typeof obj.height_in === "number" && obj.height_in > 0 ? obj.height_in : 2.45,
    typeof obj.dpi === "number" && obj.dpi >= 150 ? obj.dpi : 600
  );
  if (Array.isArray(obj.colors) && obj.colors.length > 0) {
    base.colors = obj.colors.map(String);
  } else if (obj.primaryColor && obj.secondaryColor && obj.accentColor) {
    base.colors = [obj.primaryColor, obj.secondaryColor, obj.accentColor];
  }
  return base;
}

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

/** Export an SVG at physical print width (inches) and target DPI (default 600 DPI). */
export function exportSvgAtPhysicalDpi(
  svg: SVGSVGElement,
  filename: string,
  widthInches = 3.25,
  dpi = 600,
  bgColor = "#ffffff"
): void {
  const w = Number(svg.getAttribute("width")) || svg.viewBox.baseVal.width || 640;
  const targetPx = Math.max(600, Math.round(widthInches * dpi));
  const scale = targetPx / Math.max(1, w);
  exportSvgAsPng(svg, filename, scale, bgColor);
}

/** Export numeric columns to Origin / DoubaoPlot compatible CSV. */
export function exportOriginCsv(headers: string[], rows: Array<Array<string | number>>, filename: string): void {
  const lines = [headers.join(",")];
  for (const r of rows) {
    lines.push(r.map((v) => String(v)).join(","));
  }
  const blob = new Blob([lines.join("\n")], { type: "text/csv;charset=utf-8" });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = filename;
  a.click();
  URL.revokeObjectURL(a.href);
}
