import React, { useEffect, useMemo, useState } from "react";
import { AlertCircle, BookmarkPlus, CheckCircle2, Layers, Trash2, X } from "lucide-react";
import { molApi } from "../../services/api";
import type { MonomerSlotSummary } from "../../types/studio";

interface PolymerStudioModalProps {
  open: boolean;
  onClose: () => void;
  moleculeName: string;
  onAssemble: (
    ratioA: number,
    ratioB: number,
    addBracket: boolean,
    opts: { use_stashed_a?: boolean; monomer_b_smiles?: string; monomer_b_name?: string }
  ) => void;
  busy?: boolean;
}

function gcd(a: number, b: number): number {
  let x = Math.abs(a);
  let y = Math.abs(b);
  while (y !== 0) {
    const t = x % y;
    x = y;
    y = t;
  }
  return Math.max(1, x);
}

function previewInterleavedSequence(ra: number, rb: number): string {
  const total = ra + rb;
  if (rb <= 0) return Array(Math.min(ra, 12)).fill("A").join("·");
  const seq: string[] = [];
  let accB = 0;
  let placedB = 0;
  for (let i = 0; i < total; i++) {
    accB += rb;
    if (accB >= total && placedB < rb) {
      seq.push("B");
      accB -= total;
      placedB++;
    } else {
      seq.push("A");
    }
  }
  return seq.length > 22 ? `${seq.slice(0, 22).join("·")}…` : seq.join("·");
}

const PRESETS = [
  { label: "均聚 n=4", a: 4, b: 0 },
  { label: "95:5 (19:1)", a: 95, b: 5 },
  { label: "90:10 (9:1)", a: 90, b: 10 },
  { label: "85:15 (17:3)", a: 85, b: 15 },
  { label: "97:3 (32:1)", a: 97, b: 3 },
  { label: "70:30 (7:3)", a: 70, b: 30 },
];

