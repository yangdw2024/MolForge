import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AnalysisCatalogSidebar } from "../src/components/analysis/AnalysisCatalogSidebar";
import { ReorgEnergyCard } from "../src/components/analysis/ReorgEnergyCard";
import { molApi } from "../src/services/api";

const catalog = [
  { id: "WFN-01", category: "波函数", title: "HOMO 轨道", engine: "Multiwfn", state: "ready", note: "" },
  { id: "ESP-02", category: "性质", title: "ESP 表面", engine: "Multiwfn", state: "ready", note: "" },
  { id: "OSC-03", category: "OSC", title: "重组能", engine: "CalChem", state: "planned", note: "" },
];

describe("analysis panels", () => {
  let consoleErrorSpy: ReturnType<typeof vi.spyOn>;

  beforeEach(() => {
    window.localStorage.clear();
    consoleErrorSpy = vi.spyOn(console, "error").mockImplementation(() => {});
  });

  afterEach(() => {
    const actWarnings = consoleErrorSpy.mock.calls.filter(([message]) => String(message).includes("act("));
    expect(actWarnings).toEqual([]);
    vi.restoreAllMocks();
  });

  it("filters the catalog by search and category, then reports method selection", () => {
    const onSelectMethod = vi.fn();
    render(<AnalysisCatalogSidebar analysisCatalog={catalog} selectedId="WFN-01" onSelectMethod={onSelectMethod} />);

    fireEvent.change(screen.getByPlaceholderText("过滤分析项 (WFN / ESP / OSC)..."), { target: { value: "ESP" } });
    expect(screen.getByText("ESP 表面")).toBeTruthy();
    expect(screen.queryByText("HOMO 轨道")).toBeNull();

    fireEvent.change(screen.getByPlaceholderText("过滤分析项 (WFN / ESP / OSC)..."), { target: { value: "" } });
    fireEvent.change(screen.getByRole("combobox"), { target: { value: "OSC" } });
    expect(screen.getByText("重组能")).toBeTruthy();
    expect(screen.queryByText("ESP 表面")).toBeNull();

    fireEvent.click(screen.getByText("重组能"));
    expect(onSelectMethod).toHaveBeenCalledWith("OSC-03");
  });

  it("collapses and expands the analysis sidebar without losing its catalog", () => {
    render(<AnalysisCatalogSidebar analysisCatalog={catalog} selectedId="WFN-01" onSelectMethod={() => {}} />);

    expect(screen.getByTestId("analysis-sidebar")).toBeTruthy();
    fireEvent.click(screen.getByTitle("收起目录面板"));
    expect(screen.queryByTestId("analysis-sidebar")).toBeNull();
    fireEvent.click(screen.getByTitle("展开分析方法目录"));
    expect(screen.getByTestId("analysis-sidebar")).toBeTruthy();
  });

  it("fails closed for empty, invalid, and zero Hartree inputs", async () => {
    const pushNotification = vi.fn();
    const apiSpy = vi.spyOn(molApi, "computeReorganizationEnergy");
    render(<ReorgEnergyCard pushNotification={pushNotification} />);
    fireEvent.click(screen.getByRole("button", { name: "展开四点法计算" }));
    const calculate = screen.getByRole("button", { name: "计算 λ₁ / λ₂ / λtot" });

    fireEvent.click(calculate);
    fireEvent.change(screen.getByPlaceholderText("E(N@N) Hartree"), { target: { value: "not-a-number" } });
    fireEvent.change(screen.getByPlaceholderText("E(N@I) Hartree"), { target: { value: "-1" } });
    fireEvent.change(screen.getByPlaceholderText("E(I@I) Hartree"), { target: { value: "-2" } });
    fireEvent.change(screen.getByPlaceholderText("E(I@N) Hartree"), { target: { value: "0" } });
    fireEvent.click(calculate);

    await waitFor(() => expect(pushNotification).toHaveBeenCalledTimes(2));
    expect(pushNotification).toHaveBeenNthCalledWith(1, "error", "请输入 4 个有效 Hartree 能量值");
    expect(pushNotification).toHaveBeenNthCalledWith(2, "error", "请输入 4 个有效 Hartree 能量值");
    expect(apiSpy).not.toHaveBeenCalled();
  });

  it("computes hole and electron reorganization energies and renders λ₁, λ₂, and λtot", async () => {
    const pushNotification = vi.fn();
    const apiSpy = vi.spyOn(molApi, "computeReorganizationEnergy").mockResolvedValue({
      ok: true,
      carrier: "hole",
      e_n_n: -10,
      e_n_i: -9.8,
      e_i_i: -9.5,
      e_i_n: -9.7,
      lambda1_hartree: 0.2,
      lambda2_hartree: 0.3,
      lambda_total_hartree: 0.5,
      lambda1_ev: 5.44,
      lambda2_ev: 8.16,
      lambda_total_ev: 13.60,
      lambda_total_mev: 13600,
      lambda_total_kcal: 313.4,
    });
    render(<ReorgEnergyCard pushNotification={pushNotification} />);
    fireEvent.click(screen.getByRole("button", { name: "展开四点法计算" }));

    for (const [placeholder, value] of [["E(N@N) Hartree", "-10"], ["E(N@I) Hartree", "-9.8"], ["E(I@I) Hartree", "-9.5"], ["E(I@N) Hartree", "-9.7"]]) {
      fireEvent.change(screen.getByPlaceholderText(placeholder), { target: { value } });
    }
    fireEvent.click(screen.getByRole("button", { name: "计算 λ₁ / λ₂ / λtot" }));
    await waitFor(() => expect(screen.getByText(/λ₁ = 5\.4400 eV/)).toBeTruthy());
    expect(screen.getByText(/λ₂ = 8\.1600 eV/)).toBeTruthy();
    expect(screen.getByText(/λtot = 13\.6000 eV/)).toBeTruthy();
    expect(apiSpy).toHaveBeenCalledWith(expect.objectContaining({ carrier: "hole" }));

    fireEvent.change(screen.getByRole("combobox"), { target: { value: "electron" } });
    fireEvent.click(screen.getByRole("button", { name: "计算 λ₁ / λ₂ / λtot" }));
    await waitFor(() => expect(apiSpy).toHaveBeenCalledTimes(2));
    expect(apiSpy).toHaveBeenLastCalledWith(expect.objectContaining({ carrier: "electron" }));
  });

  it("reports a rejected reorganization-energy API call without rendering stale results", async () => {
    const pushNotification = vi.fn();
    vi.spyOn(molApi, "computeReorganizationEnergy").mockRejectedValue(new Error("backend unavailable"));
    render(<ReorgEnergyCard pushNotification={pushNotification} />);
    fireEvent.click(screen.getByRole("button", { name: "展开四点法计算" }));
    for (const placeholder of ["E(N@N) Hartree", "E(N@I) Hartree", "E(I@I) Hartree", "E(I@N) Hartree"]) {
      fireEvent.change(screen.getByPlaceholderText(placeholder), { target: { value: "-1" } });
    }
    fireEvent.click(screen.getByRole("button", { name: "计算 λ₁ / λ₂ / λtot" }));

    await waitFor(() => expect(pushNotification).toHaveBeenCalledWith("error", "重组能计算失败", "Error: backend unavailable"));
    expect(screen.queryByText(/λ₁ =/)).toBeNull();
  });
});
