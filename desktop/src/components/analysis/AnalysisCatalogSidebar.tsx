import React, { useMemo, useState } from "react";
import { FlaskConical, PanelLeftClose, PanelLeftOpen, Search } from "lucide-react";
import type { AnalysisCatalogItem } from "../../types/studio";

interface AnalysisCatalogSidebarProps {
  analysisCatalog: AnalysisCatalogItem[];
  selectedId: string;
  onSelectMethod: (id: string) => void;
}

export const AnalysisCatalogSidebar: React.FC<AnalysisCatalogSidebarProps> = ({
  analysisCatalog,
  selectedId,
  onSelectMethod,
}) => {
  const [category, setCategory] = useState("全部");
  const [search, setSearch] = useState("");
  const [sidebarWidth, setSidebarWidth] = useState<number>(() => {
    try {
      const raw = window.localStorage.getItem("molforge.analysisSidebarWidth");
      const n = raw ? Number(raw) : NaN;
      return Number.isFinite(n) ? Math.max(200, Math.min(540, n)) : 300;
    } catch {
      return 300;
    }
  });
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);

  const categories = useMemo(() => {
    const set = new Set<string>(["全部"]);
    for (const item of analysisCatalog) set.add(item.category);
    return Array.from(set);
  }, [analysisCatalog]);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return analysisCatalog.filter((it) => {
      if (category !== "全部" && it.category !== category) return false;
      if (!q) return true;
      return (
        it.id.toLowerCase().includes(q) ||
        it.title.toLowerCase().includes(q) ||
        it.engine.toLowerCase().includes(q)
      );
    });
  }, [analysisCatalog, category, search]);

  const startSidebarResize = (e: React.MouseEvent) => {
    e.preventDefault();
    const startX = e.clientX;
    const startW = sidebarWidth;
    let latest = startW;
    const onMove = (ev: MouseEvent) => {
      latest = Math.max(200, Math.min(540, startW + (ev.clientX - startX)));
      setSidebarWidth(latest);
    };
    const onUp = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      try {
        window.localStorage.setItem("molforge.analysisSidebarWidth", String(Math.round(latest)));
      } catch {
        // ignore storage errors
      }
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  };

  return sidebarCollapsed ? (
    <div
      className="w-9 shrink-0 border-r flex flex-col items-center py-2.5 gap-2"
      style={{ backgroundColor: "var(--bg-secondary)", borderColor: "var(--border-subtle)" }}
    >
      <button
        type="button"
        onClick={() => setSidebarCollapsed(false)}
        className="p-1.5 rounded-md hover:bg-[var(--bg-elevated)] cursor-pointer"
        style={{ color: "var(--accent-primary)" }}
        title="展开分析方法目录"
      >
        <PanelLeftOpen size={15} />
      </button>
    </div>
  ) : (
    <>
      <aside
        data-testid="analysis-sidebar"
        className="shrink-0 flex flex-col min-h-0 p-3 gap-2.5"
        style={{ width: sidebarWidth, backgroundColor: "var(--bg-secondary)" }}
      >
        <div className="flex items-center justify-between gap-1">
          <h2 className="text-[13px] font-semibold flex items-center gap-1.5 truncate">
            <FlaskConical size={14} style={{ color: "var(--accent-primary)" }} />
            <span className="truncate">分析方法目录 ({analysisCatalog.length})</span>
          </h2>
          <button
            type="button"
            onClick={() => setSidebarCollapsed(true)}
            className="p-1 rounded hover:bg-[var(--bg-elevated)] cursor-pointer shrink-0"
            style={{ color: "var(--text-muted)" }}
            title="收起目录面板"
          >
            <PanelLeftClose size={14} />
          </button>
        </div>

        <div className="relative">
          <Search size={12.5} className="absolute left-2.5 top-1/2 -translate-y-1/2" style={{ color: "var(--text-muted)" }} />
          <input
            type="text"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="过滤分析项 (WFN / ESP / OSC)..."
            className="studio-input pl-8 w-full"
          />
        </div>

        <select value={category} onChange={(e) => setCategory(e.target.value)} className="studio-input w-full">
          {categories.map((c) => (
            <option key={c} value={c}>
              专题：{c}
            </option>
          ))}
        </select>

        <div className="flex-1 studio-scroll space-y-1.5 pr-0.5">
          {filtered.map((item) => {
            const active = item.id === selectedId;
            const ready = item.state === "ready";
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => onSelectMethod(item.id)}
                className="w-full p-2.5 rounded-lg text-left transition-colors cursor-pointer space-y-1"
                style={{
                  backgroundColor: active ? "var(--accent-soft)" : "var(--bg-panel)",
                  border: `1px solid ${active ? "var(--accent-primary)" : "var(--border-subtle)"}`,
                }}
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="mono-num text-[11px] font-semibold" style={{ color: "var(--accent-primary)" }}>
                    {item.id}
                  </span>
                  <span
                    className="text-[10px] px-1.5 py-0.2 rounded"
                    style={{
                      backgroundColor: ready ? "var(--accent-soft)" : "var(--bg-secondary)",
                      color: ready ? "var(--accent-primary)" : "var(--text-muted)",
                    }}
                  >
                    {item.state}
                  </span>
                </div>
                <div className="text-[12px] font-medium leading-snug">{item.title}</div>
                <div className="text-[10.5px] truncate" style={{ color: "var(--text-muted)" }}>
                  {item.engine}
                </div>
              </button>
            );
          })}
        </div>
      </aside>
      <div
        role="separator"
        aria-orientation="vertical"
        onMouseDown={startSidebarResize}
        onDoubleClick={() => {
          setSidebarWidth(300);
          try {
            window.localStorage.setItem("molforge.analysisSidebarWidth", "300");
          } catch {
            // ignore
          }
        }}
        title="拖拽调整目录宽度，双击恢复 300px"
        className="w-1 shrink-0 cursor-col-resize hover:bg-[var(--accent-primary)] transition-colors"
        style={{ backgroundColor: "var(--border-subtle)" }}
      />
    </>
  );
};
