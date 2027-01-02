import React, { useState } from "react";
import { Play } from "lucide-react";
import { molApi } from "../../services/api";

type NotificationLevel = "info" | "success" | "warning" | "error";

interface ReorgEnergyCardProps {
  pushNotification: (level: NotificationLevel, title: string, detail?: string) => void;
}

interface ReorganizationEnergyResult {
  lambda1_ev: number;
  lambda2_ev: number;
  lambda_total_ev: number;
  lambda_total_mev: number;
  lambda_total_kcal: number;
}

export const ReorgEnergyCard: React.FC<ReorgEnergyCardProps> = ({ pushNotification }) => {
  const [reorgOpen, setReorgOpen] = useState(false);
  const [reorgCarrier, setReorgCarrier] = useState<"hole" | "electron">("hole");
  const [eNN, setENN] = useState("");
  const [eNI, setENI] = useState("");
  const [eII, setEII] = useState("");
  const [eIN, setEIN] = useState("");
  const [reorgRes, setReorgRes] = useState<ReorganizationEnergyResult | null>(null);

  const calculateReorganizationEnergy = async () => {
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
  };

  return (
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
              onClick={() => void calculateReorganizationEnergy()}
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
  );
};