export const PolymerStudioModal: React.FC<PolymerStudioModalProps> = ({
  open,
  onClose,
  moleculeName,
  onAssemble,
  busy = false,
}) => {
  const [ratioA, setRatioA] = useState(4);
  const [ratioB, setRatioB] = useState(0);
  const [addBracket, setAddBracket] = useState(true);

  const [slotA, setSlotA] = useState<MonomerSlotSummary | null>(null);
  const [slotB, setSlotB] = useState<MonomerSlotSummary | null>(null);
  const [useStashedA, setUseStashedA] = useState(false);
  const [monomerBSmiles, setMonomerBSmiles] = useState("");
  const [monomerBName, setMonomerBName] = useState("Monomer_B");
  const [slotBusy, setSlotBusy] = useState(false);
  const [slotErr, setSlotErr] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setSlotErr(null);
    void molApi
      .getMonomerSlots()
      .then((res) => {
        setSlotA(res.slot_a);
        setSlotB(res.slot_b);
        if (res.slot_a) setUseStashedA(true);
      })
      .catch(() => {});
  }, [open]);

  const preview = useMemo(() => {
    if (ratioB <= 0) {
      const n = Math.max(1, Math.min(20, ratioA));
      return { label: `均聚 n=${n}`, total: n, seq: previewInterleavedSequence(n, 0) };
    }
    const g = gcd(ratioA, ratioB);
    const ra = Math.round(ratioA / g);
    const rb = Math.round(ratioB / g);
    return { label: `${ra}:${rb}`, total: ra + rb, seq: previewInterleavedSequence(ra, rb) };
  }, [ratioA, ratioB]);

  const handleStash = async (slot: "A" | "B", opts?: { clear?: boolean; smiles?: string; name?: string }) => {
    setSlotBusy(true);
    setSlotErr(null);
    try {
      const res = await molApi.stashMonomer({ slot, ...opts });
      setSlotA(res.slot_a);
      setSlotB(res.slot_b);
      if (slot === "A") setUseStashedA(!opts?.clear && Boolean(res.slot_a));
      if (slot === "B" && opts?.smiles) setMonomerBSmiles("");
    } catch (e) {
      setSlotErr(e instanceof Error ? e.message : String(e));
    } finally {
      setSlotBusy(false);
    }
  };

  if (!open) return null;

  const needMonomerB = ratioB > 0 && !slotB && monomerBSmiles.trim().length === 0;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 backdrop-blur-sm">
      <div
        className="w-[480px] rounded-2xl border p-4 shadow-2xl"
        style={{
          backgroundColor: "var(--bg-secondary)",
          borderColor: "var(--border-subtle)",
          color: "var(--text-primary)",
        }}
      >
        <div className="flex items-center justify-between pb-2.5 border-b border-[var(--border-subtle)]">
          <div className="flex items-center gap-2 font-semibold text-[13px]">
            <Layers size={15} style={{ color: "var(--accent-primary)" }} />
            <span>Polymer / Copolymer Studio（双单体 GCD 引擎）</span>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="w-6 h-6 rounded-md flex items-center justify-center hover:bg-[var(--bg-tertiary)] cursor-pointer"
          >
            <X size={14} />
          </button>
        </div>

        <div className="mt-3 space-y-2 text-[11.5px]">
          <div
            className="p-2.5 rounded-xl border space-y-1.5"
            style={{ backgroundColor: "var(--bg-primary)", borderColor: "var(--border-subtle)" }}
          >
            <div className="flex items-center justify-between gap-2">
              <div>
                <span className="font-semibold">单体 A (主单元)：</span>
                {useStashedA && slotA ? (
                  <span className="mono-num" style={{ color: "var(--accent-primary)" }}>
                    [已锁槽位] {slotA.name} ({slotA.formula}, {slotA.num_atoms} 原子)
                  </span>
                ) : (
                  <span className="font-medium">[当前画布] {moleculeName}</span>
                )}
              </div>
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  disabled={slotBusy}
                  onClick={() => void handleStash("A")}
                  className="studio-btn !h-6 !px-2 text-[10.5px]"
                  title="把当前画布分子存入单体 A 槽位，随后可在画布绘制单体 B"
                >
                  <BookmarkPlus size={11} />
                  <span>锁定画布为 A</span>
                </button>
                {slotA && (
                  <button
                    type="button"
                    disabled={slotBusy}
                    onClick={() => void handleStash("A", { clear: true })}
                    className="studio-btn !h-6 !px-1.5 text-[10.5px]"
                    title="释放单体 A 槽位，改回读取当前画布"
                  >
                    <Trash2 size={11} />
                  </button>
                )}
              </div>
            </div>
          </div>

          <div
            className="p-2.5 rounded-xl border space-y-1.5"
            style={{
              backgroundColor: "var(--bg-primary)",
              borderColor: needMonomerB ? "#F59E0B" : "var(--border-subtle)",
            }}
          >
            <div className="flex items-center justify-between gap-2">
              <div>
                <span className="font-semibold">单体 B (共聚第三组分)：</span>
                {slotB ? (
                  <span className="mono-num" style={{ color: "#10B981" }}>
                    [已就绪] {slotB.name} ({slotB.formula}, {slotB.num_atoms} 原子)
                  </span>
                ) : (
                  <span style={{ color: "var(--text-muted)" }}>未缓存（均聚无需设置）</span>
                )}
              </div>
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  disabled={slotBusy}
                  onClick={() => void handleStash("B")}
                  className="studio-btn !h-6 !px-2 text-[10.5px]"
                  title="将当前画布分子存入单体 B 独立缓存槽"
                >
                  <BookmarkPlus size={11} />
                  <span>捕获画布为 B</span>
                </button>
                {slotB && (
                  <button
                    type="button"
                    disabled={slotBusy}
                    onClick={() => void handleStash("B", { clear: true })}
                    className="studio-btn !h-6 !px-1.5 text-[10.5px]"
                    title="清空单体 B 缓存槽"
                  >
                    <Trash2 size={11} />
                  </button>
                )}
              </div>
            </div>

            <div className="flex items-center gap-1.5">
              <input
                type="text"
                value={monomerBName}
                onChange={(e) => setMonomerBName(e.target.value)}
                placeholder="B 名称"
                className="studio-input w-24 !h-7 text-[11px] mono-num"
              />
              <input
                type="text"
                value={monomerBSmiles}
                onChange={(e) => setMonomerBSmiles(e.target.value)}
                placeholder="或直接粘贴单体 B 的 SMILES..."
                className="studio-input flex-1 !h-7 text-[11px] mono-num"
              />
              {monomerBSmiles.trim() && (
                <button
                  type="button"
                  disabled={slotBusy}
                  onClick={() =>
                    void handleStash("B", {
                      smiles: monomerBSmiles.trim(),
                      name: monomerBName.trim() || "Monomer_B",
                    })
                  }
                  className="studio-btn studio-btn-primary !h-7 !px-2 text-[10.5px]"
                >
                  存入 B
                </button>
              )}
            </div>
          </div>
        </div>

        {slotErr && (
          <div className="mt-2 px-2.5 py-1.5 rounded-lg text-[11px] flex items-center gap-1.5 bg-red-500/10 text-red-400">
            <AlertCircle size={13} />
            <span>{slotErr}</span>
          </div>
        )}

        <div className="mt-3 grid grid-cols-3 gap-1.5">
          {PRESETS.map((p) => (
            <button
              key={p.label}
              type="button"
              onClick={() => {
                setRatioA(p.a);
                setRatioB(p.b);
              }}
              className="h-7 rounded-lg text-[11px] border cursor-pointer hover:bg-[var(--bg-tertiary)]"
              style={{
                borderColor: ratioA === p.a && ratioB === p.b ? "var(--accent-primary)" : "var(--border-subtle)",
                backgroundColor: ratioA === p.a && ratioB === p.b ? "var(--accent-soft)" : "var(--bg-primary)",
              }}
            >
              {p.label}
            </button>
          ))}
        </div>

        <div className="mt-3 grid grid-cols-2 gap-2.5">
          <label className="text-[11px] text-[var(--text-secondary)]">
            单元 A 比例 / n
            <input
              type="number"
              min={1}
              max={100}
              value={ratioA}
              onChange={(e) => setRatioA(Math.max(1, Number(e.target.value) || 1))}
              className="mt-1 w-full h-8 px-2 rounded-lg border bg-[var(--bg-primary)] text-[var(--text-primary)] mono-num"
              style={{ borderColor: "var(--border-subtle)" }}
            />
          </label>
          <label className="text-[11px] text-[var(--text-secondary)]">
            单元 B 比例 (0=均聚)
            <input
              type="number"
              min={0}
              max={100}
              value={ratioB}
              onChange={(e) => setRatioB(Math.max(0, Number(e.target.value) || 0))}
              className="mt-1 w-full h-8 px-2 rounded-lg border bg-[var(--bg-primary)] text-[var(--text-primary)] mono-num"
              style={{ borderColor: "var(--border-subtle)" }}
            />
          </label>
        </div>

        <label className="mt-2.5 flex items-center gap-2 text-[11.5px] cursor-pointer">
          <input
            type="checkbox"
            checked={addBracket}
            onChange={(e) => setAddBracket(e.target.checked)}
          />
          <span>
            自动添加聚合物方括号 [ ]<sub>{preview.label}</sub>（导出 OscBold .cdxml 保留）
          </span>
        </label>

        <div
          className="mt-2.5 px-2.5 py-2 rounded-lg text-[11px] space-y-1 mono-num"
          style={{
            backgroundColor: "var(--bg-primary)",
            color: needMonomerB ? "#F59E0B" : "#10B981",
          }}
        >
          <div className="flex items-center gap-1.5">
            <CheckCircle2 size={13} />
            <span>
              最简整数比：{preview.label} · 共 {preview.total} 单元 · 自动校验 F/Cl/Si/S 与分子量守恒
            </span>
          </div>
          <div className="text-[10.5px]" style={{ color: "var(--text-secondary)" }}>
            均匀交错序列：{preview.seq}
          </div>
        </div>

        <div className="mt-3.5 flex justify-end gap-2">
          <button type="button" onClick={onClose} className="studio-btn !h-8 !px-3">
            取消
          </button>
          <button
            type="button"
            disabled={busy || slotBusy || preview.total > 40 || needMonomerB}
            onClick={() => {
              onAssemble(ratioA, ratioB, addBracket, {
                use_stashed_a: useStashedA && Boolean(slotA),
                monomer_b_smiles: monomerBSmiles.trim() || undefined,
                monomer_b_name: monomerBName.trim() || undefined,
              });
              onClose();
            }}
            className="h-8 px-4 rounded-lg text-[12px] font-semibold cursor-pointer disabled:opacity-50"
            style={{ backgroundColor: "var(--accent-primary)", color: "#fff" }}
          >
            {busy ? "拼接中..." : "一键拼接并校验"}
          </button>
        </div>
      </div>
    </div>
  );
};
