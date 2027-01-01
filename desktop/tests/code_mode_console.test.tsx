import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  CODE_MODE_RECIPES,
  CodeModeConsole,
} from "../src/components/common/CodeModeConsole";
import {
  CODE_MODE_HISTORY_SCHEMA,
  CODE_MODE_HISTORY_STORAGE_KEY,
  CODE_MODE_PARAM_FILE_MAX_BYTES,
  buildExportSdfSubsetScript,
  buildLoadSdfRecordScript,
  buildParameterizedCall,
  escapeCsvCell,
  extractTableModel,
  extractTabularRows,
  filterHistoryEntries,
  filterTableRows,
  formatRhaiLiteral,
  formatTableCell,
  isMultilineParam,
  loadPersistedHistory,
  multilineParamFileAccept,
  parseHistoryPack,
  resolveFunctionParams,
  savePersistedHistory,
  serializeHistoryPack,
  serializeOutputCsv,
  serializeOutputJsonl,
  serializeTableCsv,
  serializeTableJsonl,
  sortTableRows,
  validateMultilineParamFile,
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
  {
    name: "import_xyz",
    category: "build",
    signature: "import_xyz(text: string, name: string) -> map",
    summary: "Import a molecule from XYZ text.",
    mutates: true,
    params: [
      { name: "text", param_type: "string", default_value: "" },
      { name: "name", param_type: "string", default_value: "Imported" },
    ],
    return_type: "map",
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
        host_function_count: 35,
        host_functions: ["atom_count", "load_preset", "export_gjf", "screen_sdf"],
      },
    },
    engines: [],
    code_mode_catalog: CATALOG,
  };
}

