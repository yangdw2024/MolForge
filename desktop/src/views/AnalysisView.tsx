import React, { useMemo, useState } from "react";
import {
  FileCode2,
  FileSpreadsheet,
  Play,
  Upload,
} from "lucide-react";
import { molApi } from "../services/api";
import { useStudioStore } from "../store/useStudioStore";
import { EnergyLadderChart } from "../components/charts/EnergyLadderChart";
import { AnalysisPlotChart } from "../components/charts/AnalysisPlotChart";
import { AnalysisCatalogSidebar } from "../components/analysis/AnalysisCatalogSidebar";
import { EngineWorkbenchPanel } from "../components/analysis/EngineWorkbenchPanel";
import { ReorgEnergyCard } from "../components/analysis/ReorgEnergyCard";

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

  const [selectedId, setSelectedId] = useState<string>("CORE-01");
  const [qcPreview, setQcPreview] = useState<{ kind: string; content: string } | null>(null);

  const [capExpanded, setCapExpanded] = useState(false);

  const selectedItem = useMemo(
    () => analysisCatalog.find((x) => x.id === selectedId) ?? analysisCatalog[0] ?? null,
    [analysisCatalog, selectedId]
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

  return (
    <div data-testid="view-analysis" className="h-full flex min-h-0 relative">
      {/* Left: Resizable & Collapsible CapabilityResolver Catalog */}
      <AnalysisCatalogSidebar
        analysisCatalog={analysisCatalog}
        selectedId={selectedId}
        onSelectMethod={setSelectedId}
      />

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
        <ReorgEnergyCard pushNotification={pushNotification} />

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
