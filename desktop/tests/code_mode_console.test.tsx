import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  CODE_MODE_RECIPES,
  CodeModeConsole,
} from "../src/components/common/CodeModeConsole";
import {
  buildParameterizedCall,
  formatRhaiLiteral,
  resolveFunctionParams,
} from "../src/components/common/codeModeCatalog";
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
    params: [
      { name: "method", param_type: "string", default_value: "B3LYP" },
      { name: "basis", param_type: "string", default_value: "6-31G(d)" },
      { name: "charge", param_type: "int", default_value: "0" },
      { name: "mult", param_type: "int", default_value: "1" },
      { name: "optimize", param_type: "bool", default_value: "true" },
    ],
    return_type: "string",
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

describe("codeModeCatalog pure functions", () => {
  it("resolves params from spec.params when present", () => {
    const spec: HostFunctionSpec = {
      name: "export_gjf",
      category: "qc",
      signature:
        "export_gjf(method: string, basis: string, charge: int, mult: int, optimize: bool) -> string",
      summary: "Generate a Gaussian input file (.gjf).",
      mutates: false,
      params: [
        { name: "method", param_type: "string", default_value: "B3LYP" },
        { name: "charge", param_type: "int", default_value: "0" },
      ],
      return_type: "string",
    };
    expect(resolveFunctionParams(spec)).toEqual([
      { name: "method", param_type: "string", default_value: "B3LYP" },
      { name: "charge", param_type: "int", default_value: "0" },
    ]);
  });

  it("falls back to signature parsing when params are missing", () => {
    const spec: HostFunctionSpec = {
      name: "load_preset",
      category: "build",
      signature: "load_preset(id: string) -> map",
      summary: "Replace the active molecule with a built-in preset.",
      mutates: true,
    };
    expect(resolveFunctionParams(spec)).toEqual([
      { name: "id", param_type: "string", default_value: "" },
    ]);
  });

  it("JSON-escapes strings and legalizes int/float/bool literals", () => {
    expect(formatRhaiLiteral("string", 'say "hi"')).toBe('"say \\"hi\\""');
    expect(formatRhaiLiteral("string", "a\nb")).toBe('"a\\nb"');
    expect(formatRhaiLiteral("int", "42")).toBe("42");
    expect(formatRhaiLiteral("int", "not-a-number")).toBe("0");
    expect(formatRhaiLiteral("float", "2.5")).toBe("2.5");
    expect(formatRhaiLiteral("float", "Infinity")).toBe("0.0");
    expect(formatRhaiLiteral("float", "abc")).toBe("0.0");
    expect(formatRhaiLiteral("bool", "true")).toBe("true");
    expect(formatRhaiLiteral("bool", "anything")).toBe("false");
  });

  it("builds a legal Rhai call from parameter values", () => {
    const spec: HostFunctionSpec = {
      name: "export_gjf",
      category: "qc",
      signature:
        "export_gjf(method: string, basis: string, charge: int, mult: int, optimize: bool) -> string",
      summary: "Generate a Gaussian input file (.gjf).",
      mutates: false,
      params: [
        { name: "method", param_type: "string", default_value: "B3LYP" },
        { name: "basis", param_type: "string", default_value: "6-31G(d)" },
        { name: "charge", param_type: "int", default_value: "0" },
        { name: "mult", param_type: "int", default_value: "1" },
        { name: "optimize", param_type: "bool", default_value: "true" },
      ],
      return_type: "string",
    };
    expect(buildParameterizedCall(spec, { method: "PBE0", charge: "-1" })).toBe(
      'export_gjf("PBE0", "6-31G(d)", -1, 1, true)'
    );
  });
});

