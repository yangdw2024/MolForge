// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { OpvDimerBlendPanel } from "../src/components/editor/opv/OpvDimerBlendPanel";
import { molApi } from "../src/services/api";
import type { BlendBoxReport, DimerBuildReport, DocumentSummary } from "../src/types/studio";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const SAMPLE_DIMER_REPORT: DimerBuildReport = {
  donor_name: "PM6",
  acceptor_name: "Y6",
  donor_atoms: 84,
  acceptor_atoms: 101,
  plane_separation_ang: 3.5,
  com_distance_ang: 3.62,
  min_intermolecular_distance_ang: 3.12,
  twist_deg: 20.0,
};

const SAMPLE_BOX_REPORT: BlendBoxReport = {
  box_length_ang: 42.5,
  box_length_nm: 4.25,
  target_density_g_cm3: 0.4,
  effective_density_g_cm3: 0.398,
  total_molecules: 6,
  total_atoms: 552,
  components: [
    { name: "PM6", resname: "DON", count: 3, atoms_per_molecule: 84 },
    { name: "Y6", resname: "ACC", count: 3, atoms_per_molecule: 100 },
  ],
};

const passthroughRunTask = async <T,>(_label: string, fn: () => Promise<T>): Promise<T> => fn();

describe("OpvDimerBlendPanel", () => {
  it("builds a 3D dimer with user parameters, renders report, and switches layout to split", async () => {
    const dimerSpy = vi.spyOn(molApi, "opvBuildDimer3D").mockResolvedValue({
      ok: true,
      report: SAMPLE_DIMER_REPORT,
      document: {} as DocumentSummary,
    });
    const onBusyChange = vi.fn();
    const onError = vi.fn();
    const onLayoutModeChange = vi.fn();

    render(
      <OpvDimerBlendPanel
        busy={false}
        onBusyChange={onBusyChange}
        onError={onError}
        runTask={passthroughRunTask}
        onLayoutModeChange={onLayoutModeChange}
      />
    );

    fireEvent.change(screen.getByPlaceholderText("可选：受体母核名 (如 Y6, IT-4F)"), {
      target: { value: "Y6" },
    });
    fireEvent.click(screen.getByRole("button", { name: "生成 3D π-π 二聚体并同步至双视口" }));

    await waitFor(() => {
      expect(screen.getByText(/实际平面间距 3\.5 Å/)).toBeTruthy();
    });

    expect(dimerSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        d_pi_ang: 3.45,
        slip_x_ang: 0.5,
        slip_y_ang: 0.0,
        twist_deg: 15.0,
        acceptor_scaffold: "Y6",
      })
    );
    expect(onLayoutModeChange).toHaveBeenCalledWith("split");
    expect(onBusyChange).toHaveBeenCalledWith(true);
    expect(onBusyChange).toHaveBeenLastCalledWith(false);
    expect(onError).toHaveBeenCalledWith(null);
  });

  it("builds a 3D periodic blend box, renders cell dimensions, and switches layout to 3d", async () => {
    const boxSpy = vi.spyOn(molApi, "opvBuildBlendBox3D").mockResolvedValue({
      ok: true,
      report: SAMPLE_BOX_REPORT,
      document: {} as DocumentSummary,
    });
    const onLayoutModeChange = vi.fn();

    render(
      <OpvDimerBlendPanel
        busy={false}
        onBusyChange={vi.fn()}
        onError={vi.fn()}
        runTask={passthroughRunTask}
        onLayoutModeChange={onLayoutModeChange}
      />
    );

    fireEvent.change(
      screen.getByPlaceholderText("可选：组分 B SMILES（留空自动读取聚合物工坊 Monomer B 槽）"),
      { target: { value: "c1ccccc1" } }
    );
    fireEvent.click(screen.getByRole("button", { name: "构建 3D 周期共混晶胞盒" }));

    await waitFor(() => {
      expect(screen.getByText(/42\.50 Å/)).toBeTruthy();
    });

    expect(boxSpy).toHaveBeenCalledWith({
      count_a: 2,
      count_b: 2,
      target_density_g_cm3: 0.35,
      partner_smiles: "c1ccccc1",
    });
    expect(screen.getByText(/0\.398 g\/cm³/)).toBeTruthy();
    expect(onLayoutModeChange).toHaveBeenCalledWith("3d");
  });

  it("forwards API failures to onError and always resets busy to false", async () => {
    vi.spyOn(molApi, "opvBuildDimer3D").mockRejectedValue(new Error("d_pi_ang must be positive"));
    const onBusyChange = vi.fn();
    const onError = vi.fn();

    render(
      <OpvDimerBlendPanel
        busy={false}
        onBusyChange={onBusyChange}
        onError={onError}
        runTask={passthroughRunTask}
        onLayoutModeChange={vi.fn()}
      />
    );

    fireEvent.click(screen.getByRole("button", { name: "生成 3D π-π 二聚体并同步至双视口" }));

    await waitFor(() => {
      expect(onError).toHaveBeenCalledWith("d_pi_ang must be positive");
    });
    expect(onBusyChange).toHaveBeenLastCalledWith(false);
  });

  it("disables both build buttons when busy is true", () => {
    render(
      <OpvDimerBlendPanel
        busy={true}
        onBusyChange={vi.fn()}
        onError={vi.fn()}
        runTask={vi.fn()}
        onLayoutModeChange={vi.fn()}
      />
    );

    expect(
      (screen.getByRole("button", { name: "生成 3D π-π 二聚体并同步至双视口" }) as HTMLButtonElement)
        .disabled
    ).toBe(true);
    expect(
      (screen.getByRole("button", { name: "构建 3D 周期共混晶胞盒" }) as HTMLButtonElement).disabled
    ).toBe(true);
  });
});
