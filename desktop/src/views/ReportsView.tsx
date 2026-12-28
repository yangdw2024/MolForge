import React, { useEffect, useMemo, useState } from "react";
import { Database, Download, FileSpreadsheet, FileText, FolderDown, PackageCheck, RefreshCw, Save } from "lucide-react";
import { molApi } from "../services/api";
import { useStudioStore } from "../store/useStudioStore";
import type { SsotExportResultItem, XlsxExportStats } from "../types/studio";

export const ReportsView: React.FC = () => {
  const summary = useStudioStore((s) => s.summary);
  const tbResult = useStudioStore((s) => s.tbResult);
  const lastAnalysisResult = useStudioStore((s) => s.lastAnalysisResult);
  const saveProject = useStudioStore((s) => s.saveProject);
  const pushNotification = useStudioStore((s) => s.pushNotification);

  const [batchInputsText, setBatchInputsText] = useState("");
  const [referencePath, setReferencePath] = useState("");
  const [assetDir, setAssetDir] = useState("");
  const [outputDir, setOutputDir] = useState("");
  const [packageName, setPackageName] = useState("MolForge_Collaborator_Delivery");
  const [allowHalogenSwap, setAllowHalogenSwap] = useState(true);
  const [runningPack, setRunningPack] = useState(false);
  const [packResult, setPackResult] = useState<{
    zip_path: string;
    zip_verified: boolean;
    molecule_count: number;
    total_files: number;
    manifest_sha256: string;
  } | null>(null);

  // OSC SSOT Archive, Hand-Edited CDXML Reverse-Sync & OOXML Dedup Excel
  const [ssotOutDir, setSsotOutDir] = useState("");
  const [ssotRole, setSsotRole] = useState("acceptor");
  const [ssotSourceNote, setSsotSourceNote] = useState("MolForge Studio OscBold");
  const [ssotBusy, setSsotBusy] = useState(false);
  const [ssotResult, setSsotResult] = useState<SsotExportResultItem | null>(null);

  const [syncTargetPath, setSyncTargetPath] = useState("");
  const [syncRecursive, setSyncRecursive] = useState(true);
  const [syncAutoWatch, setSyncAutoWatch] = useState(false);
  const [syncLastAt, setSyncLastAt] = useState<string | null>(null);
  const [syncBusy, setSyncBusy] = useState(false);
  const [syncCount, setSyncCount] = useState<number | null>(null);

  useEffect(() => {
    if (!syncAutoWatch || !syncTargetPath.trim()) return;
    const timer = window.setInterval(() => {
      void molApi
        .reverseSyncCdxml(syncTargetPath.trim(), syncRecursive)
        .then((res) => {
          setSyncCount(res.count);
          setSyncLastAt(new Date().toLocaleTimeString("zh-CN", { hour12: false }));
        })
        .catch(() => {});
    }, 5000);
    return () => window.clearInterval(timer);
  }, [syncAutoWatch, syncTargetPath, syncRecursive]);

  const [xlsxSourceDir, setXlsxSourceDir] = useState("");
  const [xlsxOutPath, setXlsxOutPath] = useState("");
  const [xlsxBusy, setXlsxBusy] = useState(false);
  const [xlsxStats, setXlsxStats] = useState<XlsxExportStats | null>(null);

  const reportMarkdown = useMemo(() => {
    const lines = [
      `# MolForge Studio 科研工作报告`,
      ``,
      `- 生成时间：${new Date().toLocaleString("zh-CN")}`,
      `- 分子/工程名称：${summary?.name ?? "未加载"}`,
      `- 化学式：${summary?.formula ?? "—"}`,
      `- 分子量：${summary?.molecular_weight != null ? `${summary.molecular_weight} Da` : "—"}`,
      `- 原子数 / 化学键数：${summary?.num_atoms ?? 0} / ${summary?.num_bonds ?? 0}`,
      `- 净电荷 / 自旋态：${summary?.charge ?? 0} / ${summary?.spin_label ?? "—"}`,
      `- 几何形态 / 点群：${summary?.geometry_label ?? "—"} (${summary?.point_group ?? "—"})`,
      ``,
    ];

    if (tbResult && typeof tbResult.homo_ev === "number") {
      lines.push(
        `## Tight-Binding 前线分子轨道结果`,
        `- HOMO: ${tbResult.homo_ev.toFixed(4)} eV`,
        `- LUMO: ${tbResult.lumo_ev?.toFixed(4) ?? "—"} eV`,
        `- 能隙 Eg: ${tbResult.gap_ev?.toFixed(4) ?? "—"} eV`,
        ``
      );
    }

    if (lastAnalysisResult) {
      lines.push(
        `## 最新分析结果 (${lastAnalysisResult.analysis_id}: ${lastAnalysisResult.title})`,
        `- 执行状态：${lastAnalysisResult.status}`,
        `- 摘要：${lastAnalysisResult.summary}`,
        `\`\`\`json`,
        JSON.stringify(lastAnalysisResult.metrics, null, 2),
        `\`\`\``,
        ``
      );
    }
    return lines.join("\n");
  }, [summary, tbResult, lastAnalysisResult]);

  const handleExportStructure = async (fmt: "pdb" | "xyz" | "mol" | "gjf" | "rest" | "cdxml") => {
    try {
      const res = await molApi.exportFile(
        fmt,
        fmt === "cdxml" ? { style: "osc_bold", multipage: true } : undefined
      );
      if (window.molforgeDesktop) {
        const ext = res.filename.split(".").pop() || fmt;
        const dlg = await window.molforgeDesktop.dialogs.saveFile(res.filename, [
          { name: `${fmt.toUpperCase()} 文件`, extensions: [ext] },
        ]);
        if (dlg.cancelled || !dlg.filePath) return;
        await window.molforgeDesktop.files.writeTextAtomic(dlg.filePath, res.content);
        pushNotification("success", `已导出 ${res.filename}`, dlg.filePath);
      } else {
        const blob = new Blob([res.content], { type: "text/plain;charset=utf-8" });
        const a = document.createElement("a");
        a.href = URL.createObjectURL(blob);
        a.download = res.filename;
        a.click();
        URL.revokeObjectURL(a.href);
      }
    } catch (err) {
      pushNotification("error", `导出 ${fmt} 失败`, String(err));
    }
  };

  const handleExportMarkdown = async () => {
    const fname = `${(summary?.name || "molforge_report").replace(/\s+/g, "_")}.md`;
    if (window.molforgeDesktop) {
      const dlg = await window.molforgeDesktop.dialogs.saveFile(fname, [
        { name: "Markdown 报告 (*.md)", extensions: ["md"] },
      ]);
      if (dlg.cancelled || !dlg.filePath) return;
      await window.molforgeDesktop.files.writeTextAtomic(dlg.filePath, reportMarkdown);
      pushNotification("success", "已保存 Markdown 科研报告", dlg.filePath);
    } else {
      const blob = new Blob([reportMarkdown], { type: "text/markdown;charset=utf-8" });
      const a = document.createElement("a");
      a.href = URL.createObjectURL(blob);
      a.download = fname;
      a.click();
      URL.revokeObjectURL(a.href);
    }
  };

  const handleExportSsot = async () => {
    if (!ssotOutDir.trim()) {
      pushNotification("warning", "请填入 SSOT 建库根目录绝对路径", "将在该目录下自动创建单分子独立文件夹");
      return;
    }
    setSsotBusy(true);
    try {
      const res = await molApi.exportSsotBundle(ssotOutDir.trim(), ssotRole, ssotSourceNote.trim() || "MolForge Studio");
      setSsotResult(res.result);
      pushNotification("success", "SSOT 单分子档案包已导出", res.result.folder);
    } catch (err) {
      pushNotification("error", "SSOT 档案导出失败", String(err));
    } finally {
      setSsotBusy(false);
    }
  };

  const handleReverseSync = async () => {
    if (!syncTargetPath.trim()) {
      pushNotification("warning", "请填入手绘 .cdxml 文件或建库总目录绝对路径", "严格只读 .cdxml，仅反向更新 info.json 与 .mol");
      return;
    }
    setSyncBusy(true);
    try {
      const res = await molApi.reverseSyncCdxml(syncTargetPath.trim(), syncRecursive);
      setSyncCount(res.count);
      pushNotification(
        "success",
        `只读反向同步完成（共 ${res.count} 个分子）`,
        res.mode === "directory" ? `目录递归扫描模式 · 未覆写任何手绘 .cdxml` : res.result?.folder ?? ""
      );
    } catch (err) {
      pushNotification("error", "CDXML 反向同步失败", String(err));
    } finally {
      setSyncBusy(false);
    }
  };

  const handleExportOoxmlXlsx = async () => {
    setXlsxBusy(true);
    try {
      const res = await molApi.exportOoxmlXlsx({
        source_dir: xlsxSourceDir.trim() || undefined,
        out_path: xlsxOutPath.trim() || undefined,
        include_base64: !xlsxOutPath.trim(),
      });
      setXlsxStats(res.stats);
      if (res.out_path) {
        pushNotification(
          "success",
          `OOXML 去重插图 Excel 已导出 (${res.stats.rows} 行)`,
          `${res.out_path} · 媒体去重 ${res.stats.total_image_refs} -> ${res.stats.unique_media_files} 张 PNG`
        );
      } else if (res.base64) {
        const defaultName = `${(summary?.name || "MolForge_OSC_Dataset").replace(/\s+/g, "_")}_dedup.xlsx`;
        if (window.molforgeDesktop) {
          const dlg = await window.molforgeDesktop.dialogs.saveFile(defaultName, [
            { name: "Excel 工作簿 (*.xlsx)", extensions: ["xlsx"] },
          ]);
          if (!dlg.cancelled && dlg.filePath) {
            await window.molforgeDesktop.files.writeBase64Atomic(dlg.filePath, res.base64);
            pushNotification("success", "OOXML 去重 Excel 已保存", dlg.filePath);
          }
        } else {
          const raw = Uint8Array.from(atob(res.base64), (c) => c.charCodeAt(0));
          const blob = new Blob([raw], {
            type: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
          });
          const a = document.createElement("a");
          a.href = URL.createObjectURL(blob);
          a.download = defaultName;
          a.click();
          URL.revokeObjectURL(a.href);
        }
      }
    } catch (err) {
      pushNotification("error", "导出 OOXML 去重 Excel 失败", String(err));
    } finally {
      setXlsxBusy(false);
    }
  };

  return (
    <div data-testid="view-reports" className="h-full studio-scroll p-5 space-y-4">
      <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
        <section className="studio-surface p-4 space-y-3">
          <h2 className="text-[13.5px] font-semibold flex items-center gap-2">
            <Save size={15} style={{ color: "var(--accent-primary)" }} />
            <span>原生 .mforge 工程归档（与原版 PyQt6 100% 互通）</span>
          </h2>
          <p className="text-[12px]" style={{ color: "var(--text-secondary)" }}>
            采用 `.mforge` v1.1 ZIP 规范（含拓扑稳定 ID、2D/3D 坐标帧、SHA-256 校验与原子落盘）。
          </p>
          <div className="flex flex-wrap gap-2">
            <button type="button" onClick={() => void saveProject(false)} className="studio-btn studio-btn-primary">
              <Save size={13} />
              <span>保存当前工程 (Ctrl+S)</span>
            </button>
            <button type="button" onClick={() => void saveProject(true)} className="studio-btn">
              <FolderDown size={13} />
              <span>另存为新工程 (.mforge)...</span>
            </button>
          </div>
        </section>

        <section className="studio-surface p-4 space-y-3">
          <h2 className="text-[13.5px] font-semibold flex items-center gap-2">
            <Download size={15} style={{ color: "var(--accent-primary)" }} />
            <span>结构、ChemDraw (.cdxml) 与量化软件输入导出</span>
          </h2>
          <p className="text-[12px]" style={{ color: "var(--text-secondary)" }}>
            由 MolForge 真实坐标写出器生成标准结构、OscBold 出版级多页 `.cdxml` 与高精度计算输入文件。
          </p>
          <div className="flex flex-wrap gap-2">
            {(
              [
                { id: "cdxml", label: "导出 CDXML (OscBold)" },
                { id: "pdb", label: "导出 PDB" },
                { id: "xyz", label: "导出 XYZ" },
                { id: "mol", label: "导出 MOL V2000" },
                { id: "gjf", label: "Gaussian .gjf" },
                { id: "rest", label: "REST ctrl.in" },
              ] as const
            ).map((btn) => (
              <button key={btn.id} type="button" onClick={() => void handleExportStructure(btn.id)} className="studio-btn">
                {btn.label}
              </button>
            ))}
          </div>
        </section>
      </div>

      {/* OSC Blueprint Phase 4: SSOT Bundle, Read-Only CDXML Reverse-Sync & OOXML Deduplicated Excel */}
      <section className="studio-surface p-4 space-y-3.5">
        <div className="flex items-center justify-between flex-wrap gap-2">
          <h2 className="text-[13.5px] font-semibold flex items-center gap-2">
            <Database size={15} style={{ color: "var(--accent-primary)" }} />
            <span>OSC 建库交付套件：SSOT 单分子档案 · 手绘 CDXML 反向同步 · OOXML 共享媒体去重 Excel</span>
          </h2>
          <span className="text-[11px] mono-num" style={{ color: "var(--text-muted)" }}>
            默认样式：OscBold (14.40 pt / 1.35 / 2.50) · 反向同步绝不覆写手绘 .cdxml
          </span>
        </div>

        <div className="grid grid-cols-1 lg:grid-cols-3 gap-3 text-[12px]">
          {/* 1. SSOT Export */}
          <div
            className="p-3 rounded-xl border space-y-2"
            style={{ backgroundColor: "var(--bg-primary)", borderColor: "var(--border-subtle)" }}
          >
            <div className="font-semibold text-[12px]">① 导出当前分子 SSOT 标准档案夹</div>
            <input
              type="text"
              value={ssotOutDir}
              onChange={(e) => setSsotOutDir(e.target.value)}
              placeholder="SSOT 建库根目录绝对路径..."
              className="studio-input w-full mono-num"
            />
            <div className="grid grid-cols-2 gap-2">
              <select
                value={ssotRole}
                onChange={(e) => setSsotRole(e.target.value)}
                className="studio-input w-full"
              >
                <option value="donor">donor (给体)</option>
                <option value="acceptor">acceptor (受体)</option>
                <option value="guest">guest (第三组分)</option>
                <option value="monomer">monomer (单体)</option>
              </select>
              <input
                type="text"
                value={ssotSourceNote}
                onChange={(e) => setSsotSourceNote(e.target.value)}
                placeholder="来源备注 / DOI"
                className="studio-input w-full mono-num"
              />
            </div>
            <button
              type="button"
              disabled={ssotBusy}
              onClick={() => void handleExportSsot()}
              className="studio-btn studio-btn-primary w-full justify-center"
            >
              <FolderDown size={13} />
              <span>{ssotBusy ? "正在导出..." : "写出 info.json + .cdxml + .mol"}</span>
            </button>
            {ssotResult && (
              <div className="text-[11px] mono-num" style={{ color: "#10B981" }}>
                已落盘：{ssotResult.folder} ({ssotResult.files.length} 文件 · Lint: {ssotResult.info.lint_ok ? "PASS" : "WARN"})
              </div>
            )}
          </div>

          {/* 2. Read-Only CDXML Reverse-Sync */}
          <div
            className="p-3 rounded-xl border space-y-2"
            style={{ backgroundColor: "var(--bg-primary)", borderColor: "var(--border-subtle)" }}
          >
            <div className="font-semibold text-[12px]">② 手绘 .cdxml 只读反向同步（单文件 / 总目录）</div>
            <input
              type="text"
              value={syncTargetPath}
              onChange={(e) => setSyncTargetPath(e.target.value)}
              placeholder="手改 .cdxml 路径或建库总目录绝对路径..."
              className="studio-input w-full mono-num"
            />
            <div className="flex items-center justify-between gap-2 h-8 text-[11.5px]">
              <label className="flex items-center gap-1.5 cursor-pointer">
                <input
                  type="checkbox"
                  checked={syncRecursive}
                  onChange={(e) => setSyncRecursive(e.target.checked)}
                />
                <span>递归扫描子目录</span>
              </label>
              <label className="flex items-center gap-1.5 cursor-pointer" title="每 5 秒只读检查并自动刷新 info.json / .mol（绝不覆写 .cdxml）">
                <input
                  type="checkbox"
                  checked={syncAutoWatch}
                  onChange={(e) => setSyncAutoWatch(e.target.checked)}
                />
                <span style={{ color: syncAutoWatch ? "#10B981" : undefined }}>
                  {syncAutoWatch ? "自动监听中 (5s)" : "后台监听"}
                </span>
              </label>
            </div>
            <button
              type="button"
              disabled={syncBusy}
              onClick={() => void handleReverseSync()}
              className="studio-btn w-full justify-center"
            >
              <RefreshCw size={13} />
              <span>{syncBusy ? "扫描同步中..." : "只读扫描并更新派生 info.json / .mol"}</span>
            </button>
            {syncCount !== null && (
              <div className="text-[11px] mono-num" style={{ color: "#10B981" }}>
                已同步 {syncCount} 个分子档案{syncLastAt ? ` · ${syncLastAt}` : ""}（原始 .cdxml 字节 0 改动）
              </div>
            )}
          </div>

          {/* 3. OOXML Deduplicated Media Excel */}
          <div
            className="p-3 rounded-xl border space-y-2"
            style={{ backgroundColor: "var(--bg-primary)", borderColor: "var(--border-subtle)" }}
          >
            <div className="font-semibold text-[12px]">③ OOXML 共享媒体去重插图 Excel (.xlsx)</div>
            <input
              type="text"
              value={xlsxSourceDir}
              onChange={(e) => setXlsxSourceDir(e.target.value)}
              placeholder="SSOT 源目录（留空则导出当前画布分子）..."
              className="studio-input w-full mono-num"
            />
            <input
              type="text"
              value={xlsxOutPath}
              onChange={(e) => setXlsxOutPath(e.target.value)}
              placeholder="输出 .xlsx 绝对路径（留空则弹出另存为）..."
              className="studio-input w-full mono-num"
            />
            <button
              type="button"
              disabled={xlsxBusy}
              onClick={() => void handleExportOoxmlXlsx()}
              className="studio-btn studio-btn-primary w-full justify-center"
            >
              <FileSpreadsheet size={13} />
              <span>{xlsxBusy ? "编译 OOXML 中..." : "导出 SHA-256 媒体去重 .xlsx"}</span>
            </button>
            {xlsxStats && (
              <div className="text-[11px] mono-num" style={{ color: "#10B981" }}>
                共 {xlsxStats.rows} 行 · 图片引用 {xlsxStats.total_image_refs} 处 → 去重后仅 {xlsxStats.unique_media_files} 张 PNG ({(xlsxStats.zip_bytes / 1024).toFixed(1)} KB)
              </div>
            )}
          </div>
        </div>
      </section>

      <section className="studio-surface p-4 space-y-3">
        <div className="flex items-center justify-between">
          <h2 className="text-[13.5px] font-semibold flex items-center gap-2">
            <FileText size={15} style={{ color: "var(--accent-primary)" }} />
            <span>汇总科研分析报告预览 (Markdown)</span>
          </h2>
          <button type="button" onClick={() => void handleExportMarkdown()} className="studio-btn studio-btn-primary">
            <Download size={13} />
            <span>导出 Markdown 报告</span>
          </button>
        </div>

        <pre
          className="p-4 rounded-lg mono-num text-[12px] whitespace-pre-wrap"
          style={{ backgroundColor: "var(--bg-primary)", border: "1px solid var(--border-subtle)", userSelect: "text" }}
        >
          {reportMarkdown}
        </pre>
      </section>

      <section className="studio-surface p-4 space-y-3">
        <div className="flex items-center justify-between flex-wrap gap-2">
          <h2 className="text-[13.5px] font-semibold flex items-center gap-2">
            <PackageCheck size={15} style={{ color: "var(--accent-primary)" }} />
            <span>批量 MCS 对齐与一键合作者交付打包器（模块 1B + 模块 4）</span>
          </h2>
          <button
            type="button"
            disabled={runningPack}
            onClick={async () => {
              const paths = batchInputsText
                .split(/\r?\n/)
                .map((s) => s.trim())
                .filter(Boolean);
              if (paths.length === 0) {
                pushNotification("warning", "请至少填入一个结构文件路径", "支持 .xyz / .pdb / .mol / .sdf / .gjf / .fchk，每行一个");
                return;
              }
              setRunningPack(true);
              try {
                const res = await molApi.buildDeliveryPackage({
                  input_paths: paths,
                  output_dir: outputDir.trim(),
                  package_name: packageName.trim() || "MolForge_Collaborator_Delivery",
                  reference_path: referencePath.trim() || undefined,
                  asset_dir: assetDir.trim() || undefined,
                  allow_halogen_swap: allowHalogenSwap,
                });
                setPackResult(res);
                pushNotification("success", "合作者交付压缩包生成并校验通过", res.zip_path);
              } catch (err) {
                pushNotification("error", "生成交付包失败", String(err));
              } finally {
                setRunningPack(false);
              }
            }}
            className="studio-btn studio-btn-primary"
          >
            <PackageCheck size={13} />
            <span>{runningPack ? "打包并校验中..." : "一键生成合作者交付包 (.zip + .xlsx)"}</span>
          </button>
        </div>

        <p className="text-[12px]" style={{ color: "var(--text-secondary)" }}>
          自动按 `LMO/ · 平面性/ · 二面角/ · 偶极矩/ · 静电势/ · origin_datas/` 平铺归类，输出保留双精度原始值的单次取整 `.xlsx` 总表、《看图与分析说明》及 CRC 校验 UTF-8 `.zip`。
        </p>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-3 text-[12px]">
          <label className="space-y-1 md:col-span-2">
            <span style={{ color: "var(--text-muted)" }}>批量分子路径（每行一个，支持 .xyz / .pdb / .mol / .gjf / .fchk）</span>
            <textarea
              rows={3}
              value={batchInputsText}
              onChange={(e) => setBatchInputsText(e.target.value)}
              placeholder={"path/to/A1.fchk\npath/to/A2.fchk"}
              className="studio-input w-full !h-auto py-1.5 mono-num"
            />
          </label>
          <label className="space-y-1">
            <span style={{ color: "var(--text-muted)" }}>MCS 刚体对齐基准分子（可选，不填则各自 Core-First 定向）</span>
            <input
              type="text"
              value={referencePath}
              onChange={(e) => setReferencePath(e.target.value)}
              placeholder="基准分子 .fchk / .xyz / .gjf 路径"
              className="studio-input w-full mono-num"
            />
          </label>
          <label className="space-y-1">
            <span style={{ color: "var(--text-muted)" }}>已有图件目录（可选，自动匹配 *_HOMO.png / *_esp.png 等）</span>
            <input
              type="text"
              value={assetDir}
              onChange={(e) => setAssetDir(e.target.value)}
              placeholder="图件目录路径"
              className="studio-input w-full mono-num"
            />
          </label>
          <label className="space-y-1">
            <span style={{ color: "var(--text-muted)" }}>输出目录</span>
            <input
              type="text"
              value={outputDir}
              onChange={(e) => setOutputDir(e.target.value)}
              placeholder="输出压缩包所在目录"
              className="studio-input w-full mono-num"
            />
          </label>
          <div className="grid grid-cols-2 gap-2 items-end">
            <label className="space-y-1">
              <span style={{ color: "var(--text-muted)" }}>交付包名称</span>
              <input
                type="text"
                value={packageName}
                onChange={(e) => setPackageName(e.target.value)}
                className="studio-input w-full mono-num"
              />
            </label>
            <label className="flex items-center gap-1.5 h-8 text-[12px]">
              <input
                type="checkbox"
                checked={allowHalogenSwap}
                onChange={(e) => setAllowHalogenSwap(e.target.checked)}
              />
              <span>MCS 允许 F/Cl/Br 卤素互换</span>
            </label>
          </div>
        </div>

        {packResult && (
          <div
            className="p-3 rounded-lg text-[12px] mono-num space-y-1"
            style={{ backgroundColor: "var(--bg-primary)", border: "1px solid var(--border-subtle)" }}
          >
            <div>
              归档路径：<span style={{ color: "var(--accent-primary)" }}>{packResult.zip_path}</span>
            </div>
            <div>
              CRC 校验：{packResult.zip_verified ? "PASSED" : "FAILED"} · 分子数：{packResult.molecule_count} · 打包文件数：{packResult.total_files}
            </div>
            <div>MANIFEST SHA-256：{packResult.manifest_sha256}</div>
          </div>
        )}
      </section>
    </div>
  );
};