describe("CodeModeConsole parameterized form", () => {
  beforeEach(() => {
    vi.spyOn(molApi, "getAiDoctor").mockResolvedValue(mockDoctor());
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("configures export_gjf, edits a parameter, previews, and inserts a call", async () => {
    render(<CodeModeConsole />);
    fireEvent.click(screen.getByText("API Catalog"));
    await waitFor(() => expect(screen.getByText("export_gjf")).toBeTruthy());

    fireEvent.click(screen.getByLabelText("Configure export_gjf"));

    // Pre-filled defaults render the expected preview.
    await waitFor(() => {
      expect(screen.getByLabelText("Call preview export_gjf").textContent).toBe(
        'export_gjf("B3LYP", "6-31G(d)", 0, 1, true)'
      );
    });

    // Edit the method string and charge int.
    fireEvent.change(screen.getByLabelText("Parameter export_gjf method"), {
      target: { value: "PBE0" },
    });
    fireEvent.change(screen.getByLabelText("Parameter export_gjf charge"), {
      target: { value: "-1" },
    });

    expect(screen.getByLabelText("Call preview export_gjf").textContent).toBe(
      'export_gjf("PBE0", "6-31G(d)", -1, 1, true)'
    );

    fireEvent.click(screen.getByLabelText("Insert Call export_gjf"));
    const textarea = screen.getByLabelText(
      "Rhai Script Input"
    ) as HTMLTextAreaElement;
    expect(textarea.value).toContain('export_gjf("PBE0", "6-31G(d)", -1, 1, true)');
  });

  it("runs a configured call and records it in history", async () => {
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
    fireEvent.click(screen.getByText("API Catalog"));
    await waitFor(() => expect(screen.getByText("export_gjf")).toBeTruthy());
    fireEvent.click(screen.getByLabelText("Configure export_gjf"));
    fireEvent.click(screen.getByLabelText("Run Call export_gjf"));

    await waitFor(() => {
      expect(screen.getByLabelText("Code Mode Output").textContent).toContain(
        "C6H6"
      );
    });
    expect(spy).toHaveBeenCalledTimes(1);
    expect(spy.mock.calls[0][0]).toBe('export_gjf("B3LYP", "6-31G(d)", 0, 1, true)');

    // The run landed in history.
    fireEvent.click(screen.getByLabelText("Toggle run history"));
    await waitFor(() => {
      expect(screen.getByLabelText("Run history list").children.length).toBe(1);
    });
  });
});

describe("CodeModeConsole run history", () => {
  beforeEach(() => {
    vi.spyOn(molApi, "getAiDoctor").mockResolvedValue(mockDoctor());
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("records successful and failed runs, supports Load and Clear History", async () => {
    vi.spyOn(molApi, "evalCodeMode")
      .mockResolvedValueOnce({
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
      })
      .mockResolvedValueOnce({
        ok: false,
        diagnostic: {
          code: "EVAL_SYNTAX_ERROR",
          message: "parse error",
          line: 1,
          column: 2,
          how_to_fix: "Fix the syntax.",
          logs: [],
        },
      });

    render(<CodeModeConsole />);
    fireEvent.click(screen.getByText("Run Script"));
    await waitFor(() => {
      expect(screen.getByLabelText("Code Mode Output").textContent).toContain(
        "C6H6"
      );
    });

    // Second run fails with a structured diagnostic.
    fireEvent.change(screen.getByLabelText("Rhai Script Input"), {
      target: { value: "let x = ;" },
    });
    fireEvent.click(screen.getByText("Run Script"));
    await waitFor(() => {
      expect(screen.getByRole("alert").textContent).toContain(
        "EVAL_SYNTAX_ERROR"
      );
    });

    fireEvent.click(screen.getByLabelText("Toggle run history"));
    await waitFor(() => {
      expect(screen.getByLabelText("Run history list").children.length).toBe(2);
    });

    // Newest-first: [failed, success]. Load the older (success) entry back.
    const loadButtons = screen.getAllByLabelText(/^Load history /);
    expect(loadButtons.length).toBe(2);
    fireEvent.click(loadButtons[1]);
    expect(
      (screen.getByLabelText("Rhai Script Input") as HTMLTextAreaElement).value
    ).toContain("mol_name()");

    fireEvent.click(screen.getByText("Clear History"));
    expect(screen.getByText("No runs recorded yet.")).toBeTruthy();
  });
});
