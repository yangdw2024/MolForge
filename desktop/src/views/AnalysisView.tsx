import React, { useMemo, useState } from "react";
import {
  FileCode2,
  FileSpreadsheet,
  FlaskConical,
  PanelLeftClose,
  PanelLeftOpen,
  Play,
  Search,
  Upload,
} from "lucide-react";
import { molApi } from "../services/api";
import { useStudioStore } from "../store/useStudioStore";
import { EnergyLadderChart } from "../components/charts/EnergyLadderChart";
import { AnalysisPlotChart } from "../components/charts/AnalysisPlotChart";
import { EngineWorkbenchPanel } from "../components/analysis/EngineWorkbenchPanel";

export const AnalysisView: React.FC = () => {
  const summary = useStudioStore((s) => s.summary);
  const analysisCatalog = useStudioStore((s) => s.analysisCatalog);
  const enginesStatus = useStudioStore((s) => s.enginesStatus);
  const calchemBasisSets = useStudioStore((s) => s.calchemBasisSets);
  const calchemResult = useStudioStore((s) => s.calchemResult);
  const multiwfnResult = useStudioStore((s) => s.multiwfnResult);
  const gromacsResult = useStudioStore((s) => s.gromacsResult);
  const lastAnalysisResult = useStudioStore((s) => s.lastAnalysisResult);
  const tbResult = useStudioStore((s) => s.tbResult);
  const qcParsed = useStudioStore((s) => s.qcParsed);
  const runAndRecordAnalysis = useStudioStore((s) => s.runAndRecordAnalysis);
  const runTightBinding = useStudioStore((s) => s.runTightBinding);
  const submitBackgroundJob = useStudioStore((s) => s.submitBackgroundJob);
  const refreshScene = useStudioStore((s) => s.refreshScene);
  const setRoute = useStudioStore((s) => s.setRoute);
  const pushNotification = useStudioStore((s) => s.pushNotification);
  const recentAnalyses = useStudioStore((s) => s.recentAnalyses);

  const [category, setCategory] = useState("全部");
  const [search, setSearch] = useState("");
  const [selectedId, setSelectedId] = useState<string>("CORE-01");
  const [qcPreview, setQcPreview] = useState<{ kind: string; content: string } | null>(null);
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

  const [capExpanded, setCapExpanded] = useState(false);

  const [reorgOpen, setReorgOpen] = useState(false);
  const [reorgCarrier, setReorgCarrier] = useState<"hole" | "electron">("hole");
  const [eNN, setENN] = useState("");
  const [eNI, setENI] = useState("");
  const [eII, setEII] = useState("");
  const [eIN, setEIN] = useState("");
  const [reorgRes, setReorgRes] = useState<{
    lambda1_ev: number;
    lambda2_ev: number;
    lambda_total_ev: number;
    lambda_total_mev: number;
    lambda_total_kcal: number;
  } | null>(null);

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

  const selectedItem = useMemo(
    () => analysisCatalog.find((x) => x.id === selectedId) ?? filtered[0] ?? null,
    [analysisCatalog, selectedId, filtered]
  );

  const handleLoadQcFile = async () => {
    if (!window.molforgeDesktop) {
      pushNotification("info", "请在桌面端打开本地 .fchk 或 .log 文件");
      return;
    }
    const dlg = await window.molforgeDesktop.dialogs.openQcLogFile();
    if (dlg.cancelled || !dlg.filePath) return;
    try {
      const parsed = await molApi.parseQcLog(dlg.filePath);
      useStudioStore.setState({ qcParsed: parsed });
      pushNotification("success", `已解析 ${parsed.kind.toUpperCase()} 前线轨道`, `HOMO=${parsed.homo_ev} eV · Eg=${parsed.gap_ev} eV`);
    } catch (err) {
      pushNotification("error", "量化日志解析失败", String(err));
    }
  };

  const handleExportQc = async (kind: "gaussian" | "rest" | "orca" | "xtb") => {
    try {
      const res = await molApi.exportQcInput(kind);
      setQcPreview({ kind: res.engine, content: res.content });
    } catch (err) {
      pushNotification("error", "生成量化输入失败", String(err));
    }
  };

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

  return (
    <div data-testid="view-analysis" className="h-full flex min-h-0 relative">
      {/* Left: Resizable & Collapsible CapabilityResolver Catalog */}
      {sidebarCollapsed ? (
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
            const active = item.id === selectedItem?.id;
            const ready = item.state === "ready";
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => setSelectedId(item.id)}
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
      )}

      {/* Center: Charts, Actions & Results */}
      <div className="flex-1 min-w-0 studio-scroll p-4 space-y-4">
        {/* Single-line collapsible CapabilityNotice bar */}
        {enginesStatus.length > 0 && (
          <div className="studio-inset px-3 py-1.5 text-[11.5px]">
            <button
              type="button"
              onClick={() => setCapExpanded((v) => !v)}
              className="w-full flex items-center justify-between gap-2 cursor-pointer text-left"
              style={{ color: "var(--text-secondary)" }}
            >
              <span className="truncate">
                引擎能力状态：{" "}
                <strong style={{ color: "var(--accent-primary)" }}>
                  {enginesStatus.filter((e) => e.available).length} / {enginesStatus.length}
                </strong>{" "}
                就绪（点击{capExpanded ? "折叠" : "展开"}详情与缺失提示）
              </span>
              <span className="mono-num text-[10.5px] shrink-0" style={{ color: "var(--text-muted)" }}>
                {capExpanded ? "▲ 收起" : "▼ 详情"}
              </span>
            </button>
            {capExpanded && (
              <div className="mt-2 pt-2 border-t grid grid-cols-[repeat(auto-fit,minmax(200px,1fr))] gap-1.5" style={{ borderColor: "var(--border-subtle)" }}>
                {enginesStatus.map((eng) => (
                  <div key={eng.id} className="flex items-center justify-between gap-2 text-[11px] px-2 py-1 rounded" style={{ backgroundColor: "var(--bg-primary)" }}>
                    <span className="truncate font-medium">{eng.name}</span>
                    <span
                      className="mono-num text-[10px] px-1.5 py-0.5 rounded shrink-0"
                      style={{
                        backgroundColor: eng.available ? "var(--accent-soft)" : "var(--bg-secondary)",
                        color: eng.available ? "var(--accent-primary)" : "var(--text-muted)",
                      }}
                    >
                      {eng.available ? "就绪" : "未探测到"}
                    </span>
                  </div>
                ))}
              </div>
            )}
          </div>
        )}

        {/* Top Action Ribbon */}
        <div className="studio-surface p-3 flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              data-testid="run-tb-btn"
              onClick={() => void runTightBinding()}
              className="studio-btn studio-btn-primary"
            >
              <Play size={13} />
              <span>Tight-Binding 前线轨道实算</span>
            </button>

            {selectedItem && (
              <>
                <button
                  type="button"
                  data-testid="run-selected-analysis-btn"
                  onClick={() => void runAndRecordAnalysis(selectedItem.id)}
                  className="studio-btn"
                >
                  <Play size={13} style={{ color: "var(--accent-primary)" }} />
                  <span>执行 {selectedItem.id}</span>
                </button>
                <button
                  type="button"
                  onClick={() =>
                    void submitBackgroundJob("analysis", `${selectedItem.id} · ${selectedItem.title}`, {
                      analysis_id: selectedItem.id,
                    })
                  }
                  className="studio-btn"
                >
                  <span>加入后台任务</span>
                </button>
              </>
            )}
            <button
              type="button"
              data-testid="run-mpp-btn"
              onClick={() => void runAndRecordAnalysis("PROP-MPP")}
              className="studio-btn"
            >
              <Play size={12.5} style={{ color: "var(--accent-primary)" }} />
              <span>MPP 平面性</span>
            </button>
            <button
              type="button"
              data-testid="run-torsion-btn"
              onClick={() => void runAndRecordAnalysis("PROP-TORSION")}
              className="studio-btn"
            >
              <Play size={12.5} style={{ color: "var(--accent-primary)" }} />
              <span>TORSION 二面角</span>
            </button>
            <button
              type="button"
              data-testid="run-rdf-btn"
              onClick={() => void runAndRecordAnalysis("MD-RDF")}
              className="studio-btn"
            >
              <Play size={12.5} style={{ color: "var(--accent-primary)" }} />
              <span>RDF 径向分布</span>
            </button>
          </div>

          <div className="flex items-center gap-1.5">
            <button type="button" onClick={() => void handleLoadQcFile()} className="studio-btn">
              <Upload size={12.5} />
              <span>读取 .fchk / .log</span>
            </button>
            <button type="button" onClick={() => void handleExportQc("gaussian")} className="studio-btn">
              <FileCode2 size={12.5} />
              <span>生成 .gjf</span>
            </button>
            <button type="button" onClick={() => void handleExportQc("rest")} className="studio-btn">
              <FileCode2 size={12.5} />
              <span>生成 REST ctrl.in</span>
            </button>
            <button type="button" onClick={() => void handleExportQc("orca")} className="studio-btn">
              <FileCode2 size={12.5} />
              <span>生成 ORCA .inp</span>
            </button>
            <button type="button" onClick={() => void handleExportQc("xtb")} className="studio-btn">
              <FileCode2 size={12.5} />
              <span>生成 xtb .xyz</span>
            </button>
          </div>
        </div>

        {/* Selected Analysis Detail Banner */}
        {selectedItem && (
          <div className="studio-surface p-3 flex flex-wrap items-center justify-between gap-2 text-[12px]">
            <div>
              <span className="mono-num font-semibold" style={{ color: "var(--accent-primary)" }}>
                {selectedItem.id}
              </span>{" "}
              <span className="font-semibold">{selectedItem.title}</span>
              <span className="ml-2 text-[11px]" style={{ color: "var(--text-secondary)" }}>
                依赖引擎：{selectedItem.engine}
              </span>
            </div>
            <div className="text-[11.5px]" style={{ color: "var(--text-secondary)" }}>
              {selectedItem.note}
            </div>
          </div>
        )}

        <EngineWorkbenchPanel
          enginesStatus={enginesStatus}
          calchemBasisSets={calchemBasisSets}
          calchemResult={calchemResult}
          multiwfnResult={multiwfnResult}
          gromacsResult={gromacsResult}
          summaryName={summary?.name || ""}
          onCalchemResult={(result) => useStudioStore.setState({ calchemResult: result })}
          onMultiwfnResult={(result, analysis) =>
            useStudioStore.setState({ multiwfnResult: result, lastAnalysisResult: analysis })
          }
          onGromacsResult={(result) => useStudioStore.setState({ gromacsResult: result })}
          refreshScene={refreshScene}
          submitBackgroundJob={submitBackgroundJob}
          setRoute={setRoute}
          pushNotification={(level, title, detail) => pushNotification(level, title, detail)}
        />
        {/* OSC Energy Ladder */}
        <EnergyLadderChart
          tbResult={tbResult}
          qcParsed={qcParsed}
          activeName={summary?.name || "当前分子"}
        />

        {/* CapabilityResolver Plot */}
        <AnalysisPlotChart result={lastAnalysisResult} />

        {/* Structured Metrics Table */}
        {(lastAnalysisResult?.metrics || tbResult?.transitions) && (
          <div className="studio-surface p-3 space-y-2">
            <div className="flex items-center gap-1.5 text-[12.5px] font-semibold">
              <FileSpreadsheet size={14} style={{ color: "var(--accent-primary)" }} />
              <span>结构化量化与分析数据表</span>
            </div>
            <div className="grid grid-cols-2 md:grid-cols-4 gap-2">
              {tbResult && typeof tbResult.homo_ev === "number" && (
                <>
                  <div className="studio-inset p-2">
                    <div className="text-[10.5px]" style={{ color: "var(--text-muted)" }}>TB HOMO</div>
                    <div className="mono-num text-[13px] font-semibold">{tbResult.homo_ev.toFixed(3)} eV</div>
                  </div>
                  <div className="studio-inset p-2">
                    <div className="text-[10.5px]" style={{ color: "var(--text-muted)" }}>TB LUMO</div>
                    <div className="mono-num text-[13px] font-semibold">{tbResult.lumo_ev?.toFixed(3)} eV</div>
                  </div>
                  <div className="studio-inset p-2">
                    <div className="text-[10.5px]" style={{ color: "var(--text-muted)" }}>光学/带隙 Eg</div>
                    <div className="mono-num text-[13px] font-semibold">{tbResult.gap_ev?.toFixed(3)} eV</div>
                  </div>
                </>
              )}
              {lastAnalysisResult &&
                Object.entries(lastAnalysisResult.metrics).map(([k, v]) => (
                  <div key={k} className="studio-inset p-2">
                    <div className="text-[10.5px] truncate" style={{ color: "var(--text-muted)" }}>{k}</div>
                    <div className="mono-num text-[12.5px] font-semibold truncate" title={String(v)}>
                      {typeof v === "object" ? JSON.stringify(v) : String(v)}
                    </div>
                  </div>
                ))}
            </div>
          </div>
        )}

        {/* OSC Reorganization Energy (4-point) Calculator */}
        <section className="studio-surface p-3 space-y-2.5 text-[12px]">
          <div className="flex items-center justify-between">
            <span className="font-semibold">OSC 四点法载流子重组能计算器 (λ = λ₁ + λ₂)</span>
            <button
              type="button"
              onClick={() => setReorgOpen((v) => !v)}
              className="studio-btn !h-7 text-[11px]"
            >
              {reorgOpen ? "收起" : "展开四点法计算"}
            </button>
          </div>
          {reorgOpen && (
            <div className="space-y-2.5 pt-1 border-t" style={{ borderColor: "var(--border-subtle)" }}>
              <div className="grid grid-cols-2 md:grid-cols-5 gap-2">
                <select
                  value={reorgCarrier}
                  onChange={(e) => setReorgCarrier(e.target.value as "hole" | "electron")}
                  className="studio-input !h-7"
                >
                  <option value="hole">空穴重组能 (λh)</option>
                  <option value="electron">电子重组能 (λe)</option>
                </select>
                <input value={eNN} onChange={(e) => setENN(e.target.value)} placeholder="E(N@N) Hartree" className="studio-input !h-7 mono-num" />
                <input value={eNI} onChange={(e) => setENI(e.target.value)} placeholder="E(N@I) Hartree" className="studio-input !h-7 mono-num" />
                <input value={eII} onChange={(e) => setEII(e.target.value)} placeholder="E(I@I) Hartree" className="studio-input !h-7 mono-num" />
                <input value={eIN} onChange={(e) => setEIN(e.target.value)} placeholder="E(I@N) Hartree" className="studio-input !h-7 mono-num" />
              </div>
              <div className="flex flex-wrap items-center gap-3">
                <button
                  type="button"
                  className="studio-btn studio-btn-primary !h-7"
                  onClick={async () => {
                    const nums = [Number(eNN), Number(eNI), Number(eII), Number(eIN)];
                    if (nums.some((x) => !Number.isFinite(x) || x === 0)) {
                      pushNotification("error", "请输入 4 个有效 Hartree 能量值");
                      return;
                    }
                    try {
                      const res = await molApi.computeReorganizationEnergy({
                        carrier: reorgCarrier,
                        e_n_n: nums[0],
                        e_n_i: nums[1],
                        e_i_i: nums[2],
                        e_i_n: nums[3],
                      });
                      setReorgRes(res);
                      pushNotification("success", "重组能计算完成", `λtot = ${res.lambda_total_mev.toFixed(1)} meV`);
                    } catch (err) {
                      pushNotification("error", "重组能计算失败", String(err));
                    }
                  }}
                >
                  <Play size={12} />
                  <span>计算 λ₁ / λ₂ / λtot</span>
                </button>
                {reorgRes && (
                  <div className="mono-num text-[11.5px]" style={{ color: "var(--accent-primary)" }}>
                    λ₁ = {reorgRes.lambda1_ev.toFixed(4)} eV · λ₂ = {reorgRes.lambda2_ev.toFixed(4)} eV · λtot ={" "}
                    {reorgRes.lambda_total_ev.toFixed(4)} eV ({reorgRes.lambda_total_mev.toFixed(1)} meV /{" "}
                    {reorgRes.lambda_total_kcal.toFixed(2)} kcal/mol)
                  </div>
                )}
              </div>
            </div>
          )}
        </section>

        {/* QC Input File Preview */}
        {qcPreview && (
          <div className="studio-surface p-3 space-y-2">
            <div className="flex items-center justify-between">
              <span className="text-[12.5px] font-semibold">
                生成的{" "}
                {qcPreview.kind === "rest"
                  ? "复旦 REST ctrl.in"
                  : qcPreview.kind === "orca"
                  ? "ORCA .inp"
                  : qcPreview.kind === "xtb"
                  ? "GFN2-xTB .xyz"
                  : "Gaussian .gjf"}{" "}
                计算脚本预览
              </span>
              <button
                type="button"
                className="studio-btn !h-7"
                onClick={() => {
                  void navigator.clipboard.writeText(qcPreview.content);
                  pushNotification("success", "已复制计算输入脚本至剪贴板");
                }}
              >
                复制内容
              </button>
            </div>
            <pre
              className="p-3 rounded-lg text-[11.5px] mono-num max-h-[220px] studio-scroll"
              style={{ backgroundColor: "var(--bg-primary)", border: "1px solid var(--border-subtle)", userSelect: "text" }}
            >
              {qcPreview.content}
            </pre>
          </div>
        )}

        {/* Session Run History */}
        {recentAnalyses.length > 0 && (
          <div className="studio-surface p-3 space-y-1.5">
            <div className="text-[12px] font-semibold">本次会话分析记录</div>
            <div className="space-y-1">
              {recentAnalyses.slice(0, 6).map((r, idx) => (
                <div key={idx} className="flex items-center justify-between text-[11.5px] py-1 border-b last:border-b-0" style={{ borderColor: "var(--border-subtle)" }}>
                  <span>
                    <span className="mono-num font-semibold" style={{ color: "var(--accent-primary)" }}>{r.analysisId}</span>{" "}
                    {r.title} ({r.moleculeName})
                  </span>
                  <span className="mono-num text-[11px]" style={{ color: "var(--text-muted)" }}>{r.status} · {r.timestamp}</span>
                </div>
              ))}
            </div>
          </div>
        )}
      </div>
    </div>
  );
};
