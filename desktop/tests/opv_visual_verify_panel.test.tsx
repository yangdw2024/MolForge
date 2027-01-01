// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { OpvVisualVerifyPanel } from "../src/components/editor/opv/OpvVisualVerifyPanel";
import { molApi } from "../src/services/api";
import type { DocumentSummary, VisualVerifyReport } from "../src/types/studio";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const SAMPLE_REPORT: VisualVerifyReport = {
  ok: true,
  backend_used: "builtin_opv_scaffold",
  contract: {
    schema: "opv.molecule.v1",
    source: {
      doi: "10.1016/j.joule.2019.01.004",
      title: "Y6 Acceptor",
      extraction_method: "builtin_opv_scaffold",
      confidence: 0.98,
    },
    molecule: {
      name: "Y6",
      role: "acceptor",
      smiles: "c1ccccc1",
      charge: 0,
      multiplicity: 1,
    },
    device_metrics: {
      blend_partner: "PM6",
      pce_pct: 18.2,
    },
  },
  formula: "C82H86F4N8O2S5",
  molecular_weight: 1451.94,
  num_atoms: 101,
  num_bonds: 112,
  ring_atom_count: 42,
  chemistry_validation: { valid: true, warnings: [] },
  lint_report: {
    ok: true,
    issues: [],
    error_count: 0,
    warning_count: 0,
    clash_count: 0,
    median_bond_len: 1.4,
    ring_atom_count: 42,
  },
  preview_2d: {
    atoms: [
      { index: 0, symbol: "C", atomic_num: 6, x2: 0, y2: 0, color: [0.3, 0.3, 0.3] },
      { index: 1, symbol: "C", atomic_num: 6, x2: 1.4, y2: 0, color: [0.3, 0.3, 0.3] },
    ],
    bonds: [{ i: 0, j: 1, order: 1, aromatic: false }],
  },
  diagnostic: "All 5 gates & 16 OSC rules passed",
};

describe("OpvVisualVerifyPanel", () => {
  it("toggles polymer n=1 repeat-unit and random-terpolymer fields based on polymerClass", () => {
    render(
      <OpvVisualVerifyPanel
        busy={false}
        onBusyChange={vi.fn()}
        onError={vi.fn()}
        runTask={vi.fn()}
      />
    );

    expect(screen.queryByPlaceholderText("n=1 H-封端重复单元 repeat_unit_smiles")).toBeNull();
    expect(screen.queryByPlaceholderText("第二单元 unit2_smiles")).toBeNull();

    const polymerSelect = screen.getByDisplayValue("小分子 (Small Molecule)");
    fireEvent.change(polymerSelect, { target: { value: "homopolymer" } });
    expect(screen.getByPlaceholderText("n=1 H-封端重复单元 repeat_unit_smiles")).toBeTruthy();
    expect(screen.queryByPlaceholderText("第二单元 unit2_smiles")).toBeNull();

    fireEvent.change(polymerSelect, { target: { value: "random_terpolymer" } });
    expect(screen.getByPlaceholderText("n=1 H-封端重复单元 repeat_unit_smiles")).toBeTruthy();
    expect(screen.getByPlaceholderText("第二单元 unit2_smiles")).toBeTruthy();
    expect(screen.getByPlaceholderText("单元1摩尔比 0.80")).toBeTruthy();
  });

  it("runs visual verification preview via molApi.opvOcsrExtract and displays report + JSON payload", async () => {
    const extractSpy = vi.spyOn(molApi, "opvOcsrExtract").mockResolvedValue({
      ok: true,
      applied: false,
      report: SAMPLE_REPORT,
      document: {} as DocumentSummary,
    });
    const onBusyChange = vi.fn();
    const onError = vi.fn();

    render(
      <OpvVisualVerifyPanel
        busy={false}
        onBusyChange={onBusyChange}
        onError={onError}
        runTask={vi.fn()}
      />
    );

    fireEvent.click(screen.getByRole("button", { name: "视觉核验预览" }));

    await waitFor(() => {
      expect(screen.getByText("5-Gate & Linter PASS")).toBeTruthy();
    });

    expect(extractSpy).toHaveBeenCalledTimes(1);
    expect(extractSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        hint_name: "Y6",
        role: "acceptor",
        apply: false,
      })
    );
    expect(screen.getByText(/C82H86F4N8O2S5 · 1451\.94 Da/)).toBeTruthy();
    const textarea = screen.getByPlaceholderText(
      '{"schema": "opv.molecule.v1", ...}'
    ) as HTMLTextAreaElement;
    expect(textarea.value).toContain('"schema": "opv.molecule.v1"');
    expect(onBusyChange).toHaveBeenCalledWith(true);
    expect(onBusyChange).toHaveBeenLastCalledWith(false);
    expect(onError).toHaveBeenCalledWith(null);
  });

  it("reports parse error via onError when importing invalid contract JSON", async () => {
    const importSpy = vi.spyOn(molApi, "opvImportMolecule");
    const onError = vi.fn();

    render(
      <OpvVisualVerifyPanel
        busy={false}
        onBusyChange={vi.fn()}
        onError={onError}
        runTask={vi.fn()}
      />
    );

    const textarea = screen.getByPlaceholderText('{"schema": "opv.molecule.v1", ...}');
    fireEvent.change(textarea, { target: { value: "{invalid json" } });
    fireEvent.click(screen.getByRole("button", { name: "从下方 JSON 导入画布" }));

    await waitFor(() => {
      expect(onError).toHaveBeenCalledWith(expect.stringMatching(/JSON|Unexpected|Expected/i));
    });
    expect(importSpy).not.toHaveBeenCalled();
  });

  it("disables primary action buttons while busy is true", () => {
    render(
      <OpvVisualVerifyPanel
        busy={true}
        onBusyChange={vi.fn()}
        onError={vi.fn()}
        runTask={vi.fn()}
      />
    );

    expect(
      (screen.getByRole("button", { name: "视觉核验预览" }) as HTMLButtonElement).disabled
    ).toBe(true);
    expect(
      (screen.getByRole("button", { name: "确认无误并载入主画布" }) as HTMLButtonElement).disabled
    ).toBe(true);
    expect(
      (screen.getByRole("button", { name: "导出当前分子 opv.molecule.v1" }) as HTMLButtonElement)
        .disabled
    ).toBe(true);
  });
});
