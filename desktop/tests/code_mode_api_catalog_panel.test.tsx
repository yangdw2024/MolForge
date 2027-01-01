// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import {
  CodeModeApiCatalogPanel,
  functionCallTemplate,
} from "../src/components/common/CodeModeApiCatalogPanel";
import type { HostFunctionSpec } from "../src/services/api";

afterEach(() => {
  cleanup();
});

const SAMPLE_CATALOG: HostFunctionSpec[] = [
  {
    name: "formula",
    category: "inspect",
    signature: "formula() -> string",
    summary: "Molecular formula of the active structure.",
    mutates: false,
  },
  {
    name: "declash_2d",
    category: "geometry",
    signature: "declash_2d(passes: int) -> map",
    summary: "Relax overlapping 2D atoms.",
    mutates: true,
    params: [
      {
        name: "passes",
        param_type: "int",
        default_value: "3",
      },
    ],
  },
];

describe("functionCallTemplate", () => {
  it("strips types from parameterized signatures and handles zero-arg or paren-less signatures", () => {
    expect(functionCallTemplate(SAMPLE_CATALOG[0])).toBe("formula()");
    expect(functionCallTemplate(SAMPLE_CATALOG[1])).toBe("declash_2d(passes)");
    expect(
      functionCallTemplate({
        name: "export_gjf",
        category: "export",
        signature: "export_gjf(method: string, basis: string, charge: int)",
        summary: "Export Gaussian GJF",
        mutates: false,
      })
    ).toBe("export_gjf(method, basis, charge)");
    expect(
      functionCallTemplate({
        name: "bare_fn",
        category: "inspect",
        signature: "bare_fn",
        summary: "No parens",
        mutates: false,
      })
    ).toBe("bare_fn()");
  });
});

describe("CodeModeApiCatalogPanel", () => {
  it("renders offline fallback when catalog is null and toggles open/closed cleanly", () => {
    render(
      <CodeModeApiCatalogPanel
        catalog={null}
        running={false}
        onInsertSnippet={vi.fn()}
        onRunCall={vi.fn()}
      />
    );

    const toggleBtn = screen.getByRole("button", { name: "API Catalog" });
    expect(toggleBtn.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByLabelText("API Catalog Panel")).toBeNull();

    fireEvent.click(toggleBtn);
    expect(toggleBtn.getAttribute("aria-expanded")).toBe("true");
    expect(
      screen.getByText("API catalog unavailable (server offline).")
    ).toBeTruthy();
  });

  it("filters by query/category and invokes onInsertSnippet and onRunCall", () => {
    const onInsertSnippet = vi.fn();
    const onRunCall = vi.fn();

    render(
      <CodeModeApiCatalogPanel
        catalog={SAMPLE_CATALOG}
        running={false}
        onInsertSnippet={onInsertSnippet}
        onRunCall={onRunCall}
      />
    );

    fireEvent.click(screen.getByRole("button", { name: "API Catalog" }));

    // Filter by category
    fireEvent.change(screen.getByLabelText("Filter by category"), {
      target: { value: "geometry" },
    });
    expect(screen.queryByLabelText("Insert formula")).toBeNull();
    expect(screen.getByLabelText("Insert declash_2d")).toBeTruthy();

    // Quick insert template
    fireEvent.click(screen.getByLabelText("Insert declash_2d"));
    expect(onInsertSnippet).toHaveBeenCalledWith("declash_2d(passes)");

    // Configure parameter & run call
    fireEvent.click(screen.getByLabelText("Configure declash_2d"));
    fireEvent.change(screen.getByLabelText("Parameter declash_2d passes"), {
      target: { value: "7" },
    });
    fireEvent.click(screen.getByLabelText("Insert Call declash_2d"));
    expect(onInsertSnippet).toHaveBeenLastCalledWith("declash_2d(7)");

    fireEvent.click(screen.getByLabelText("Run Call declash_2d"));
    expect(onRunCall).toHaveBeenCalledWith("declash_2d(7)");
  });

  it("disables Run Call button while a script is running", () => {
    render(
      <CodeModeApiCatalogPanel
        catalog={SAMPLE_CATALOG}
        running={true}
        onInsertSnippet={vi.fn()}
        onRunCall={vi.fn()}
      />
    );

    fireEvent.click(screen.getByRole("button", { name: "API Catalog" }));
    fireEvent.click(screen.getByLabelText("Configure declash_2d"));
    const runBtn = screen.getByLabelText("Run Call declash_2d") as HTMLButtonElement;
    expect(runBtn.disabled).toBe(true);
  });
});
