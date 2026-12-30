import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import {
  CODE_MODE_RECIPES,
  CodeModeConsole,
} from "../src/components/common/CodeModeConsole";
import { molApi } from "../src/services/api";

describe("CodeModeConsole", () => {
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
});