describe("CodeModeConsole", () => {
  beforeEach(() => {
    window.localStorage.clear();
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

  it("loads only valid screen_sdf rows and preserves the table output", async () => {
    const evalSpy = vi.spyOn(molApi, "evalCodeMode");
    evalSpy.mockResolvedValueOnce({
      ok: true,
      value: {
        rows: [
          { index: 1, name: "Benzene", ok: true },
          { index: 2, name: "Water", ok: true },
          { index: 3, name: "Broken", ok: false },
        ],
      },
      logs: [],
    });
    evalSpy.mockResolvedValueOnce({ ok: true, result: true, value: true, logs: [] });
    const onMutated = vi.fn();

    render(<CodeModeConsole onDocumentMutated={onMutated} />);
    fireEvent.change(screen.getByLabelText("Rhai Script Input"), {
      target: { value: "screen_sdf(payload, 50)" },
    });
    fireEvent.click(screen.getByText("Run Script"));

    await waitFor(() => {
      expect(screen.getByLabelText("Code Mode Output Table")).toBeTruthy();
      expect(screen.getByLabelText("Load record #2 to canvas")).toBeTruthy();
    });
    expect(screen.queryByLabelText("Load record #3 to canvas")).toBeNull();

    fireEvent.click(screen.getByLabelText("Load record #2 to canvas"));
    await waitFor(() => {
      expect(evalSpy).toHaveBeenNthCalledWith(2, {
        script: "load_sdf_record(payload, 2)",
      });
      expect(onMutated).toHaveBeenCalledTimes(2);
      expect(screen.getByText("Loaded record #2 (Water) to canvas")).toBeTruthy();
    });
    expect(screen.getByLabelText("Code Mode Output Table")).toBeTruthy();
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
    window.localStorage.clear();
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
    window.localStorage.clear();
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

  it("persists run history in localStorage across unmount and remount", async () => {
    vi.spyOn(molApi, "evalCodeMode").mockResolvedValueOnce({
      ok: true,
      value: { formula: "C8H10N4O2" },
      logs: [],
      operations_cap: 500000,
      active_molecule: {
        name: "Caffeine",
        formula: "C8H10N4O2",
        atom_count: 24,
        bond_count: 25,
      },
    });

    const first = render(<CodeModeConsole />);
    fireEvent.click(screen.getByText("Run Script"));
    await waitFor(() => {
      expect(screen.getByLabelText("Code Mode Output").textContent).toContain("C8H10N4O2");
    });
    first.unmount();

    render(<CodeModeConsole />);
    await waitFor(() => {
      expect(screen.getByText(/Code Mode \(Rhai · \d+ Host Fns\)/)).toBeTruthy();
    });
    expect(screen.getByLabelText("Toggle run history").textContent).toContain("History (1)");
    fireEvent.click(screen.getByLabelText("Toggle run history"));
    expect(screen.getByLabelText("Run history list").textContent).toContain("Caffeine");
  });

  it("displays dynamic host-function count and loads the Multi-SDF Screen recipe", async () => {
    render(<CodeModeConsole />);
    await waitFor(() => {
      expect(screen.getByText(`Code Mode (Rhai · ${CATALOG.length} Host Fns)`)).toBeTruthy();
    });

    fireEvent.click(screen.getByText("Multi-SDF Screen"));
    const editor = screen.getByLabelText("Rhai Script Input") as HTMLTextAreaElement;
    expect(editor.value).toContain("screen_sdf(payload, 50)");
    expect(editor.value).toContain("$$$$");
  });

  it("renders a multiline textarea for import_xyz payload and preserves escaped newlines", async () => {
    render(<CodeModeConsole />);
    fireEvent.click(screen.getByText("API Catalog"));
    await waitFor(() => expect(screen.getByText("import_xyz")).toBeTruthy());

    fireEvent.click(screen.getByLabelText("Configure import_xyz"));
    const payloadField = screen.getByLabelText("Parameter import_xyz text");
    expect(payloadField.tagName).toBe("TEXTAREA");

    const xyz = "2\nH2\nH 0 0 0\nH 0 0 0.74";
    fireEvent.change(payloadField, { target: { value: xyz } });

    const preview = screen.getByLabelText("Call preview import_xyz").textContent ?? "";
    expect(preview).toContain('import_xyz("2\\nH2\\nH 0 0 0\\nH 0 0 0.74", "Imported")');
  });

  it("imports valid history JSON packs and rejects invalid schema fail-closed", async () => {
    render(<CodeModeConsole />);
    fireEvent.click(screen.getByLabelText("Toggle run history"));

    const fileInput = screen.getByLabelText("Import History JSON") as HTMLInputElement;
    const validPack = serializeHistoryPack([
      {
        id: "pack-1",
        script: 'load_preset("caffeine")',
        ok: true,
        summary: "Caffeine (C8H10N4O2)",
        timestamp: 1700000000000,
      },
    ]);
    const validFile = new File([validPack], "history.json", { type: "application/json" });
    Object.defineProperty(validFile, "text", {
      value: async () => validPack,
    });
    fireEvent.change(fileInput, { target: { files: [validFile] } });

    await waitFor(() => {
      expect(screen.getByLabelText("Run history list").children.length).toBe(1);
    });
    expect(screen.getByLabelText("Run history list").textContent).toContain("Caffeine");

    const badJson = JSON.stringify({ schema: "wrong.v0", entries: [] });
    const badFile = new File([badJson], "bad.json", { type: "application/json" });
    Object.defineProperty(badFile, "text", {
      value: async () => badJson,
    });
    fireEvent.change(fileInput, { target: { files: [badFile] } });

    await waitFor(() => {
      expect(screen.getByRole("alert").textContent).toContain(CODE_MODE_HISTORY_SCHEMA);
    });
    // Existing valid history remains intact on failed import.
    expect(screen.getByLabelText("Run history list").children.length).toBe(1);
  });

  it("exports tabular screen_sdf output as CSV and JSON, and hides CSV for non-tabular output", async () => {
    const origCreateObjectURL = URL.createObjectURL;
    const origRevokeObjectURL = URL.revokeObjectURL;
    const createObjectUrlSpy = vi.fn<(obj: Blob | MediaSource) => string>(
      () => "blob:molforge-test"
    );
    const revokeObjectUrlSpy = vi.fn<(url: string) => void>(() => undefined);
    URL.createObjectURL = createObjectUrlSpy;
    URL.revokeObjectURL = revokeObjectUrlSpy;
    const clickSpy = vi
      .spyOn(HTMLAnchorElement.prototype, "click")
      .mockImplementation(() => undefined);

    try {
      const evalSpy = vi.spyOn(molApi, "evalCodeMode");
      evalSpy.mockResolvedValueOnce({
        ok: true,
        value: {
          total_in_payload: 2,
          processed: 2,
          passed: 1,
          failed: 1,
          truncated: false,
          rows: [
            {
              index: 0,
              name: "Water, pure",
              ok: true,
              formula: "H2O",
              mw: 18.015,
            },
            {
              index: 1,
              name: "Broken",
              ok: false,
              error: 'Bad "MOL" record',
            },
          ],
        },
        logs: [],
      });

      render(<CodeModeConsole />);
      await waitFor(() => {
        expect(screen.getByText(`Code Mode (Rhai · ${CATALOG.length} Host Fns)`)).toBeTruthy();
      });

      fireEvent.click(screen.getByText("Run Script"));
      await waitFor(() => {
        expect(screen.getByLabelText("Export Output JSON")).toBeTruthy();
        expect(screen.getByLabelText("Export Output CSV")).toBeTruthy();
      });

      fireEvent.click(screen.getByLabelText("Export Output CSV"));
      expect(createObjectUrlSpy).toHaveBeenCalledTimes(1);
      expect(clickSpy).toHaveBeenCalledTimes(1);
      expect(revokeObjectUrlSpy).toHaveBeenCalledWith("blob:molforge-test");
      const csvBlob = createObjectUrlSpy.mock.calls[0][0] as Blob;
      expect(csvBlob.type).toContain("text/csv");

      // Non-tabular output should offer JSON export only.
      evalSpy.mockResolvedValueOnce({
        ok: true,
        value: { formula: "C6H6", mw: 78.11 },
        logs: [],
      });
      fireEvent.click(screen.getByText("Run Script"));
      await waitFor(() => {
        expect(screen.getByLabelText("Code Mode Output").textContent).toContain("C6H6");
      });
      expect(screen.getByLabelText("Export Output JSON")).toBeTruthy();
      expect(screen.queryByLabelText("Export Output CSV")).toBeNull();

      fireEvent.click(screen.getByLabelText("Export Output JSON"));
      expect(createObjectUrlSpy).toHaveBeenCalledTimes(2);
      const jsonBlob = createObjectUrlSpy.mock.calls[1][0] as Blob;
      expect(jsonBlob.type).toContain("application/json");
    } finally {
      URL.createObjectURL = origCreateObjectURL;
      URL.revokeObjectURL = origRevokeObjectURL;
      clickSpy.mockRestore();
    }
  });

  it("renders tabular screen_sdf output in a sortable Table view with Raw JSON toggle", async () => {
    const evalSpy = vi.spyOn(molApi, "evalCodeMode");
    evalSpy.mockResolvedValueOnce({
      ok: true,
      value: {
        total_in_payload: 3,
        processed: 3,
        passed: 2,
        failed: 1,
        truncated: false,
        rows: [
          { index: 0, name: "Benzene", ok: true, mw: 78.114 },
          { index: 1, name: "Water", ok: true, mw: 18.015 },
          { index: 2, name: "Broken", ok: false, error: "bad header" },
        ],
      },
      logs: [],
    });

    render(<CodeModeConsole />);
    await waitFor(() => {
      expect(screen.getByText(`Code Mode (Rhai · ${CATALOG.length} Host Fns)`)).toBeTruthy();
    });

    fireEvent.click(screen.getByText("Run Script"));
    await waitFor(() => {
      expect(screen.getByLabelText("Code Mode Output Table")).toBeTruthy();
    });
    expect(screen.getByLabelText("Show Table Output").getAttribute("aria-pressed")).toBe("true");
    expect(screen.queryByLabelText("Code Mode Output")).toBeNull();

    const getRowNames = () => {
      const table = screen.getByLabelText("Code Mode Output Table");
      return Array.from(table.querySelectorAll("tbody tr")).map(
        (tr) => tr.querySelectorAll("td")[1]?.textContent ?? ""
      );
    };
    expect(getRowNames()).toEqual(["Benzene", "Water", "Broken"]);

    const sortMwBtn = screen.getByLabelText("Sort by mw");
    fireEvent.click(sortMwBtn);
    expect(sortMwBtn.closest("th")?.getAttribute("aria-sort")).toBe("ascending");
    expect(getRowNames()).toEqual(["Water", "Benzene", "Broken"]);

    fireEvent.click(sortMwBtn);
    expect(sortMwBtn.closest("th")?.getAttribute("aria-sort")).toBe("descending");
    expect(getRowNames()).toEqual(["Benzene", "Water", "Broken"]);

    fireEvent.click(screen.getByLabelText("Show Raw JSON Output"));
    expect(screen.queryByLabelText("Code Mode Output Table")).toBeNull();
    expect(screen.getByLabelText("Code Mode Output").textContent).toContain("Benzene");

    // Non-tabular output hides the view toggle and renders raw JSON directly.
    evalSpy.mockResolvedValueOnce({
      ok: true,
      value: { formula: "CH4", atoms: 5 },
      logs: [],
    });
    fireEvent.click(screen.getByText("Run Script"));
    await waitFor(() => {
      expect(screen.getByLabelText("Code Mode Output").textContent).toContain("CH4");
    });
    expect(screen.queryByLabelText("Output View Mode")).toBeNull();
    expect(screen.queryByLabelText("Code Mode Output Table")).toBeNull();
  });

  it("filters table rows by keyword and Passed Only, and exports the filtered/sorted slice to CSV", async () => {
    const origCreateObjectURL = URL.createObjectURL;
    const origRevokeObjectURL = URL.revokeObjectURL;
    const capturedBlobs: Blob[] = [];
    URL.createObjectURL = vi.fn<(obj: Blob | MediaSource) => string>((obj) => {
      if (obj instanceof Blob) capturedBlobs.push(obj);
      return "blob:filtered-csv";
    });
    URL.revokeObjectURL = vi.fn<(url: string) => void>(() => undefined);
    const clickSpy = vi
      .spyOn(HTMLAnchorElement.prototype, "click")
      .mockImplementation(() => undefined);

    try {
      vi.spyOn(molApi, "evalCodeMode").mockResolvedValueOnce({
        ok: true,
        value: {
          total_in_payload: 3,
          processed: 3,
          passed: 2,
          failed: 1,
          truncated: false,
          rows: [
            { index: 0, name: "Benzene", ok: true, mw: 78.114 },
            { index: 1, name: "Water", ok: true, mw: 18.015 },
            { index: 2, name: "Broken", ok: false, error: "bad header" },
          ],
        },
        logs: [],
      });

      render(<CodeModeConsole />);
      await waitFor(() => {
        expect(screen.getByText(`Code Mode (Rhai · ${CATALOG.length} Host Fns)`)).toBeTruthy();
      });

      fireEvent.click(screen.getByText("Run Script"));
      await waitFor(() => {
        expect(screen.getByLabelText("Code Mode Output Table")).toBeTruthy();
      });

      const getRowNames = () => {
        const table = screen.getByLabelText("Code Mode Output Table");
        return Array.from(table.querySelectorAll("tbody tr")).map(
          (tr) => tr.querySelectorAll("td")[1]?.textContent ?? ""
        );
      };

      // Toggle Passed Only -> hides "Broken" and updates count badge to 2/3.
      const passedBtn = screen.getByLabelText("Filter passed rows only");
      fireEvent.click(passedBtn);
      expect(passedBtn.getAttribute("aria-pressed")).toBe("true");
      expect(screen.getByLabelText("Show Table Output").textContent).toContain("2/3");
      expect(getRowNames()).toEqual(["Benzene", "Water"]);

      // Sort ascending by mw then export CSV -> only the 2 passed rows in sorted order.
      fireEvent.click(screen.getByLabelText("Sort by mw"));
      expect(getRowNames()).toEqual(["Water", "Benzene"]);
      fireEvent.click(screen.getByLabelText("Export Output CSV"));
      expect(capturedBlobs).toHaveLength(1);
      const csvText = await new Promise<string>((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(String(reader.result ?? ""));
        reader.onerror = () => reject(reader.error ?? new Error("Failed to read Blob"));
        reader.readAsText(capturedBlobs[0]);
      });
      expect(csvText).toBe(
        [
          "index,name,ok,mw,error",
          "1,Water,true,18.015,",
          "0,Benzene,true,78.114,",
        ].join("\r\n") + "\r\n"
      );

      // Keyword filter narrows to 1 row, then zero-match shows fallback, then Reset restores all 3.
      const filterInput = screen.getByLabelText("Filter table rows");
      fireEvent.change(filterInput, { target: { value: "water" } });
      expect(screen.getByLabelText("Show Table Output").textContent).toContain("1/3");
      expect(getRowNames()).toEqual(["Water"]);

      fireEvent.change(filterInput, { target: { value: "nonexistent-mol" } });
      expect(screen.getByLabelText("Code Mode Output Table").textContent).toContain(
        "No matching rows."
      );

      fireEvent.click(screen.getByLabelText("Clear table filter"));
      expect(screen.getByLabelText("Show Table Output").textContent).toContain("(3)");
      expect(getRowNames()).toEqual(["Water", "Benzene", "Broken"]);
    } finally {
      URL.createObjectURL = origCreateObjectURL;
      URL.revokeObjectURL = origRevokeObjectURL;
      clickSpy.mockRestore();
    }
  });
});

describe("codeModeCatalog persistence & multiline helpers", () => {
  it("identifies multiline molecular import and screening payload parameters", () => {
    expect(isMultilineParam("import_xyz", "text")).toBe(true);
    expect(isMultilineParam("import_mol", "text")).toBe(true);
    expect(isMultilineParam("import_pdb", "text")).toBe(true);
    expect(isMultilineParam("import_cdxml", "xml")).toBe(true);
    expect(isMultilineParam("screen_sdf", "text")).toBe(true);
    expect(isMultilineParam("load_sdf_record", "text")).toBe(true);
    expect(isMultilineParam("screen_sdf", "max_records")).toBe(false);
    expect(isMultilineParam("import_xyz", "name")).toBe(false);
    expect(isMultilineParam("export_gjf", "method")).toBe(false);
    expect(buildLoadSdfRecordScript("let x = 1;\nscreen_sdf(payload, 50);  ", 2)).toBe(
      "let x = 1;\nload_sdf_record(payload, 2)"
    );
    expect(buildLoadSdfRecordScript("screen_sdf(payload, 50)", 0)).toBeNull();

    const screenSdfSpec: HostFunctionSpec = {
      name: "screen_sdf",
      category: "inspect",
      signature: "screen_sdf(text: string, max_records: int) -> map",
      summary: "Split and screen a multi-record SDF payload.",
      mutates: false,
      params: [
        { name: "text", param_type: "string", default_value: "" },
        { name: "max_records", param_type: "int", default_value: "100" },
      ],
      return_type: "map",
    };
    const call = buildParameterizedCall(screenSdfSpec, {
      text: "line1\n$$$$\nline2",
      max_records: "25",
    });
    expect(call).toBe('screen_sdf("line1\\n$$$$\\nline2", 25)');
  });

  it("handles corrupt storage JSON and quota errors gracefully", () => {
    const corruptStore = {
      getItem: () => "{not valid json",
      setItem: () => {
        throw new Error("QuotaExceededError");
      },
    };
    expect(loadPersistedHistory(corruptStore)).toEqual([]);
    expect(() =>
      savePersistedHistory(
        [{ id: "1", script: "atom_count()", ok: true, summary: "12", timestamp: 1 }],
        corruptStore
      )
    ).not.toThrow();

    const mem = new Map<string, string>();
    const okStore = {
      getItem: (k: string) => mem.get(k) ?? null,
      setItem: (k: string, v: string) => {
        mem.set(k, v);
      },
    };
    savePersistedHistory(
      [{ id: "a", script: "formula()", ok: true, summary: "C6H6", timestamp: 42 }],
      okStore
    );
    expect(mem.has(CODE_MODE_HISTORY_STORAGE_KEY)).toBe(true);
    expect(loadPersistedHistory(okStore)).toHaveLength(1);
  });

  it("round-trips valid history packs and rejects malformed or wrong-schema payloads", () => {
    const raw = serializeHistoryPack([
      { id: "h1", script: "ring_count()", ok: true, summary: "1", timestamp: 123 },
    ]);
    const ok = parseHistoryPack(raw);
    expect(ok.ok).toBe(true);
    if (ok.ok) {
      expect(ok.entries).toHaveLength(1);
      expect(ok.entries[0].script).toBe("ring_count()");
    }

    expect(parseHistoryPack("not-json").ok).toBe(false);
    expect(parseHistoryPack(JSON.stringify({ schema: "bad", entries: [] })).ok).toBe(false);
    expect(
      parseHistoryPack(JSON.stringify({ schema: CODE_MODE_HISTORY_SCHEMA, entries: [] })).ok
    ).toBe(false);
  });

  it("serializes tabular screen_sdf and object-array outputs to RFC-4180 CSV", () => {
    expect(escapeCsvCell(null)).toBe("");
    expect(escapeCsvCell(undefined)).toBe("");
    expect(escapeCsvCell(42)).toBe("42");
    expect(escapeCsvCell('a, "b"\nc')).toBe('"a, ""b""\nc"');
    expect(escapeCsvCell({ ring: 1 })).toBe('"{""ring"":1}"');

    expect(extractTabularRows(null)).toBeNull();
    expect(extractTabularRows(123)).toBeNull();
    expect(extractTabularRows({ formula: "H2O" })).toBeNull();
    expect(extractTabularRows([])).toBeNull();
    expect(extractTabularRows(["a", "b"])).toBeNull();
    expect(serializeOutputCsv({ formula: "H2O" })).toBeNull();

    const screenPayload = {
      total_in_payload: 2,
      processed: 2,
      passed: 1,
      failed: 1,
      truncated: false,
      rows: [
        { index: 0, name: "Water, pure", ok: true, formula: "H2O", mw: 18.015 },
        { index: 1, name: "Broken", ok: false, error: 'Bad "MOL"\nline' },
      ],
    };
    const csv = serializeOutputCsv(screenPayload);
    expect(csv).toBe(
      [
        "index,name,ok,formula,mw,error",
        '0,"Water, pure",true,H2O,18.015,',
        '1,Broken,false,,,"Bad ""MOL""\nline"',
      ].join("\r\n") + "\r\n"
    );

    const directCsv = serializeOutputCsv([
      { id: "m1", score: 0.91 },
      { id: "m2", score: 0.42, note: "flagged, check" },
    ]);
    expect(directCsv).toBe(
      ["id,score,note", "m1,0.91,", 'm2,0.42,"flagged, check"'].join("\r\n") + "\r\n"
    );
  });

  it("extracts table models, sorts columns deterministically with nulls last, and formats cells", () => {
    expect(extractTableModel({ formula: "H2O" })).toBeNull();
    expect(extractTableModel([{}])).toBeNull();

    const rows = [
      { id: "m2", mw: 78.1149, ok: true },
      { id: "m1", mw: 18.015, ok: true },
      { id: "m3", ok: false, error: "bad" },
    ];
    const model = extractTableModel({ rows });
    expect(model?.columns).toEqual(["id", "mw", "ok", "error"]);

    const asc = sortTableRows(rows, "mw", "asc");
    expect(asc.map((r) => r.id)).toEqual(["m1", "m2", "m3"]);
    const desc = sortTableRows(rows, "mw", "desc");
    expect(desc.map((r) => r.id)).toEqual(["m2", "m1", "m3"]);
    // Input array must not be mutated.
    expect(rows.map((r) => r.id)).toEqual(["m2", "m1", "m3"]);

    const byBool = sortTableRows(rows, "ok", "asc");
    expect(byBool.map((r) => r.id)).toEqual(["m3", "m2", "m1"]);

    expect(formatTableCell(null)).toBe("—");
    expect(formatTableCell(undefined)).toBe("—");
    expect(formatTableCell(true)).toBe("true");
    expect(formatTableCell(12)).toBe("12");
    expect(formatTableCell(78.1149)).toBe("78.115");
    expect(formatTableCell({ a: 1 })).toBe('{"a":1}');
  });

  it("filters table rows case-insensitively with optional passedOnly and serializes explicit slices", () => {
    const rows = [
      { id: "m1", name: "Benzene", formula: "C6H6", ok: true },
      { id: "m2", name: "Water", formula: "H2O", ok: true },
      { id: "m3", name: "BadWater", ok: false, error: "parse error" },
    ];
    expect(filterTableRows(rows, "", false)).toBe(rows);
    expect(filterTableRows(rows, "WATER", false).map((r) => r.id)).toEqual(["m2", "m3"]);
    expect(filterTableRows(rows, "", true).map((r) => r.id)).toEqual(["m1", "m2"]);
    expect(filterTableRows(rows, "water", true).map((r) => r.id)).toEqual(["m2"]);
    expect(filterTableRows(rows, "parse", false).map((r) => r.id)).toEqual(["m3"]);
    expect(filterTableRows(rows, "missing", false)).toEqual([]);

    expect(serializeTableCsv(["id", "name"], [])).toBe("id,name\r\n");
    expect(serializeTableCsv(["id", "name"], [rows[1]])).toBe("id,name\r\nm2,Water\r\n");
  });

  it("serializes tabular outputs and explicit slices into NDJSON / JSONL", () => {
    expect(serializeTableJsonl([])).toBe("");
    expect(serializeOutputJsonl({ formula: "H2O" })).toBeNull();
    expect(serializeOutputJsonl([])).toBeNull();

    const rows = [
      { index: 1, name: "PM6", ok: true, mw: 1219.8 },
      { index: 2, name: "Y6", ok: true, mw: 1451.9 },
    ];
    const jsonl = serializeOutputJsonl({ rows });
    expect(jsonl).toBe(`${JSON.stringify(rows[0])}\n${JSON.stringify(rows[1])}\n`);
    expect(
      jsonl!
        .trim()
        .split("\n")
        .map((line) => JSON.parse(line))
    ).toEqual(rows);
  });

  it("loads OPV Topology Audit recipe and exports filtered/sorted tabular output as JSONL", async () => {
    const readBlob = (blob: Blob) =>
      new Promise<string>((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(String(reader.result ?? ""));
        reader.onerror = () => reject(reader.error ?? new Error("read failed"));
        reader.readAsText(blob);
      });

    const origCreateObjectURL = URL.createObjectURL;
    const origRevokeObjectURL = URL.revokeObjectURL;
    const createObjectUrlSpy = vi.fn<(obj: Blob | MediaSource) => string>(
      () => "blob:molforge-jsonl"
    );
    const revokeObjectUrlSpy = vi.fn<(url: string) => void>(() => undefined);
    URL.createObjectURL = createObjectUrlSpy;
    URL.revokeObjectURL = revokeObjectUrlSpy;
    const clickSpy = vi
      .spyOn(HTMLAnchorElement.prototype, "click")
      .mockImplementation(() => undefined);

    try {
      const doctorSpy = vi.spyOn(molApi, "getAiDoctor").mockResolvedValue({
        version: "0.43.0",
        status: "ok",
        engines: {},
        code_mode_catalog: CATALOG,
      } as unknown as Awaited<ReturnType<typeof molApi.getAiDoctor>>);
      const evalSpy = vi.spyOn(molApi, "evalCodeMode");
      evalSpy.mockResolvedValueOnce({
        ok: true,
        value: {
          rows: [
            { index: 1, name: "Benzene", ok: true, mw: 78.11 },
            { index: 2, name: "Water", ok: true, mw: 18.02 },
            { index: 3, name: "Broken", ok: false, error: "bad header" },
          ],
        },
        logs: [],
      });

      const { unmount } = render(<CodeModeConsole />);
      await waitFor(() => {
        expect(screen.getByText(`Code Mode (Rhai · ${CATALOG.length} Host Fns)`)).toBeTruthy();
      });

      // Built-in OPV Topology Audit recipe populates the editor with lint + spin_state audit script.
      fireEvent.click(screen.getByText("OPV Topology Audit"));
      const editor = screen.getByLabelText("Rhai Script Input") as HTMLTextAreaElement;
      expect(editor.value).toContain("lint()");
      expect(editor.value).toContain("spin_state()");
      expect(editor.value).toContain("ring_count()");

      fireEvent.click(screen.getByText("Run Script"));
      await waitFor(() => {
        expect(screen.getByLabelText("Export Output JSONL")).toBeTruthy();
      });

      // Filter to Passed Only and sort ascending by mw, then export JSONL.
      fireEvent.click(screen.getByLabelText("Filter passed rows only"));
      fireEvent.click(screen.getByLabelText("Sort by mw"));
      fireEvent.click(screen.getByLabelText("Export Output JSONL"));

      expect(createObjectUrlSpy).toHaveBeenCalledTimes(1);
      expect(clickSpy).toHaveBeenCalledTimes(1);
      expect(revokeObjectUrlSpy).toHaveBeenCalledWith("blob:molforge-jsonl");

      const jsonlBlob = createObjectUrlSpy.mock.calls[0][0] as Blob;
      expect(jsonlBlob.type).toContain("application/x-ndjson");
      const text = await readBlob(jsonlBlob);
      const parsedLines = text
        .trim()
        .split("\n")
        .map((line) => JSON.parse(line) as { name: string; mw: number });
      expect(parsedLines.map((r) => r.name)).toEqual(["Water", "Benzene"]);

      // Non-tabular output hides Export Output JSONL.
      evalSpy.mockResolvedValueOnce({
        ok: true,
        value: { formula: "C6H6", rings: 1 },
        logs: [],
      });
      fireEvent.click(screen.getByText("Run Script"));
      await waitFor(() => {
        expect(screen.getByLabelText("Code Mode Output").textContent).toContain("C6H6");
      });
      expect(screen.queryByLabelText("Export Output JSONL")).toBeNull();
      unmount();
      doctorSpy.mockRestore();
      evalSpy.mockRestore();
    } finally {
      URL.createObjectURL = origCreateObjectURL;
      URL.revokeObjectURL = origRevokeObjectURL;
      clickSpy.mockRestore();
    }
  });

  it("rewrites trailing screen_sdf scripts into deduplicated export_sdf_subset calls", () => {
    expect(isMultilineParam("export_sdf_subset", "text")).toBe(true);
    expect(isMultilineParam("export_sdf_subset", "indices_csv")).toBe(false);

    const script = 'let payload = "A\\n$$$$\\nB\\n$$$$\\n";\nscreen_sdf(payload, 50)';
    expect(buildExportSdfSubsetScript(script, [2, 0, -1, 1, 2, 1.5])).toBe(
      'let payload = "A\\n$$$$\\nB\\n$$$$\\n";\nexport_sdf_subset(payload, "2,1")'
    );
    expect(buildExportSdfSubsetScript(script, [0, -3])).toBeNull();
    expect(buildExportSdfSubsetScript("formula()", [1])).toBeNull();
  });

  it("exports filtered/sorted screen_sdf hits via Export SDF while preserving the table", async () => {
    const readBlob = (blob: Blob) =>
      new Promise<string>((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(String(reader.result ?? ""));
        reader.onerror = () => reject(reader.error ?? new Error("read failed"));
        reader.readAsText(blob);
      });

    const origCreateObjectURL = URL.createObjectURL;
    const origRevokeObjectURL = URL.revokeObjectURL;
    const createObjectUrlSpy = vi.fn<(obj: Blob | MediaSource) => string>(
      () => "blob:molforge-sdf"
    );
    const revokeObjectUrlSpy = vi.fn<(url: string) => void>(() => undefined);
    URL.createObjectURL = createObjectUrlSpy;
    URL.revokeObjectURL = revokeObjectUrlSpy;
    const clickSpy = vi
      .spyOn(HTMLAnchorElement.prototype, "click")
      .mockImplementation(() => undefined);

    const doctorSpy = vi.spyOn(molApi, "getAiDoctor").mockResolvedValue({
      version: "0.44.0",
      status: "ok",
      engines: {},
      code_mode_catalog: CATALOG,
    } as unknown as Awaited<ReturnType<typeof molApi.getAiDoctor>>);
    const evalSpy = vi.spyOn(molApi, "evalCodeMode");
    evalSpy
      .mockResolvedValueOnce({
        ok: true,
        value: {
          rows: [
            { index: 1, name: "Benzene", ok: true, mw: 78.11 },
            { index: 2, name: "Water", ok: true, mw: 18.02 },
            { index: 3, name: "Broken", ok: false, error: "bad header" },
          ],
        },
        logs: [],
      })
      .mockResolvedValueOnce({
        ok: true,
        value: "Water\nM  END\n$$$$\nBenzene\nM  END\n$$$$\n",
        logs: [],
      });

    try {
      const { unmount } = render(<CodeModeConsole />);
      await waitFor(() => {
        expect(screen.getByText(`Code Mode (Rhai · ${CATALOG.length} Host Fns)`)).toBeTruthy();
      });

      fireEvent.click(screen.getByText("Multi-SDF Screen"));
      fireEvent.click(screen.getByText("Run Script"));
      await waitFor(() => {
        expect(screen.getByLabelText("Export Screened SDF Subset")).toBeTruthy();
      });

      // Sort ascending by mw so Water (#2) precedes Benzene (#1), then export SDF hits.
      fireEvent.click(screen.getByLabelText("Sort by mw"));
      fireEvent.click(screen.getByLabelText("Export Screened SDF Subset"));

      await waitFor(() => {
        expect(createObjectUrlSpy).toHaveBeenCalledTimes(1);
      });
      expect(evalSpy).toHaveBeenCalledTimes(2);
      expect(evalSpy.mock.calls[1][0]).toContain('export_sdf_subset(payload, "2,1")');
      expect(clickSpy).toHaveBeenCalledTimes(1);
      expect(revokeObjectUrlSpy).toHaveBeenCalledWith("blob:molforge-sdf");

      const sdfBlob = createObjectUrlSpy.mock.calls[0][0] as Blob;
      expect(sdfBlob.type).toContain("chemical/x-mdl-sdfile");
      const sdfText = await readBlob(sdfBlob);
      expect(sdfText).toContain("Water");
      expect(sdfText).toContain("$$$$");

      // The screening table remains visible after exporting hits.
      expect(screen.getByLabelText("Code Mode Output Table")).toBeTruthy();
      unmount();
    } finally {
      doctorSpy.mockRestore();
      evalSpy.mockRestore();
      URL.createObjectURL = origCreateObjectURL;
      URL.revokeObjectURL = origRevokeObjectURL;
      clickSpy.mockRestore();
    }
  });

  it("maps multiline param accept filters and enforces file size bounds", () => {
    expect(multilineParamFileAccept("screen_sdf")).toContain(".sdf");
    expect(multilineParamFileAccept("load_sdf_record")).toContain(".sdf");
    expect(multilineParamFileAccept("export_sdf_subset")).toContain(".sdf");
    expect(multilineParamFileAccept("import_xyz")).toContain(".xyz");
    expect(multilineParamFileAccept("import_mol")).toContain(".mol");
    expect(multilineParamFileAccept("import_pdb")).toContain(".pdb");
    expect(multilineParamFileAccept("import_cdxml")).toContain(".cdxml");
    expect(multilineParamFileAccept("import_custom")).toContain(".sdf");

    expect(validateMultilineParamFile({ name: "empty.sdf", size: 0 })).toContain("empty");
    expect(
      validateMultilineParamFile({ name: "exact.sdf", size: CODE_MODE_PARAM_FILE_MAX_BYTES })
    ).toBeNull();
    expect(
      validateMultilineParamFile({ name: "huge.sdf", size: CODE_MODE_PARAM_FILE_MAX_BYTES + 1 })
    ).toContain("512 KB");
    for (const badName of ["plot.png", "archive.zip", "tool.exe", "paper.PDF", "legacy.cdx"]) {
      expect(validateMultilineParamFile({ name: badName, size: 128 })).toContain(
        "Unsupported binary file"
      );
    }
    expect(validateMultilineParamFile({ name: "README", size: 64 })).toBeNull();
  });

  it("loads a local .sdf file into a multiline parameter form and rejects empty or oversized files", async () => {
    const sdfCatalog: HostFunctionSpec[] = [
      ...CATALOG,
      {
        name: "screen_sdf",
        category: "inspect",
        signature: "screen_sdf(text: string, max_records: int) -> map",
        summary: "Batch-screen a multi-record SDF payload.",
        mutates: false,
        params: [
          { name: "text", param_type: "string", default_value: "" },
          { name: "max_records", param_type: "int", default_value: "50" },
        ],
      },
    ];
    const doctorSpy = vi.spyOn(molApi, "getAiDoctor").mockResolvedValue({
      version: "0.45.0",
      status: "ok",
      engines: {},
      code_mode_catalog: sdfCatalog,
    } as unknown as Awaited<ReturnType<typeof molApi.getAiDoctor>>);

    try {
      const { unmount } = render(<CodeModeConsole />);
      await waitFor(() => {
        expect(
          screen.getByText(`Code Mode (Rhai · ${sdfCatalog.length} Host Fns)`)
        ).toBeTruthy();
      });

      // Expand API catalog and open the Configure form for screen_sdf.
      fireEvent.click(screen.getByText("API Catalog"));
      fireEvent.click(screen.getByLabelText("Configure screen_sdf"));

      const fileInput = screen.getByLabelText(
        "Load file for screen_sdf text"
      ) as HTMLInputElement;
      expect(fileInput.accept).toContain(".sdf");

      const sdfContent = "Water\r\n  MolForge\r\nM  END\r\n$$$$\r\n";
      const validFile = new File([sdfContent], "hits.sdf", {
        type: "chemical/x-mdl-sdfile",
      });
      fireEvent.change(fileInput, { target: { files: [validFile] } });

      const textarea = screen.getByLabelText(
        "Parameter screen_sdf text"
      ) as HTMLTextAreaElement;
      await waitFor(() => {
        expect(textarea.value).toBe("Water\n  MolForge\nM  END\n$$$$\n");
      });
      expect(screen.getByRole("status").textContent).toContain("Loaded hits.sdf");

      // Empty file is rejected without clobbering the loaded textarea value.
      const emptyFile = new File([""], "empty.sdf", {
        type: "chemical/x-mdl-sdfile",
      });
      fireEvent.change(fileInput, { target: { files: [emptyFile] } });
      await waitFor(() => {
        expect(screen.getByRole("alert").textContent).toContain("empty");
      });
      expect(textarea.value).toBe("Water\n  MolForge\nM  END\n$$$$\n");

      // Oversized file (> 512 KB) is rejected without clobbering the loaded textarea value.
      const oversizedFile = new File(
        ["x".repeat(CODE_MODE_PARAM_FILE_MAX_BYTES + 1)],
        "huge.sdf",
        { type: "chemical/x-mdl-sdfile" }
      );
      fireEvent.change(fileInput, { target: { files: [oversizedFile] } });
      await waitFor(() => {
        expect(screen.getByRole("alert").textContent).toContain("512 KB");
      });
      expect(textarea.value).toBe("Water\n  MolForge\nM  END\n$$$$\n");

      unmount();
    } finally {
      doctorSpy.mockRestore();
    }
  });

  it("supports drag-and-drop file loading with visual drop zone highlight and size guard", async () => {
    const doctorSpy = vi.spyOn(molApi, "getAiDoctor").mockResolvedValue({
      version: "0.45.0",
      status: "ok",
      engines: {},
      code_mode_catalog: CATALOG,
    } as unknown as Awaited<ReturnType<typeof molApi.getAiDoctor>>);

    try {
      const { unmount } = render(<CodeModeConsole />);
      await waitFor(() => {
        expect(
          screen.getByText(`Code Mode (Rhai · ${CATALOG.length} Host Fns)`)
        ).toBeTruthy();
      });

      fireEvent.click(screen.getByText("API Catalog"));
      fireEvent.click(screen.getByLabelText("Configure import_xyz"));

      const dropZone = screen.getByLabelText("Drop zone for import_xyz text");
      const textarea = screen.getByLabelText(
        "Parameter import_xyz text"
      ) as HTMLTextAreaElement;
      expect(dropZone.getAttribute("data-drag-active")).toBe("false");

      // Drag over highlights drop zone and shows hint; drag leave resets it.
      fireEvent.dragOver(dropZone, { dataTransfer: { files: [] } });
      expect(dropZone.getAttribute("data-drag-active")).toBe("true");
      expect(screen.getByText("Drop file to load into text")).toBeTruthy();

      fireEvent.dragLeave(dropZone, { relatedTarget: null });
      expect(dropZone.getAttribute("data-drag-active")).toBe("false");

      // Dropping a valid .xyz file loads normalized content and clears drag state.
      const xyzContent = "3\r\nwater\r\nO 0.0 0.0 0.0\r\nH 0.96 0.0 0.0\r\nH -0.24 0.93 0.0\r\n";
      const xyzFile = new File([xyzContent], "water.xyz", { type: "text/plain" });
      fireEvent.dragOver(dropZone, { dataTransfer: { files: [xyzFile] } });
      expect(dropZone.getAttribute("data-drag-active")).toBe("true");

      fireEvent.drop(dropZone, { dataTransfer: { files: [xyzFile] } });
      expect(dropZone.getAttribute("data-drag-active")).toBe("false");
      await waitFor(() => {
        expect(textarea.value).toBe(
          "3\nwater\nO 0.0 0.0 0.0\nH 0.96 0.0 0.0\nH -0.24 0.93 0.0\n"
        );
      });
      expect(screen.getByRole("status").textContent).toContain("Loaded water.xyz");

      // Dropping an oversized file shows alert and preserves the loaded XYZ payload.
      const hugeFile = new File(
        ["H 0 0 0\n".repeat(Math.ceil((CODE_MODE_PARAM_FILE_MAX_BYTES + 16) / 8))],
        "oversized.xyz",
        { type: "text/plain" }
      );
      fireEvent.drop(dropZone, { dataTransfer: { files: [hugeFile] } });
      await waitFor(() => {
        expect(screen.getByRole("alert").textContent).toContain("512 KB");
      });
      expect(textarea.value).toBe(
        "3\nwater\nO 0.0 0.0 0.0\nH 0.96 0.0 0.0\nH -0.24 0.93 0.0\n"
      );

      // Dropping a binary file (.cdx) is rejected fail-closed without clobbering existing input.
      const binaryFile = new File(["VjCD0100"], "sketch.cdx", {
        type: "application/octet-stream",
      });
      fireEvent.drop(dropZone, { dataTransfer: { files: [binaryFile] } });
      await waitFor(() => {
        expect(screen.getByRole("alert").textContent).toContain("Unsupported binary file");
      });
      expect(textarea.value).toBe(
        "3\nwater\nO 0.0 0.0 0.0\nH 0.96 0.0 0.0\nH -0.24 0.93 0.0\n"
      );

      // One-click Clear empties the textarea, clears status/alert, and disables itself.
      const clearBtn = screen.getByLabelText("Clear import_xyz text") as HTMLButtonElement;
      expect(clearBtn.disabled).toBe(false);
      fireEvent.click(clearBtn);
      expect(textarea.value).toBe("");
      expect(screen.queryByRole("alert")).toBeNull();
      expect(screen.queryByRole("status")).toBeNull();
      expect(clearBtn.disabled).toBe(true);

      unmount();
    } finally {
      doctorSpy.mockRestore();
    }
  });

  it("filterHistoryEntries filters by status (all/ok/error) and case-insensitive query", () => {
    const sample = [
      {
        id: "h1",
        script: 'build_smiles("c1ccccc1")',
        ok: true,
        summary: "6 atoms, C6H6",
        timestamp: 1000,
      },
      {
        id: "h2",
        script: 'screen_sdf("bad")',
        ok: false,
        summary: "ParseError: unexpected EOF",
        timestamp: 2000,
      },
      {
        id: "h3",
        script: "export_xyz()",
        ok: true,
        summary: "Exported 12 atoms",
        timestamp: 3000,
      },
    ];

    expect(filterHistoryEntries(sample, "all", "").map((e) => e.id)).toEqual(["h1", "h2", "h3"]);
    expect(filterHistoryEntries(sample, "ok", "").map((e) => e.id)).toEqual(["h1", "h3"]);
    expect(filterHistoryEntries(sample, "error", "").map((e) => e.id)).toEqual(["h2"]);
    expect(filterHistoryEntries(sample, "all", "C6H6").map((e) => e.id)).toEqual(["h1"]);
    expect(filterHistoryEntries(sample, "all", "SCREEN_SDF").map((e) => e.id)).toEqual(["h2"]);
    expect(filterHistoryEntries(sample, "ok", "ParseError")).toEqual([]);
  });

  it("supports searching and filtering Code Mode run history by status (All / OK / Error)", async () => {
    savePersistedHistory([
      {
        id: "run-ok-1",
        script: 'build_smiles("CCO")',
        ok: true,
        summary: "ethanol ok",
        timestamp: 1700000001000,
      },
      {
        id: "run-err-1",
        script: 'build_smiles("???")',
        ok: false,
        summary: "invalid smiles syntax",
        timestamp: 1700000002000,
      },
    ]);

    const doctorSpy = vi.spyOn(molApi, "getAiDoctor").mockResolvedValue({
      code_mode_catalog: [],
    } as unknown as Awaited<ReturnType<typeof molApi.getAiDoctor>>);

    try {
      const { unmount } = render(<CodeModeConsole />);
      await waitFor(() => expect(doctorSpy).toHaveBeenCalled());

      fireEvent.click(screen.getByLabelText("Toggle run history"));
      expect(screen.getByLabelText("Load history run-ok-1")).toBeTruthy();
      expect(screen.getByLabelText("Load history run-err-1")).toBeTruthy();

      // Filter by Error status only
      fireEvent.click(screen.getByLabelText("Filter history: error"));
      expect(screen.queryByLabelText("Load history run-ok-1")).toBeNull();
      expect(screen.getByLabelText("Load history run-err-1")).toBeTruthy();

      // Filter by OK status only
      fireEvent.click(screen.getByLabelText("Filter history: ok"));
      expect(screen.getByLabelText("Load history run-ok-1")).toBeTruthy();
      expect(screen.queryByLabelText("Load history run-err-1")).toBeNull();

      // Back to All and search by summary text
      fireEvent.click(screen.getByLabelText("Filter history: all"));
      const searchInput = screen.getByLabelText("Filter run history") as HTMLInputElement;
      fireEvent.change(searchInput, { target: { value: "invalid smiles" } });
      expect(screen.queryByLabelText("Load history run-ok-1")).toBeNull();
      expect(screen.getByLabelText("Load history run-err-1")).toBeTruthy();

      // Unmatched query displays empty state cleanly
      fireEvent.change(searchInput, { target: { value: "no-such-script" } });
      expect(screen.queryByLabelText("Run history list")).toBeNull();
      expect(screen.getByText("No matching history entries.")).toBeTruthy();

      unmount();
    } finally {
      doctorSpy.mockRestore();
    }
  });

  it("copies successful JSON output to clipboard with status feedback", async () => {
    const doctorSpy = vi.spyOn(molApi, "getAiDoctor").mockResolvedValue({
      code_mode_catalog: [],
    } as unknown as Awaited<ReturnType<typeof molApi.getAiDoctor>>);
    const evalSpy = vi.spyOn(molApi, "evalCodeMode").mockResolvedValue({
      ok: true,
      value: { formula: "C6H6", atoms: 12 },
      logs: [],
    } as unknown as Awaited<ReturnType<typeof molApi.evalCodeMode>>);
    const writeText = vi.fn().mockResolvedValue(undefined);
    const origClipboard = navigator.clipboard;
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });

    try {
      const { unmount } = render(<CodeModeConsole />);
      await waitFor(() => expect(doctorSpy).toHaveBeenCalled());

      fireEvent.click(screen.getByRole("button", { name: "Run Script" }));
      const copyBtn = await screen.findByLabelText("Copy Output JSON");
      fireEvent.click(copyBtn);

      await waitFor(() => {
        expect(screen.getByRole("status").textContent).toBe("Copied JSON");
      });
      expect(writeText).toHaveBeenCalledWith(JSON.stringify({ formula: "C6H6", atoms: 12 }, null, 2));

      unmount();
    } finally {
      Object.defineProperty(navigator, "clipboard", {
        value: origClipboard,
        configurable: true,
      });
      doctorSpy.mockRestore();
      evalSpy.mockRestore();
    }
  });

  it("copies structured diagnostic to clipboard and handles missing clipboard gracefully", async () => {
    const doctorSpy = vi.spyOn(molApi, "getAiDoctor").mockResolvedValue({
      code_mode_catalog: [],
    } as unknown as Awaited<ReturnType<typeof molApi.getAiDoctor>>);
    const evalSpy = vi.spyOn(molApi, "evalCodeMode").mockResolvedValue({
      ok: false,
      diagnostic: {
        code: "SYNTAX_ERROR",
        line: 3,
        message: "Unexpected token ')'",
        how_to_fix: "Check parentheses balance.",
        logs: [],
      },
    } as unknown as Awaited<ReturnType<typeof molApi.evalCodeMode>>);
    const writeText = vi.fn().mockResolvedValue(undefined);
    const origClipboard = navigator.clipboard;
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });

    try {
      const { unmount } = render(<CodeModeConsole />);
      await waitFor(() => expect(doctorSpy).toHaveBeenCalled());

      fireEvent.click(screen.getByRole("button", { name: "Run Script" }));
      const copyDiagBtn = await screen.findByLabelText("Copy diagnostic");
      fireEvent.click(copyDiagBtn);

      await waitFor(() => {
        expect(screen.getByRole("status").textContent).toBe("Copied diagnostic");
      });
      expect(writeText).toHaveBeenCalledWith(
        "SYNTAX_ERROR (line 3)\nUnexpected token ')'\nFix: Check parentheses balance."
      );

      // Simulate missing clipboard API -> graceful fallback message
      Object.defineProperty(navigator, "clipboard", {
        value: undefined,
        configurable: true,
      });
      fireEvent.click(copyDiagBtn);
      await waitFor(() => {
        expect(screen.getByRole("status").textContent).toBe("Clipboard unavailable");
      });

      unmount();
    } finally {
      Object.defineProperty(navigator, "clipboard", {
        value: origClipboard,
        configurable: true,
      });
      doctorSpy.mockRestore();
      evalSpy.mockRestore();
    }
  });

  it("copies Rhai print logs to clipboard and clears logs without discarding output JSON", async () => {
    const doctorSpy = vi.spyOn(molApi, "getAiDoctor").mockResolvedValue({
      code_mode_catalog: [],
    } as unknown as Awaited<ReturnType<typeof molApi.getAiDoctor>>);
    const evalSpy = vi.spyOn(molApi, "evalCodeMode").mockResolvedValue({
      ok: true,
      value: { formula: "C6H6" },
      logs: ["step 1: loaded benzene", "step 2: validated 12 atoms"],
    } as unknown as Awaited<ReturnType<typeof molApi.evalCodeMode>>);
    const writeText = vi.fn().mockResolvedValue(undefined);
    const origClipboard = navigator.clipboard;
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });

    try {
      const { unmount } = render(<CodeModeConsole />);
      await waitFor(() => expect(doctorSpy).toHaveBeenCalled());

      fireEvent.click(screen.getByRole("button", { name: "Run Script" }));
      const logsPre = await screen.findByLabelText("Code Mode Logs");
      expect(logsPre.textContent).toBe("step 1: loaded benzene\nstep 2: validated 12 atoms");
      expect(screen.getByText("Logs (2)")).toBeTruthy();

      fireEvent.click(screen.getByLabelText("Copy Logs"));
      await waitFor(() => {
        expect(screen.getByRole("status").textContent).toBe("Copied logs");
      });
      expect(writeText).toHaveBeenCalledWith(
        "step 1: loaded benzene\nstep 2: validated 12 atoms"
      );

      fireEvent.click(screen.getByLabelText("Clear Logs"));
      expect(screen.queryByLabelText("Code Mode Logs")).toBeNull();
      expect(screen.queryByRole("status")).toBeNull();
      // Output JSON remains visible after clearing logs only.
      expect(screen.getByLabelText("Code Mode Output").textContent).toContain("C6H6");

      unmount();
    } finally {
      Object.defineProperty(navigator, "clipboard", {
        value: origClipboard,
        configurable: true,
      });
      doctorSpy.mockRestore();
      evalSpy.mockRestore();
    }
  });

  it("reports unavailable clipboard gracefully when copying logs without clipboard API", async () => {
    const doctorSpy = vi.spyOn(molApi, "getAiDoctor").mockResolvedValue({
      code_mode_catalog: [],
    } as unknown as Awaited<ReturnType<typeof molApi.getAiDoctor>>);
    const evalSpy = vi.spyOn(molApi, "evalCodeMode").mockResolvedValue({
      ok: true,
      value: { ok: true },
      logs: ["single log line"],
    } as unknown as Awaited<ReturnType<typeof molApi.evalCodeMode>>);
    const origClipboard = navigator.clipboard;
    Object.defineProperty(navigator, "clipboard", {
      value: undefined,
      configurable: true,
    });

    try {
      const { unmount } = render(<CodeModeConsole />);
      await waitFor(() => expect(doctorSpy).toHaveBeenCalled());

      fireEvent.click(screen.getByRole("button", { name: "Run Script" }));
      await screen.findByLabelText("Code Mode Logs");

      fireEvent.click(screen.getByLabelText("Copy Logs"));
      await waitFor(() => {
        expect(screen.getByRole("status").textContent).toBe("Clipboard unavailable");
      });

      unmount();
    } finally {
      Object.defineProperty(navigator, "clipboard", {
        value: origClipboard,
        configurable: true,
      });
      doctorSpy.mockRestore();
      evalSpy.mockRestore();
    }
  });

  it("enables Reset Recipe when the active recipe script is edited and restores its default template", async () => {
    const doctorSpy = vi.spyOn(molApi, "getAiDoctor").mockResolvedValue({
      code_mode_catalog: [],
    } as unknown as Awaited<ReturnType<typeof molApi.getAiDoctor>>);

    try {
      const { unmount } = render(<CodeModeConsole />);
      await waitFor(() => expect(doctorSpy).toHaveBeenCalled());

      const input = screen.getByLabelText("Rhai Script Input") as HTMLTextAreaElement;
      const resetBtn = screen.getByLabelText("Reset Recipe") as HTMLButtonElement;
      const firstRecipeBtn = screen.getByRole("button", {
        name: CODE_MODE_RECIPES[0].label,
      });

      expect(firstRecipeBtn.getAttribute("aria-pressed")).toBe("true");
      expect(resetBtn.disabled).toBe(true);

      fireEvent.change(input, { target: { value: "// custom edit\natom_count()" } });
      expect(resetBtn.disabled).toBe(false);

      fireEvent.click(resetBtn);
      expect(input.value).toBe(CODE_MODE_RECIPES[0].script);
      expect(resetBtn.disabled).toBe(true);
      expect(screen.getByRole("status").textContent).toBe(
        `Reset to ${CODE_MODE_RECIPES[0].label}`
      );

      fireEvent.change(input, { target: { value: "formula()" } });
      expect(screen.queryByRole("status")).toBeNull();
      expect(resetBtn.disabled).toBe(false);

      unmount();
    } finally {
      doctorSpy.mockRestore();
    }
  });

  it("tracks active recipe switches so Reset Recipe always restores the currently selected template", async () => {
    const doctorSpy = vi.spyOn(molApi, "getAiDoctor").mockResolvedValue({
      code_mode_catalog: [],
    } as unknown as Awaited<ReturnType<typeof molApi.getAiDoctor>>);

    try {
      const { unmount } = render(<CodeModeConsole />);
      await waitFor(() => expect(doctorSpy).toHaveBeenCalled());

      const input = screen.getByLabelText("Rhai Script Input") as HTMLTextAreaElement;
      const resetBtn = screen.getByLabelText("Reset Recipe") as HTMLButtonElement;
      const secondRecipe = CODE_MODE_RECIPES[1];
      const thirdRecipe = CODE_MODE_RECIPES[2];

      const secondBtn = screen.getByRole("button", { name: secondRecipe.label });
      fireEvent.click(secondBtn);
      expect(secondBtn.getAttribute("aria-pressed")).toBe("true");
      expect(input.value).toBe(secondRecipe.script);
      expect(resetBtn.disabled).toBe(true);

      fireEvent.change(input, { target: { value: "let x = 1;" } });
      expect(resetBtn.disabled).toBe(false);

      fireEvent.click(resetBtn);
      expect(input.value).toBe(secondRecipe.script);
      expect(resetBtn.disabled).toBe(true);
      expect(screen.getByRole("status").textContent).toBe(`Reset to ${secondRecipe.label}`);

      const thirdBtn = screen.getByRole("button", { name: thirdRecipe.label });
      fireEvent.click(thirdBtn);
      expect(thirdBtn.getAttribute("aria-pressed")).toBe("true");
      expect(secondBtn.getAttribute("aria-pressed")).toBe("false");
      expect(input.value).toBe(thirdRecipe.script);
      expect(resetBtn.disabled).toBe(true);
      expect(screen.queryByRole("status")).toBeNull();

      unmount();
    } finally {
      doctorSpy.mockRestore();
    }
  });
});
