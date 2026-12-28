import React, { useMemo, useRef, useState } from "react";
import { AlertTriangle, CheckCircle2, Database, FileUp, ShieldAlert, XCircle } from "lucide-react";
import { molApi } from "../../../services/api";
import type { OpvBatchIngestReport } from "../../../types/studio";

interface BatchIngestPanelProps {
  onError: (msg: string | null) => void;
}

const SAMPLE_JSONL = [
  JSON.stringify({
    schema: "opv.molecule.v1",
    source: { doi: "10.1016/j.joule.2019.01.004", title: "Y6 benchmark", extraction_method: "ocsr_pdf_figure", confidence: 0.96 },
    molecule: { name: "Y6", role: "acceptor", smiles: "CCCCCCCCCCCc1sc2c(c1)c1c(s2)c2sc(CC)cc2n1CC", polymer_class: "small_molecule", charge: 0, multiplicity: 1 },
    device_metrics: { blend_partner: "PM6", pce_pct: 15.7 },
  }),
  JSON.stringify({
    schema: "opv.molecule.v1",
    source: { doi: "10.1002/adma.202003021", title: "PM6 polymer unit missing n=1", extraction_method: "ocsr_pdf_figure", confidence: 0.91 },
    molecule: { name: "PM6_draft", role: "donor", smiles: "*c1ccsc1*", polymer_class: "alternating_copolymer", charge: 0, multiplicity: 1 },
    device_metrics: { blend_partner: "Y6", pce_pct: 18.2 },
  }),
  JSON.stringify({
    schema: "opv.molecule.v1",
    source: { doi: "10.1039/example", title: "Low-conf crop", extraction_method: "ocsr_pdf_figure", confidence: 0.65 },
    molecule: { name: "NFA_lowconf", role: "acceptor", smiles: "c1ccccc1", polymer_class: "small_molecule", charge: 0, multiplicity: 1 },
    device_metrics: {},
  }),
].join("\n");

type StatusFilter = "all" | "accepted" | "needs_review" | "rejected";

