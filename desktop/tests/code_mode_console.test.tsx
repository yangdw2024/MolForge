import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  CODE_MODE_RECIPES,
  CodeModeConsole,
} from "../src/components/common/CodeModeConsole";
import { molApi, type HostFunctionSpec } from "../src/services/api";

const CATALOG: HostFunctionSpec[] = [
  {
    name: "atom_count",
    category: "inspect",
    signature: "atom_count() -> int",
    summary: "Total number of atoms in the active molecule.",
    mutates: false,
  },
  {
    name: "load_preset",
    category: "build",
    signature: "load_preset(id: string) -> map",
    summary: "Replace the active molecule with a built-in preset.",
    mutates: true,
  },
  {
    name: "export_gjf",
    category: "qc",
    signature:
      "export_gjf(method: string, basis: string, charge: int, mult: int, optimize: bool) -> string",
    summary: "Generate a Gaussian input file (.gjf).",
    mutates: false,
  },
];

function mockDoctor() {
  return {
    name: "molforge-studio",
    version: "0.26.0",
    build: { git_head: "abc", target: "x86_64", profile: "dev", rustc: "1.83" },
    mcp: {
      protocols: ["2024-11-05"],
      framing: ["newline"],
      code_mode: {
        tool: "molforge_eval",
        engine: "rhai",
        default_max_operations: 500000,
        hard_max_operations: 2000000,
        host_function_count: 33,
        host_functions: ["atom_count", "load_preset", "export_gjf"],
      },
    },
    engines: [],
    code_mode_catalog: CATALOG,
  };
}

describe("CodeModeConsole", () => {
  beforeEach(() => {
    vi.spyOn(molApi, "getAiDoctor").mockResolvedValue(mockDoctor());
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("switches built-in Rhai recipes and runs evalCodeMode", async () => {
    const spy = vi.spyOn(molApi, "evalCodeMode").mockResolvedValueOnce({
      ok: true,
      value: { formula: "C6H6", rings: 1 },
      logs: ["checked benzene"],
      operations_cap: 500000,
      active_molecule: {
        name: "Benzene",
        formula: "C6H6",
        atom_count: 12,
        bond_count: 12,
      },
    });
    const onMutated = vi.fn();

    render(<CodeModeConsole onDocumentMutated={onMutated} />);
    fireEvent.click(screen.getByText(CODE_MODE_RECIPES[1].label));
    expect(
      (screen.getByLabelText("Rhai Script Input") as HTMLTextAreaElement).value
    ).toContain("declash_2d");

    fireEvent.click(screen.getByText("Run Script"));

    await waitFor(() => {
      expect(screen.getByLabelText("Code Mode Output").textContent).toContain(
        "C6H6"
      );
    });
    expect(screen.getByText(/Benzene \(C6H6\)/)).toBeTruthy();
    expect(screen.getByLabelText("Code Mode Logs").textContent).toContain(
      "checked benzene"
    );
    expect(onMutated).toHaveBeenCalledTimes(1);
    spy.mockRestore();
  });

  it("renders structured Rhai diagnostic with line number and how_to_fix", async () => {
    const spy = vi.spyOn(molApi, "evalCodeMode").mockResolvedValueOnce({
      ok: false,
      diagnostic: {
        code: "EVAL_FUEL_EXCEEDED",
        message: "Too many operations",
        line: 3,
        column: 5,
        how_to_fix: "Reduce loop iterations.",
        logs: [],
      },
    });

    render(<CodeModeConsole />);
    fireEvent.click(screen.getByText("Run Script"));

    await waitFor(() => {
      expect(screen.getByRole("alert").textContent).toContain(
        "EVAL_FUEL_EXCEEDED (line 3)"
      );
    });
    expect(screen.getByRole("alert").textContent).toContain(
      "Reduce loop iterations."
    );
    spy.mockRestore();
  });

  it("loads and renders the API catalog from /api/ai/doctor", async () => {
    render(<CodeModeConsole />);

    expect(screen.queryByText("atom_count")).toBeNull();
    fireEvent.click(screen.getByText("API Catalog"));

    await waitFor(() => {
      expect(screen.getByText("atom_count")).toBeTruthy();
    });
    expect(screen.getByText("export_gjf")).toBeTruthy();
    expect(screen.getByText("load_preset")).toBeTruthy();
  });

  it("filters the catalog by keyword and inserts a call template on click", async () => {
    render(<CodeModeConsole />);
    fireEvent.click(screen.getByText("API Catalog"));
    await waitFor(() => expect(screen.getByText("atom_count")).toBeTruthy());

    fireEvent.change(screen.getByLabelText("Filter API functions"), {
      target: { value: "gaussian" },
    });

    await waitFor(() => {
      expect(screen.getByText("export_gjf")).toBeTruthy();
      expect(screen.queryByText("atom_count")).toBeNull();
    });

    fireEvent.click(screen.getByLabelText("Insert export_gjf"));
    const textarea = screen.getByLabelText(
      "Rhai Script Input"
    ) as HTMLTextAreaElement;
    expect(textarea.value).toContain("export_gjf(method, basis, charge, mult, optimize)");
  });

  it("runs the current script on Ctrl+Enter", async () => {
    const spy = vi.spyOn(molApi, "evalCodeMode").mockResolvedValueOnce({
      ok: true,
      value: { formula: "C6H6" },
      logs: [],
      operations_cap: 500000,
      active_molecule: {
        name: "Benzene",
        formula: "C6H6",
        atom_count: 12,
        bond_count: 12,
      },
    });

    render(<CodeModeConsole />);
    fireEvent.keyDown(screen.getByLabelText("Rhai Script Input"), {
      key: "Enter",
      ctrlKey: true,
    });

    await waitFor(() => {
      expect(screen.getByLabelText("Code Mode Output").textContent).toContain(
        "C6H6"
      );
    });
    expect(spy).toHaveBeenCalledTimes(1);
  });
});
