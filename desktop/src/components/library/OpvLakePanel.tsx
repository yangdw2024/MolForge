import React, { useCallback, useEffect, useState } from "react";
import {
  AlertTriangle,
  ArrowUpRight,
  CheckCircle2,
  Database,
  FlaskConical,
  RefreshCw,
  Search,
  Sparkles,
} from "lucide-react";
import {
  molApi,
  type OpvLakeMoleculeSummary,
  type OpvLakeScreeningResult,
  type OpvLakeStatus,
} from "../../services/api";
import { useStudioStore } from "../../store/useStudioStore";

const ROLE_LABELS: Record<string, string> = {
  all: "全部角色",
  donor: "给体 (Donor)",
  acceptor: "受体 (Acceptor)",
  third_component: "第三组分",
};

export const OpvLakePanel: React.FC = () => {
  const runTask = useStudioStore((s) => s.runTask);
  const pushNotification = useStudioStore((s) => s.pushNotification);
  const summary = useStudioStore((s) => s.summary);

  const [status, setStatus] = useState<OpvLakeStatus | null>(null);
  const [query, setQuery] = useState("");
  const [role, setRole] = useState("all");
  const [items, setItems] = useState<OpvLakeMoleculeSummary[]>([]);
  const [totalHub, setTotalHub] = useState(0);
  const [matched, setMatched] = useState(0);
  const [loadingList, setLoadingList] = useState(false);

  // Virtual screening state
  const [donorInput, setDonorInput] = useState("PM6");
  const [acceptorInput, setAcceptorInput] = useState("L8-BO");
  const [systemType, setSystemType] = useState<"binary" | "ternary">("binary");
  const [solvent, setSolvent] = useState("CF");
  const [additive, setAdditive] = useState("");
  const [screening, setScreening] = useState<OpvLakeScreeningResult | null>(null);
  const [screeningBusy, setScreeningBusy] = useState(false);

  const fetchLake = useCallback(async () => {
    setLoadingList(true);
    try {
      const [stRes, searchRes] = await Promise.all([
        molApi.opvLakeStatus(),
        molApi.opvLakeSearch({ query: query.trim(), role, limit: 60 }),
      ]);
      setStatus(stRes.status);
      setItems(searchRes.result.items);
      setTotalHub(searchRes.result.total_hub);
      setMatched(searchRes.result.matched);
    } catch (err) {
      pushNotification("error", "OPV 数据湖查询失败", String(err));
    } finally {
      setLoadingList(false);
    }
  }, [query, role, pushNotification]);

  useEffect(() => {
    void fetchLake();
  }, [fetchLake]);

  const handleLoadIntoEditor = (m: OpvLakeMoleculeSummary) => {
    void runTask(
      `从 OPV Hub 载入 ${m.name}`,
      () => molApi.opvLakeLoad({ identifier: m.mol_id || m.name, apply: true }),
      true
    );
  };

  const handleFillCurrentCanvas = async (slot: "donor" | "acceptor") => {
    try {
      const exp = await molApi.opvExportMolecule({ embed_xyz: false });
      const val =
        exp.contract?.molecule?.smiles?.trim() ||
        exp.contract?.molecule?.name?.trim() ||
        summary?.name?.trim() ||
        "";
      if (!val) {
        pushNotification("warning", "当前画布暂无可导出的分子", "请先在编辑器中绘制或载入分子");
        return;
      }
      if (slot === "donor") setDonorInput(val);
      else setAcceptorInput(val);
      pushNotification("info", `已将当前画布分子填入${slot === "donor" ? "给体" : "受体"}槽位`);
    } catch {
      const fallback = summary?.name?.trim() || "";
      if (fallback) {
        if (slot === "donor") setDonorInput(fallback);
        else setAcceptorInput(fallback);
        pushNotification("info", `已将当前分子名称 (${fallback}) 填入槽位`);
      } else {
        pushNotification("warning", "无法获取当前画布分子");
      }
    }
  };

  const handleRunScreen = async () => {
    if (!donorInput.trim() || !acceptorInput.trim()) {
      pushNotification("warning", "请填写给体与受体 SMILES 或标准材料名");
      return;
    }
    setScreeningBusy(true);
    try {
      const res = await molApi.opvLakeScreen({
        donor: donorInput.trim(),
        acceptor: acceptorInput.trim(),
        system_type: systemType,
        solvent: solvent.trim() || "CF",
        additive: additive.trim(),
        top_k: 5,
      });
      setScreening(res.screening);
      pushNotification(
        "success",
        "OPV 虚拟筛选完成",
        `PCE ${res.screening.predictions.PCE_pct.point.toFixed(2)}% · Voc ${res.screening.predictions.Voc_V.point.toFixed(3)} V`
      );
    } catch (err) {
      pushNotification("error", "虚拟筛选失败", String(err));
    } finally {
      setScreeningBusy(false);
    }
  };

  const adBadgeStyle = (adStatus: string): React.CSSProperties => {
    if (adStatus === "IN_DOMAIN") {
      return { backgroundColor: "rgba(16, 185, 129, 0.16)", color: "#10b981" };
    }
    if (adStatus === "BORDERLINE") {
      return { backgroundColor: "rgba(245, 158, 11, 0.16)", color: "#f59e0b" };
    }
    return { backgroundColor: "rgba(239, 68, 68, 0.16)", color: "#ef4444" };
  };

  return (
    <div className="flex-1 min-h-0 flex flex-col gap-3">
      {/* Status Banner */}
      <div className="studio-surface p-3 flex flex-wrap items-center justify-between gap-2 shrink-0">
        <div className="flex items-center gap-2.5">
          <Database size={16} style={{ color: "var(--accent-primary)" }} />
          <div>
            <div className="text-[12.5px] font-semibold flex items-center gap-2">
              <span>OSC_AI_Lake &amp; OSC_Molecules_Hub 联动总控</span>
              <span
                className="text-[10.5px] px-1.5 py-0.5 rounded font-medium"
                style={
                  status?.configured
                    ? { backgroundColor: "rgba(16,185,129,0.16)", color: "#10b981" }
                    : { backgroundColor: "rgba(245,158,11,0.16)", color: "#f59e0b" }
                }
              >
                {status?.configured ? `本地全库已挂载 (${totalHub} 分子)` : `洁净室示例模式 (${totalHub} 分子)`}
              </span>
            </div>
            <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
              {status?.configured
                ? `opv.molecule.v1 1:1 契约就绪 · 虚拟筛选模型：${status.screening_ready ? "Gold v3 HistGBDT + Conformal 90% + ΔPCE 已就绪" : "未训练"}`
                : "设置环境变量 OSC_LAKE_DIR（及可选 OSC_HUB_DIR）后可解锁全部 608 分子库与 28,678 器件实时筛选"}
            </div>
          </div>
        </div>
        <button type="button" onClick={() => void fetchLake()} className="studio-btn">
          <RefreshCw size={12.5} className={loadingList ? "animate-spin" : ""} />
          <span>刷新数据湖</span>
        </button>
      </div>

      {/* Split Workspace: Left 608 Molecule Hub | Right Virtual Screening */}
      <div className="flex-1 min-h-0 grid grid-cols-1 xl:grid-cols-12 gap-3">
        {/* Left: Curated Molecule Hub */}
        <div className="xl:col-span-7 studio-surface flex flex-col min-h-0 overflow-hidden">
          <div className="p-2.5 border-b flex flex-wrap items-center gap-2 shrink-0" style={{ borderColor: "var(--border-subtle)" }}>
            <div className="relative flex-1 min-w-[180px]">
              <Search size={13} className="absolute left-2.5 top-1/2 -translate-y-1/2" style={{ color: "var(--text-muted)" }} />
              <input
                type="text"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="检索材料名、别名、InChIKey、化学式或 SMILES..."
                className="studio-input pl-8 w-full"
              />
            </div>
            <select value={role} onChange={(e) => setRole(e.target.value)} className="studio-input">
              {Object.entries(ROLE_LABELS).map(([k, label]) => (
                <option key={k} value={k}>
                  {label}
                </option>
              ))}
            </select>
            <span className="text-[11px] mono-num" style={{ color: "var(--text-muted)" }}>
              命中 {matched} / {totalHub}
            </span>
          </div>

          <div className="flex-1 studio-scroll">
            <table className="w-full text-left border-collapse text-[12px]">
              <thead className="sticky top-0 z-10" style={{ backgroundColor: "var(--bg-secondary)", borderBottom: "1px solid var(--border-subtle)" }}>
                <tr style={{ color: "var(--text-secondary)" }}>
                  <th className="p-2">材料 / 角色</th>
                  <th className="p-2">化学式 / MW</th>
                  <th className="p-2">xTB 能级 (eV)</th>
                  <th className="p-2">文献 / 最高 PCE</th>
                  <th className="p-2 text-right">联动操作</th>
                </tr>
              </thead>
              <tbody>
                {items.map((m) => {
                  const homo = m.l3_xtb?.HOMO_eV;
                  const lumo = m.l3_xtb?.LUMO_eV;
                  return (
                    <tr
                      key={m.mol_id || m.name}
                      className="border-b hover:bg-black/5 dark:hover:bg-white/5"
                      style={{ borderColor: "var(--border-subtle)" }}
                    >
                      <td className="p-2">
                        <div className="font-semibold flex items-center gap-1.5">
                          <span>{m.name}</span>
                          <span
                            className="text-[10px] px-1 py-0.5 rounded"
                            style={{ backgroundColor: "var(--accent-soft)", color: "var(--accent-primary)" }}
                          >
                            {m.role === "donor" ? "D" : m.role === "acceptor" ? "A" : "3rd"}
                          </span>
                        </div>
                        <div className="text-[10.5px] truncate max-w-[170px]" style={{ color: "var(--text-muted)" }}>
                          {m.aliases?.slice(0, 3).join(", ") || m.mol_id}
                        </div>
                      </td>
                      <td className="p-2 mono-num text-[11px]">
                        <div>{m.formula || "—"}</div>
                        <div style={{ color: "var(--text-muted)" }}>{m.mw ? `${m.mw.toFixed(1)} Da` : "—"}</div>
                      </td>
                      <td className="p-2 mono-num text-[11px]">
                        {typeof homo === "number" && typeof lumo === "number" ? (
                          <div>
                            {homo.toFixed(2)} / {lumo.toFixed(2)}
                          </div>
                        ) : (
                          <span style={{ color: "var(--text-muted)" }}>—</span>
                        )}
                      </td>
                      <td className="p-2 mono-num text-[11px]">
                        <div>{m.best_pce_pct != null ? `${m.best_pce_pct.toFixed(2)}%` : "—"}</div>
                        <div style={{ color: "var(--text-muted)" }}>{m.device_count} 器件</div>
                      </td>
                      <td className="p-2 text-right">
                        <div className="inline-flex items-center gap-1">
                          <button
                            type="button"
                            onClick={() => setDonorInput(m.name)}
                            className="studio-btn !h-6 !px-1.5 text-[10.5px]"
                            title="设为筛选给体"
                          >
                            设 D
                          </button>
                          <button
                            type="button"
                            onClick={() => setAcceptorInput(m.name)}
                            className="studio-btn !h-6 !px-1.5 text-[10.5px]"
                            title="设为筛选受体"
                          >
                            设 A
                          </button>
                          <button
                            type="button"
                            onClick={() => handleLoadIntoEditor(m)}
                            className="studio-btn studio-btn-primary !h-6 !px-2 text-[11px]"
                          >
                            载入 3D
                          </button>
                        </div>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </div>

        {/* Right: Virtual Screening Panel (`osc.screening.v1`) */}
        <div className="xl:col-span-5 studio-surface p-3 flex flex-col gap-3 min-h-0 overflow-y-auto">
          <div className="flex items-center justify-between">
            <div className="text-[12.5px] font-semibold flex items-center gap-1.5">
              <Sparkles size={14} style={{ color: "var(--accent-primary)" }} />
              <span>AI 虚拟筛选与近邻 DOI 溯源 (osc.screening.v1)</span>
            </div>
          </div>

          <div className="space-y-2 text-[11.5px]">
            <div>
              <div className="flex items-center justify-between mb-1">
                <span style={{ color: "var(--text-secondary)" }}>给体 (Donor SMILES 或材料名)</span>
                <button type="button" onClick={() => handleFillCurrentCanvas("donor")} className="text-[10.5px] underline cursor-pointer" style={{ color: "var(--accent-primary)" }}>
                  填入当前画布
                </button>
              </div>
              <input
                type="text"
                value={donorInput}
                onChange={(e) => setDonorInput(e.target.value)}
                className="studio-input w-full mono-num"
                placeholder="例如 PM6 或 n=1 规范 SMILES"
              />
            </div>

            <div>
              <div className="flex items-center justify-between mb-1">
                <span style={{ color: "var(--text-secondary)" }}>受体 (Acceptor SMILES 或材料名)</span>
                <button type="button" onClick={() => handleFillCurrentCanvas("acceptor")} className="text-[10.5px] underline cursor-pointer" style={{ color: "var(--accent-primary)" }}>
                  填入当前画布
                </button>
              </div>
              <input
                type="text"
                value={acceptorInput}
                onChange={(e) => setAcceptorInput(e.target.value)}
                className="studio-input w-full mono-num"
                placeholder="例如 L8-BO / Y6 或改造后的异卤化 SMILES"
              />
            </div>

            <div className="grid grid-cols-3 gap-2">
              <select
                value={systemType}
                onChange={(e) => setSystemType(e.target.value as "binary" | "ternary")}
                className="studio-input"
              >
                <option value="binary">二元体系</option>
                <option value="ternary">三元体系</option>
              </select>
              <input
                type="text"
                value={solvent}
                onChange={(e) => setSolvent(e.target.value)}
                className="studio-input"
                placeholder="溶剂 (CF/CB/o-XY)"
              />
              <input
                type="text"
                value={additive}
                onChange={(e) => setAdditive(e.target.value)}
                className="studio-input"
                placeholder="添加剂 (可选)"
              />
            </div>

            <button
              type="button"
              disabled={screeningBusy}
              onClick={() => void handleRunScreen()}
              className="studio-btn studio-btn-primary w-full justify-center"
            >
              <FlaskConical size={13.5} />
              <span>{screeningBusy ? "正在执行 RDKit + HistGBDT + Conformal 筛选..." : "运行实时筛选与 ΔPCE 排序"}</span>
            </button>
          </div>

          {screening && (
            <div className="space-y-2.5 pt-2 border-t" style={{ borderColor: "var(--border-subtle)" }}>
              {/* Metric cards */}
              <div className="grid grid-cols-2 gap-2">
                {(
                  [
                    ["Voc (V)", screening.predictions.Voc_V, 3],
                    ["PCE (%)", screening.predictions.PCE_pct, 2],
                    ["Jsc (mA/cm²)", screening.predictions.Jsc_mA_cm2, 2],
                    ["FF (%)", screening.predictions.FF_pct, 2],
                  ] as const
                ).map(([label, m, digits]) => (
                  <div key={label} className="studio-inset p-2">
                    <div className="text-[10.5px]" style={{ color: "var(--text-muted)" }}>
                      {label}
                    </div>
                    <div className="text-[15px] font-bold mono-num">{m.point.toFixed(digits)}</div>
                    <div className="text-[10px] mono-num" style={{ color: "var(--text-secondary)" }}>
                      90% CI: [{m.conformal_90_low.toFixed(digits)}, {m.conformal_90_high.toFixed(digits)}]
                    </div>
                  </div>
                ))}
              </div>

              {/* Applicability Domain & ΔPCE */}
              <div className="studio-inset p-2.5 space-y-1.5 text-[11.5px]">
                <div className="flex items-center justify-between">
                  <span className="font-semibold flex items-center gap-1">
                    {screening.applicability_domain.status === "IN_DOMAIN" ? (
                      <CheckCircle2 size={13} style={{ color: "#10b981" }} />
                    ) : (
                      <AlertTriangle size={13} style={{ color: "#f59e0b" }} />
                    )}
                    适用域校验
                  </span>
                  <span
                    className="px-1.5 py-0.5 rounded text-[10.5px] font-semibold mono-num"
                    style={adBadgeStyle(screening.applicability_domain.status)}
                  >
                    {screening.applicability_domain.status} (T={screening.applicability_domain.max_tanimoto_pair.toFixed(2)})
                  </span>
                </div>
                {screening.delta_pce_ranking.available && (
                  <div className="flex items-center justify-between text-[11px] mono-num">
                    <span style={{ color: "var(--text-secondary)" }}>
                      相对 {screening.delta_pce_ranking.baseline} 胜率
                    </span>
                    <span className="font-semibold">
                      {((screening.delta_pce_ranking.win_probability_vs_baseline ?? 0) * 100).toFixed(1)}% (
                      {(screening.delta_pce_ranking.delta_pce_est_pp ?? 0) >= 0 ? "+" : ""}
                      {(screening.delta_pce_ranking.delta_pce_est_pp ?? 0).toFixed(2)} pp)
                    </span>
                  </div>
                )}
              </div>

              {/* Top-5 real literature neighbors */}
              <div className="space-y-1">
                <div className="text-[11px] font-semibold" style={{ color: "var(--text-secondary)" }}>
                  Top-{screening.literature_neighbors.length} 真实文献近邻（零幻觉 DOI 溯源）
                </div>
                <div className="space-y-1">
                  {screening.literature_neighbors.map((n, idx) => (
                    <div
                      key={`${n.doi}-${idx}`}
                      className="studio-inset p-2 text-[11px] flex items-center justify-between gap-2"
                    >
                      <div className="min-w-0">
                        <div className="font-medium truncate">
                          {n.donor}:{n.acceptor}
                          {n.third_comp ? `:${n.third_comp}` : ""} ({n.year ?? "—"})
                        </div>
                        <a
                          href={`https://doi.org/${n.doi}`}
                          target="_blank"
                          rel="noreferrer"
                          className="text-[10.5px] mono-num inline-flex items-center gap-0.5 underline truncate max-w-[220px]"
                          style={{ color: "var(--accent-primary)" }}
                        >
                          {n.doi}
                          <ArrowUpRight size={10} />
                        </a>
                      </div>
                      <div className="text-right mono-num shrink-0">
                        <div className="font-semibold">{n.PCE_pct?.toFixed(2) ?? "—"}%</div>
                        <div className="text-[10px]" style={{ color: "var(--text-muted)" }}>
                          Voc {n.Voc_V?.toFixed(3) ?? "—"} · T={n.tanimoto_pair.toFixed(2)}
                        </div>
                      </div>
                    </div>
                  ))}
                </div>
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
