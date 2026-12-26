import React, { useMemo, useState } from "react";
import { Blocks, Search, X } from "lucide-react";
import type { ScaffoldEntry } from "../../types/studio";

interface MotifLibraryDrawerProps {
  open: boolean;
  onClose: () => void;
  scaffolds: ScaffoldEntry[];
  onLoadSmiles: (smiles: string, name: string) => void;
}

export const MotifLibraryDrawer: React.FC<MotifLibraryDrawerProps> = ({
  open,
  onClose,
  scaffolds,
  onLoadSmiles,
}) => {
  const [query, setQuery] = useState("");
  const [role, setRole] = useState<string>("all");

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return scaffolds.filter((s) => {
      if (role !== "all" && s.role.toLowerCase() !== role) return false;
      if (!q) return true;
      return (
        s.name.toLowerCase().includes(q) ||
        s.family.toLowerCase().includes(q) ||
        s.formula.toLowerCase().includes(q)
      );
    });
  }, [scaffolds, query, role]);

  if (!open) return null;

  return (
    <div
      data-testid="motif-library-drawer"
      className="absolute left-14 top-12 z-40 w-80 max-h-[420px] flex flex-col rounded-2xl border shadow-2xl backdrop-blur-2xl overflow-hidden"
      style={{
        backgroundColor: "color-mix(in srgb, var(--bg-secondary) 96%, transparent)",
        borderColor: "var(--border-subtle)",
        boxShadow: "0 18px 48px rgba(0, 0, 0, 0.45)",
      }}
    >
      <div className="px-3 py-2 border-b border-[var(--border-subtle)] flex items-center justify-between">
        <div className="flex items-center gap-1.5 text-[12px] font-semibold">
          <Blocks size={14} style={{ color: "var(--accent-primary)" }} />
          <span>OSC 零错母核库 ({scaffolds.length})</span>
        </div>
        <button
          type="button"
          onClick={onClose}
          className="w-6 h-6 rounded-md flex items-center justify-center hover:bg-[var(--bg-tertiary)] cursor-pointer"
        >
          <X size={13} />
        </button>
      </div>

      <div className="p-2 border-b border-[var(--border-subtle)] space-y-1.5">
        <div className="relative">
          <Search size={12} className="absolute left-2.5 top-2 text-[var(--text-muted)]" />
          <input
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="搜索 BDT / BDD / Y6 / ITIC / IC-2F..."
            className="w-full h-7 pl-7 pr-2 rounded-lg border text-[11.5px] bg-[var(--bg-primary)] text-[var(--text-primary)]"
            style={{ borderColor: "var(--border-subtle)" }}
          />
        </div>
        <div className="flex gap-1 text-[10.5px]">
          {[
            { id: "all", label: "全部" },
            { id: "donor", label: "给体" },
            { id: "acceptor", label: "受体" },
          ].map((r) => (
            <button
              key={r.id}
              type="button"
              onClick={() => setRole(r.id)}
              className="px-2 py-0.5 rounded-md border cursor-pointer"
              style={{
                borderColor: role === r.id ? "var(--accent-primary)" : "var(--border-subtle)",
                backgroundColor: role === r.id ? "var(--accent-soft)" : "transparent",
                color: role === r.id ? "var(--accent-primary)" : "var(--text-secondary)",
              }}
            >
              {r.label}
            </button>
          ))}
        </div>
      </div>

      <div className="flex-1 overflow-y-auto studio-scroll p-2 space-y-1">
        {filtered.map((s) => (
          <button
            key={s.name}
            type="button"
            onClick={() => {
              onLoadSmiles(s.smiles, s.name);
              onClose();
            }}
            className="w-full p-2 rounded-xl border text-left hover:bg-[var(--bg-tertiary)] cursor-pointer transition-colors"
            style={{ borderColor: "var(--border-subtle)", backgroundColor: "var(--bg-primary)" }}
          >
            <div className="flex items-center justify-between">
              <span className="text-[11.5px] font-semibold text-[var(--text-primary)]">{s.name}</span>
              <span className="mono-num text-[10px] text-[var(--accent-primary)]">{s.role}</span>
            </div>
            <div className="mt-0.5 text-[10.5px] text-[var(--text-muted)] mono-num truncate">
              {s.formula} · {s.num_rings} 环 · {s.mol_weight.toFixed(1)} Da
            </div>
          </button>
        ))}
        {filtered.length === 0 && (
          <div className="py-6 text-center text-[11px] text-[var(--text-muted)]">无匹配母核</div>
        )}
      </div>
    </div>
  );
};