export const BatchIngestPanel: React.FC<BatchIngestPanelProps> = ({ onError }) => {
  const [jsonlText, setJsonlText] = useState("");
  const [ssotOutDir, setSsotOutDir] = useState("");
  const [busy, setBusy] = useState(false);
  const [report, setReport] = useState<OpvBatchIngestReport | null>(null);
  const [filter, setFilter] = useState<StatusFilter>("all");
  const fileRef = useRef<HTMLInputElement | null>(null);

  const handleFilePick = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === "string") {
        setJsonlText(reader.result);
        onError(null);
      }
    };
    reader.readAsText(file, "utf-8");
    e.target.value = "";
  };

  const handleRunIngest = async () => {
    if (!jsonlText.trim()) {
      onError("请先粘贴或导入 osc-papers-daily 产出的 opv.molecule.v1 JSONL / JSON 数组");
      return;
    }
    setBusy(true);
    onError(null);
    try {
      const res = await molApi.batchIngestOpv(jsonlText, ssotOutDir.trim() || undefined);
      setReport(res.report);
      setFilter("all");
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const filteredItems = useMemo(() => {
    if (!report) return [];
    return report.items.filter((item) => {
      if (filter === "rejected") return !item.ok;
      if (filter === "needs_review") return item.ok && item.needs_review;
      if (filter === "accepted") return item.ok && !item.needs_review;
      return true;
    });
  }, [report, filter]);

  return (
    <div data-testid="batch-ingest-panel" className="space-y-4">
      <div
        className="p-3.5 rounded-xl border space-y-2.5"
        style={{ backgroundColor: "var(--bg-primary)", borderColor: "var(--border-subtle)" }}
      >
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="text-[12.5px] font-semibold flex items-center gap-1.5">
            <Database size={14} style={{ color: "var(--accent-primary)" }} />
            <span>批量文献入湖 (osc-papers-daily → opv.molecule.v1 JSONL / JSON)</span>
          </div>
          <div className="flex items-center gap-1.5">
            <input
              ref={fileRef}
              type="file"
              accept=".jsonl,.json,.ndjson,.txt"
              className="hidden"
              onChange={handleFilePick}
            />
            <button
              type="button"
              onClick={() => fileRef.current?.click()}
              className="studio-btn !h-7 !px-2.5 text-[11px]"
            >
              <FileUp size={12} />
              <span>选择本地文件</span>
            </button>
            <button
              type="button"
              onClick={() => {
                setJsonlText(SAMPLE_JSONL);
                onError(null);
              }}
              className="studio-btn !h-7 !px-2.5 text-[11px]"
            >
              填入演示 JSONL (3 条)
            </button>
          </div>
        </div>

        <textarea
          rows={5}
          value={jsonlText}
          onChange={(e) => setJsonlText(e.target.value)}
          placeholder='每行一条 opv.molecule.v1 JSON 记录，或完整 JSON 数组 [...]&#10;自动执行 Schema 校验、聚合物 n=1 无星号 repeat_unit_smiles 门禁、OCSR 置信度分级与 Linter 体检'
          className="studio-input w-full min-h-[112px] mono-num text-[10.5px] leading-relaxed"
        />

        <div className="grid grid-cols-1 lg:grid-cols-3 gap-2.5 items-end">
          <div className="lg:col-span-2">
            <label className="block text-[10.5px] mb-1" style={{ color: "var(--text-muted)" }}>
              可选：SSOT 单分子档案落盘根目录（留空则仅执行内存质检分级，不写磁盘）
            </label>
            <input
              value={ssotOutDir}
              onChange={(e) => setSsotOutDir(e.target.value)}
              placeholder="绝对路径，例如你的文献建库目录..."
              className="studio-input w-full mono-num text-[11px]"
            />
          </div>
          <button
            type="button"
            disabled={busy}
            onClick={() => void handleRunIngest()}
            className="studio-btn studio-btn-primary !h-8 !px-3.5 text-[11.5px] w-full justify-center"
          >
            <ShieldAlert size={13} />
            <span>{busy ? "批量质检中..." : "执行批量入湖校验"}</span>
          </button>
        </div>
      </div>

      {/* Summary KPIs & Filterable Audit Queue */}
      {report && (
        <div
          className="p-3.5 rounded-xl border space-y-3"
          style={{ backgroundColor: "var(--bg-primary)", borderColor: "var(--border-subtle)" }}
        >
          <div className="grid grid-cols-2 sm:grid-cols-4 gap-2 text-[11.5px] mono-num">
            <button
              type="button"
              onClick={() => setFilter("all")}
              className="p-2 rounded-lg border text-left cursor-pointer"
              style={{
                borderColor: filter === "all" ? "var(--accent-primary)" : "var(--border-subtle)",
                backgroundColor: filter === "all" ? "var(--accent-soft)" : "transparent",
              }}
            >
              <div className="text-[10px]" style={{ color: "var(--text-muted)" }}>总记录数</div>
              <div className="text-[16px] font-bold">{report.total_records}</div>
            </button>
            <button
              type="button"
              onClick={() => setFilter("accepted")}
              className="p-2 rounded-lg border text-left cursor-pointer"
              style={{
                borderColor: filter === "accepted" ? "#10B981" : "var(--border-subtle)",
              }}
            >
              <div className="text-[10px] text-emerald-400">自动入湖 (Accepted)</div>
              <div className="text-[16px] font-bold text-emerald-400">{report.accepted_count}</div>
            </button>
            <button
              type="button"
              onClick={() => setFilter("needs_review")}
              className="p-2 rounded-lg border text-left cursor-pointer"
              style={{
                borderColor: filter === "needs_review" ? "#F59E0B" : "var(--border-subtle)",
              }}
            >
              <div className="text-[10px] text-amber-400">待人工复核 (Review)</div>
              <div className="text-[16px] font-bold text-amber-400">{report.needs_review_count}</div>
            </button>
            <button
              type="button"
              onClick={() => setFilter("rejected")}
              className="p-2 rounded-lg border text-left cursor-pointer"
              style={{
                borderColor: filter === "rejected" ? "#EF4444" : "var(--border-subtle)",
              }}
            >
              <div className="text-[10px] text-red-400">拦截拒绝 (Rejected)</div>
              <div className="text-[16px] font-bold text-red-400">{report.rejected_count}</div>
            </button>
          </div>

          <div className="max-h-60 overflow-y-auto studio-scroll border rounded-lg" style={{ borderColor: "var(--border-subtle)" }}>
            <table className="w-full text-left border-collapse text-[11px]">
              <thead className="sticky top-0" style={{ backgroundColor: "var(--bg-secondary)" }}>
                <tr className="border-b" style={{ borderColor: "var(--border-subtle)" }}>
                  <th className="py-1.5 px-2.5">状态</th>
                  <th className="py-1.5 px-2.5">材料名 / 角色</th>
                  <th className="py-1.5 px-2.5">DOI</th>
                  <th className="py-1.5 px-2.5">n=1 标准</th>
                  <th className="py-1.5 px-2.5">Linter</th>
                  <th className="py-1.5 px-2.5">门禁诊断与 SSOT 路径</th>
                </tr>
              </thead>
              <tbody>
                {filteredItems.map((item) => {
                  const statusEl = !item.ok ? (
                    <span className="inline-flex items-center gap-1 text-red-400 font-semibold">
                      <XCircle size={12} /> 拒绝
                    </span>
                  ) : item.needs_review ? (
                    <span className="inline-flex items-center gap-1 text-amber-400 font-semibold">
                      <AlertTriangle size={12} /> 待复核
                    </span>
                  ) : (
                    <span className="inline-flex items-center gap-1 text-emerald-400 font-semibold">
                      <CheckCircle2 size={12} /> 通过
                    </span>
                  );
                  return (
                    <tr
                      key={`${item.index}-${item.name}`}
                      className="border-b last:border-b-0"
                      style={{ borderColor: "var(--border-subtle)" }}
                    >
                      <td className="py-1.5 px-2.5 whitespace-nowrap">{statusEl}</td>
                      <td className="py-1.5 px-2.5 whitespace-nowrap">
                        <span className="font-semibold">{item.name}</span>{" "}
                        <span className="text-[10px] opacity-70">({item.role})</span>
                      </td>
                      <td className="py-1.5 px-2.5 mono-num text-[10px] max-w-[140px] truncate" title={item.doi}>
                        {item.doi || "—"}
                      </td>
                      <td className="py-1.5 px-2.5 whitespace-nowrap mono-num text-[10.5px]">
                        {item.polymer_n1_compliant ? (
                          <span className="text-emerald-400">OK</span>
                        ) : (
                          <span className="text-amber-400">缺 n=1</span>
                        )}
                      </td>
                      <td className="py-1.5 px-2.5 whitespace-nowrap mono-num text-[10px]">
                        E:{item.lint_errors} W:{item.lint_warnings} C:{item.clash_count}
                      </td>
                      <td className="py-1.5 px-2.5 text-[10.5px]" style={{ color: "var(--text-secondary)" }}>
                        {item.issues.length > 0 ? item.issues.join("；") : "全部门禁通过"}
                        {item.ssot_folder && (
                          <div className="mono-num text-[9.5px] text-emerald-400 truncate" title={item.ssot_folder}>
                            SSOT: {item.ssot_folder}
                          </div>
                        )}
                      </td>
                    </tr>
                  );
                })}
                {filteredItems.length === 0 && (
                  <tr>
                    <td colSpan={6} className="py-6 text-center text-[11px]" style={{ color: "var(--text-muted)" }}>
                      当前筛选下无记录
                    </td>
                  </tr>
                )}
              </tbody>
            </table>
          </div>
        </div>
      )}
    </div>
  );
};
