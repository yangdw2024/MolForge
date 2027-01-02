import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import {
  OpvOrchestratorPanel,
  type OpvOrchestratorPanelProps,
} from "../src/components/editor/opv/OpvOrchestratorPanel";
import { molApi } from "../src/services/api";

function renderPanel(overrides: Partial<OpvOrchestratorPanelProps> = {}) {
  const props: OpvOrchestratorPanelProps = {
    moleculeName: "Y6_dimer",
    busy: false,
    onBusyChange: vi.fn(),
    onError: vi.fn(),
    manualSmiles: "c1ccccc1",
    mdOutDir: "/tmp/opv_run_bundle",
    onMdOutDirChange: vi.fn(),
    mdEngine: "dynamol",
    onMdEngineChange: vi.fn(),
    qcCouplings: null,
    externalItpText: "",
    thinFilm3dc: false,
    hpcScheduler: "",
    energygrps: [],
    freezegrps: [],
    evapZNm: null,
    onClearEvapParams: vi.fn(),
    ...overrides,
  };
  return { ...render(<OpvOrchestratorPanel {...props} />), props };
}

describe("OpvOrchestratorPanel", () => {
  beforeEach(() => {
    window.localStorage.clear();
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("previews 9-engine QC input cards and toggles busy state", async () => {
    const spy = vi.spyOn(molApi, "exportQcInput").mockResolvedValue({
      ok: true,
      engine: "calchem",
      content: "% CalChem input\nB3LYP/def2-SVP\n",
    });

    const { props } = renderPanel();
    fireEvent.click(screen.getByRole("button", { name: "预览输入卡" }));

    await waitFor(() => {
      expect(spy).toHaveBeenCalledWith("calchem", undefined, "B3LYP", "def2-SVP");
    });

    const preview = screen.getByPlaceholderText(/预览输入卡/) as HTMLTextAreaElement;
    expect(preview.value).toContain("% CalChem input");
    expect(props.onBusyChange).toHaveBeenNthCalledWith(1, true);
    expect(props.onBusyChange).toHaveBeenLastCalledWith(false);
    expect(props.onError).toHaveBeenCalledWith(null);
  });

  it("exports dynamol.run_bundle.v1 with evaporation parameters and renders SHA-256 chain", async () => {
    const spy = vi.spyOn(molApi, "opvExportMdBundle").mockResolvedValue({
      ok: true,
      result: {
        schema: "dynamol.run_bundle.v1",
        engine: "dynamol",
        bundle_dir: "/tmp/opv_run_bundle",
        molnova_scene_path: "/tmp/opv_run_bundle/outputs/molnova_scene.json",
        provenance_path: "/tmp/opv_run_bundle/provenance.json",
        files: ["frame.gro", "system.top", "md.mdp", "bundle.json"],
        parameter_provenance: "GAFF2 + QC RB",
        dihedrals_count: 14,
        pairs_count: 28,
        sha256_chain: {
          smiles_or_2d_sha256: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
          conformer_3d_xyz_sha256: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
          forcefield_itp_sha256: "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc",
          mdp_sha256: "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd",
        },
      },
    });

    const { props } = renderPanel({
      thinFilm3dc: true,
      energygrps: ["DONOR", "ACCEPTOR"],
      freezegrps: ["SUBSTRATE"],
      evapZNm: 6.25,
      hpcScheduler: "slurm",
    });

    expect(screen.getByText("3dc=on")).toBeTruthy();
    expect(screen.getByText("evap_z=6.250 nm")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "清除蒸发参数" }));
    expect(props.onClearEvapParams).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole("button", { name: /一键导出 dynamol\.run_bundle\.v1/ }));

    await waitFor(() => {
      expect(spy).toHaveBeenCalledWith(
        expect.objectContaining({
          out_dir: "/tmp/opv_run_bundle",
          engine: "dynamol",
          thin_film_3dc: true,
          energygrps: ["DONOR", "ACCEPTOR"],
          freezegrps: ["SUBSTRATE"],
          evap_z_nm: 6.25,
          hpc_scheduler: "slurm",
          source_smiles: "c1ccccc1",
        })
      );
    });

    expect(await screen.findByText(/已落盘 dynamol\.run_bundle\.v1 \(4 个文件/)).toBeTruthy();
    expect(screen.getByText(/参数溯源: GAFF2 \+ QC RB/)).toBeTruthy();
  });

  it("fails closed with error message when output directory is blank", () => {
    const exportSpy = vi.spyOn(molApi, "opvExportMdBundle");
    const handoffSpy = vi.spyOn(molApi, "opvHandoff");
    const { props } = renderPanel({ mdOutDir: "   " });

    fireEvent.click(screen.getByRole("button", { name: /一键导出 dynamol\.run_bundle\.v1/ }));
    expect(props.onError).toHaveBeenCalledWith(
      expect.stringContaining("请填写本地绝对输出目录路径")
    );
    expect(exportSpy).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: /移交 MolNova/ }));
    expect(props.onError).toHaveBeenCalledWith(
      expect.stringContaining("请先填写本地绝对工作目录")
    );
    expect(handoffSpy).not.toHaveBeenCalled();
  });

  it("executes ecosystem handoff and displays target CLI command", async () => {
    const spy = vi.spyOn(molApi, "opvHandoff").mockResolvedValue({
      ok: true,
      result: {
        ok: true,
        target: "molnova",
        executable_detected: false,
        executable_path: null,
        launched: false,
        artifact_path: "/tmp/opv_run_bundle/outputs/molnova_scene.json",
        cli_command: "molnova --scene /tmp/opv_run_bundle/outputs/molnova_scene.json",
      },
    });

    renderPanel();
    fireEvent.click(screen.getByRole("button", { name: /移交 MolNova/ }));

    await waitFor(() => {
      expect(spy).toHaveBeenCalledWith({
        target: "molnova",
        out_dir: "/tmp/opv_run_bundle",
        launch: true,
      });
    });

    expect(
      await screen.findByText("molnova --scene /tmp/opv_run_bundle/outputs/molnova_scene.json")
    ).toBeTruthy();
  });
});
