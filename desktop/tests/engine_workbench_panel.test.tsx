// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { EngineWorkbenchPanel, type EngineWorkbenchPanelProps } from "../src/components/analysis/EngineWorkbenchPanel";
import { molApi } from "../src/services/api";

const engines = [
  { id: "calchem", name: "CalChem", available: true, executable_path: null, version_hint: "", sha256: null, diagnostic: "" },
  { id: "xtb", name: "xTB", available: true, executable_path: null, version_hint: "", sha256: null, diagnostic: "" },
  { id: "orca", name: "ORCA", available: true, executable_path: null, version_hint: "", sha256: null, diagnostic: "" },
  { id: "gaussian", name: "Gaussian", available: false, executable_path: null, version_hint: "", sha256: null, diagnostic: "" },
  { id: "multiwfn", name: "Multiwfn", available: true, executable_path: null, version_hint: "", sha256: null, diagnostic: "" },
  { id: "gromacs", name: "GROMACS", available: true, executable_path: null, version_hint: "", sha256: null, diagnostic: "" },
];

function renderPanel(overrides: Partial<EngineWorkbenchPanelProps> = {}) {
  const props: EngineWorkbenchPanelProps = {
    enginesStatus: engines,
    calchemBasisSets: ["sto-3g", "6-31g"],
    calchemResult: null,
    multiwfnResult: null,
    gromacsResult: null,
    summaryName: "Y6",
    onCalchemResult: vi.fn(),
    onMultiwfnResult: vi.fn(),
    onGromacsResult: vi.fn(),
    refreshScene: vi.fn().mockResolvedValue(undefined),
    submitBackgroundJob: vi.fn().mockResolvedValue(undefined),
    setRoute: vi.fn(),
    pushNotification: vi.fn(),
    ...overrides,
  };
  return { ...render(<EngineWorkbenchPanel {...props} />), props };
}

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("EngineWorkbenchPanel", () => {
  beforeEach(() => {
    window.molforgeDesktop = undefined;
  });

  it("renders availability badges and switches across all five engine tabs", () => {
    renderPanel();

    expect(screen.getByTestId("engine-tab-calchem")).toBeTruthy();
    expect(screen.getByText("CalChem 从头算")).toBeTruthy();
    fireEvent.click(screen.getByTestId("engine-tab-xtb"));
    expect(screen.getByText("立即执行 xTB 几何优化")).toBeTruthy();
    fireEvent.click(screen.getByTestId("engine-tab-orca_g16"));
    expect(screen.getByText(/ORCA 6\.1\.1/)).toBeTruthy();
    fireEvent.click(screen.getByTestId("engine-tab-multiwfn"));
    expect(screen.getByText("调用 Multiwfn.exe 实算")).toBeTruthy();
    fireEvent.click(screen.getByTestId("engine-tab-gromacs"));
    expect(screen.getByText("生成 .mdp 与 gmx.exe 运行脚本")).toBeTruthy();
  });

  it("runs CalChem with typed parameters, renders the result, and resets busy", async () => {
    const result = { ok: true, mode: "sp" as const, converged: true, total_energy_hartree: -40.123456, homo_ev: -6.1, lumo_ev: -2.2, n_ao: 42 };
    vi.spyOn(molApi, "runCalchem").mockResolvedValue(result);
    const onCalchemResult = vi.fn();
    const rendered = renderPanel({ onCalchemResult });
    const { props } = rendered;

    fireEvent.click(screen.getByTestId("run-calchem-sp-btn"));
    await waitFor(() => expect(onCalchemResult).toHaveBeenCalledWith(result));

    expect(molApi.runCalchem).toHaveBeenCalledWith({ mode: "sp", method: "rhf", basis: "sto-3g" });
    rendered.rerender(<EngineWorkbenchPanel {...props} calchemResult={result} />);
    expect((screen.getByTestId("run-calchem-sp-btn") as HTMLButtonElement).disabled).toBe(false);
    expect(screen.getByText(/-40\.123456 Eh/)).toBeTruthy();
    expect(props.pushNotification).toHaveBeenCalledWith("success", "CalChem SCF 计算完成", "E = -40.123456 Hartree");
  });

  it("runs GROMACS and Multiwfn, then switches generated GROMACS files", async () => {
    const gromacs = { ok: true, gmx_available: true, gmx_path: "gmx", files: { "minim.mdp": "nsteps = 100", "run.ps1": "gmx mdrun" } };
    const multiwfn = { ok: true, analysis_id: "WFN-12", input_file: "promolecular", metrics: { s: 1 }, plot_x: [0], plot_y: [1], x_label: "x", y_label: "y", message: "NCI done", stdout_tail: "done" };
    vi.spyOn(molApi, "generateGromacs").mockResolvedValue(gromacs);
    vi.spyOn(molApi, "runMultiwfn").mockResolvedValue(multiwfn);
    const onGromacsResult = vi.fn();
    const onMultiwfnResult = vi.fn();
    const rendered = renderPanel({ onGromacsResult, onMultiwfnResult });

    fireEvent.click(screen.getByTestId("engine-tab-gromacs"));
    fireEvent.click(screen.getByRole("button", { name: "生成 .mdp 与 gmx.exe 运行脚本" }));
    await waitFor(() => expect(onGromacsResult).toHaveBeenCalledWith(gromacs));
    rendered.rerender(<EngineWorkbenchPanel {...rendered.props} gromacsResult={gromacs} />);
    expect(screen.getByText("nsteps = 100")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "run.ps1" }));
    expect(screen.getByText("gmx mdrun")).toBeTruthy();

    fireEvent.click(screen.getByTestId("engine-tab-multiwfn"));
    fireEvent.click(screen.getByTestId("run-multiwfn-doc-btn"));
    await waitFor(() => expect(onMultiwfnResult).toHaveBeenCalledWith(multiwfn, expect.objectContaining({ status: "completed" })));
    rendered.rerender(<EngineWorkbenchPanel {...rendered.props} multiwfnResult={multiwfn} />);
    expect(screen.getByText(/NCI done/)).toBeTruthy();
  });

  it("fails closed on rejected xTB and resets busy with an error notification", async () => {
    vi.spyOn(molApi, "runXtb").mockRejectedValue(new Error("xtb unavailable"));
    const pushNotification = vi.fn();
    renderPanel({ pushNotification });

    fireEvent.click(screen.getByTestId("engine-tab-xtb"));
    fireEvent.click(screen.getByTestId("run-xtb-opt-btn"));
    await waitFor(() => expect(pushNotification).toHaveBeenCalledWith("error", "GFN2-xTB 优化失败", "Error: xtb unavailable"));
    expect((screen.getByTestId("run-xtb-opt-btn") as HTMLButtonElement).disabled).toBe(false);
  });
});
