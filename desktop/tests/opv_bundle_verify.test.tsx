import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  clearRecentBundleDirs,
  formatBundleVerificationMarkdown,
  loadRecentBundleDirs,
  OPV_RECENT_BUNDLE_DIRS_KEY,
  OPV_RECENT_BUNDLE_DIRS_LIMIT,
  OpvPipelineModal,
  recordRecentBundleDir,
} from "../src/components/editor/OpvPipelineModal";
import { molApi, type BundleVerificationReport } from "../src/services/api";

const openTab3 = () => {
  render(<OpvPipelineModal open onClose={vi.fn()} />);
  fireEvent.click(screen.getByRole("button", { name: /9 引擎 \/ DynaMol 移交/ }));
};

const report = (overrides: Partial<BundleVerificationReport> = {}): BundleVerificationReport => ({
  ok: true,
  bundle_dir: "/tmp/molforge-bundles/y6",
  schema_versions: ["dynamol.run_bundle.v1", "provenance.v1"],
  checked_files: 7,
  mismatches: 0,
  missing_files: 0,
  errors: [],
  checks: [],
  ...overrides,
});

afterEach(() => {
  vi.restoreAllMocks();
  clearRecentBundleDirs();
});

describe("OpvPipelineModal standalone bundle verification", () => {
  it("rejects an empty directory without calling the verifier", async () => {
    const verify = vi.spyOn(molApi, "verifyOpvBundle");
    openTab3();

    fireEvent.click(screen.getByRole("button", { name: "Verify existing bundle" }));

    expect(
      await screen.findByText("请先填写待核验的 dynamol.run_bundle.v1 本地绝对目录路径"),
    ).toBeTruthy();
    expect(verify).not.toHaveBeenCalled();
  });

  it("trims the directory and renders a passing standalone report", async () => {
    const verify = vi.spyOn(molApi, "verifyOpvBundle").mockResolvedValue({
      ok: true,
      report: report(),
    });
    openTab3();

    fireEvent.change(screen.getByPlaceholderText("请输入本地绝对目录路径..."), {
      target: { value: "  /tmp/molforge-bundles/y6  " },
    });
    fireEvent.click(screen.getByRole("button", { name: "Verify existing bundle" }));

    await waitFor(() => expect(verify).toHaveBeenCalledWith("/tmp/molforge-bundles/y6"));
    expect(await screen.findByText("SHA-256 溯源通过 · 已核验 7 个文件")).toBeTruthy();
    expect(screen.getByText("核验目录: /tmp/molforge-bundles/y6")).toBeTruthy();
    expect(screen.getByText("dynamol.run_bundle.v1")).toBeTruthy();
    expect(screen.getByText("provenance.v1")).toBeTruthy();
  });

  it("renders failed verification diagnostics", async () => {
    const verify = vi.spyOn(molApi, "verifyOpvBundle").mockResolvedValue({
      ok: true,
      report: report({
        ok: false,
        mismatches: 1,
        missing_files: 1,
        errors: ["manifest.json is invalid"],
        checks: [
          {
            path: "frame.gro",
            expected_sha256: "expected",
            actual_sha256: "actual",
            status: "mismatch",
          },
          {
            path: "system.top",
            expected_sha256: "expected",
            actual_sha256: "",
            status: "missing",
          },
        ],
      }),
    });
    openTab3();

    fireEvent.change(screen.getByPlaceholderText("请输入本地绝对目录路径..."), {
      target: { value: "/tmp/molforge-bundles/tampered" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Verify existing bundle" }));

    await waitFor(() => expect(verify).toHaveBeenCalledWith("/tmp/molforge-bundles/tampered"));
    expect(await screen.findByText("溯源异常 · 1 处不匹配 / 1 处缺失")).toBeTruthy();
    expect(screen.getByText("frame.gro → SHA-256 不匹配")).toBeTruthy();
    expect(screen.getByText("system.top → 文件缺失")).toBeTruthy();
    expect(screen.getByText("manifest.json is invalid")).toBeTruthy();
  });

  it("surfaces zero-artifact fail-closed summary badges and EMPTY category tag", async () => {
    const verify = vi.spyOn(molApi, "verifyOpvBundle").mockResolvedValue({
      ok: true,
      report: report({
        ok: false,
        checked_files: 0,
        mismatches: 0,
        missing_files: 0,
        errors: ["bundle declares no verifiable artifact SHA-256 digests"],
        checks: [],
      }),
    });
    openTab3();

    fireEvent.change(screen.getByPlaceholderText("请输入本地绝对目录路径..."), {
      target: { value: "/tmp/molforge-bundles/empty" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Verify existing bundle" }));

    await waitFor(() => expect(verify).toHaveBeenCalledWith("/tmp/molforge-bundles/empty"));
    expect(await screen.findByText("无有效核验制品 (0 文件)")).toBeTruthy();
    expect(screen.getByText("1 项清单/协议错误")).toBeTruthy();
    expect(screen.getByText("EMPTY")).toBeTruthy();
    expect(screen.getByText("bundle declares no verifiable artifact SHA-256 digests")).toBeTruthy();
  });

  it("surfaces unreadable/malformed digest count and DIGEST/SCHEMA category tags", async () => {
    const verify = vi.spyOn(molApi, "verifyOpvBundle").mockResolvedValue({
      ok: true,
      report: report({
        ok: false,
        checked_files: 2,
        mismatches: 0,
        missing_files: 0,
        errors: [
          "invalid sha256 digest for artifact 'system.itp'",
          "unexpected bundle.json schema: 'dynamol.run_bundle.v2'",
        ],
        checks: [
          {
            path: "system.itp",
            expected_sha256: "deadbeef",
            actual_sha256: "",
            status: "unreadable",
          },
        ],
      }),
    });
    openTab3();

    fireEvent.change(screen.getByPlaceholderText("请输入本地绝对目录路径..."), {
      target: { value: "/tmp/molforge-bundles/bad-digest" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Verify existing bundle" }));

    await waitFor(() => expect(verify).toHaveBeenCalledWith("/tmp/molforge-bundles/bad-digest"));
    expect(await screen.findByText("1 处不可读/畸形摘要")).toBeTruthy();
    expect(screen.getByText("2 项清单/协议错误")).toBeTruthy();
    expect(screen.getByText("DIGEST")).toBeTruthy();
    expect(screen.getByText("SCHEMA")).toBeTruthy();
    expect(screen.getByText("system.itp → 不可读/畸形摘要或非法路径")).toBeTruthy();
  });

  it("formats PASS and FAIL bundle verification reports into structured Markdown", () => {
    const okMd = formatBundleVerificationMarkdown(report());
    expect(okMd).toContain("# MolForge OPV Bundle Verification Report");
    expect(okMd).toContain("- Status: PASS");
    expect(okMd).toContain("Checked Files: 7 | Mismatches: 0 | Missing: 0");
    expect(okMd).not.toContain("## Failed Artifact Checks");

    const failMd = formatBundleVerificationMarkdown(
      report({
        ok: false,
        checked_files: 1,
        mismatches: 1,
        errors: ["invalid sha256 digest for artifact 'system.itp'"],
        checks: [
          {
            path: "frame.gro",
            expected_sha256: "aaa",
            actual_sha256: "bbb",
            status: "mismatch",
          },
        ],
      })
    );
    expect(failMd).toContain("- Status: FAIL");
    expect(failMd).toContain("## Failed Artifact Checks");
    expect(failMd).toContain("- `frame.gro`: mismatch");
    expect(failMd).toContain("## Manifest & Protocol Errors");
    expect(failMd).toContain("- [DIGEST] invalid sha256 digest for artifact 'system.itp'");
  });

  it("copies bundle verification diagnostics as Markdown and JSON to the clipboard", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    const origClipboard = Object.getOwnPropertyDescriptor(navigator, "clipboard");
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });

    try {
      const sampleReport = report({
        ok: false,
        checked_files: 0,
        errors: ["bundle declares no verifiable artifact SHA-256 digests"],
      });
      vi.spyOn(molApi, "verifyOpvBundle").mockResolvedValue({
        ok: true,
        report: sampleReport,
      });
      openTab3();

      fireEvent.change(screen.getByPlaceholderText("请输入本地绝对目录路径..."), {
        target: { value: "/tmp/molforge-bundles/copy-test" },
      });
      fireEvent.click(screen.getByRole("button", { name: "Verify existing bundle" }));

      const copyMdBtn = await screen.findByRole("button", {
        name: "Copy bundle report as Markdown",
      });
      fireEvent.click(copyMdBtn);
      await waitFor(() => {
        expect(screen.getByRole("status").textContent).toBe("已复制 Markdown");
      });
      expect(writeText).toHaveBeenCalledWith(formatBundleVerificationMarkdown(sampleReport));

      fireEvent.click(screen.getByRole("button", { name: "Copy bundle report as JSON" }));
      await waitFor(() => {
        expect(screen.getByRole("status").textContent).toBe("已复制 JSON");
      });
      const jsonArg = writeText.mock.calls[1][0] as string;
      expect(JSON.parse(jsonArg)).toEqual(sampleReport);
    } finally {
      if (origClipboard) {
        Object.defineProperty(navigator, "clipboard", origClipboard);
      } else {
        Reflect.deleteProperty(navigator, "clipboard");
      }
    }
  });

  it("persists, deduplicates, caps, and fail-safes recent verified bundle directories", () => {
    const store = new Map<string, string>();
    const mockStorage = {
      getItem: (k: string) => store.get(k) ?? null,
      setItem: (k: string, v: string) => {
        store.set(k, v);
      },
      removeItem: (k: string) => {
        store.delete(k);
      },
    };

    // Corrupt JSON fails closed to empty list
    store.set(OPV_RECENT_BUNDLE_DIRS_KEY, "{not-valid-json");
    expect(loadRecentBundleDirs(mockStorage)).toEqual([]);

    let dirs: string[] = [];
    for (let i = 1; i <= OPV_RECENT_BUNDLE_DIRS_LIMIT + 2; i++) {
      dirs = recordRecentBundleDir(dirs, ` /tmp/bundles/run-${i} `, mockStorage);
    }
    expect(dirs).toHaveLength(OPV_RECENT_BUNDLE_DIRS_LIMIT);
    expect(dirs[0]).toBe(`/tmp/bundles/run-${OPV_RECENT_BUNDLE_DIRS_LIMIT + 2}`);

    // Re-recording an existing directory moves it to the front without duplicates
    dirs = recordRecentBundleDir(dirs, "/tmp/bundles/run-4", mockStorage);
    expect(dirs[0]).toBe("/tmp/bundles/run-4");
    expect(dirs.filter((d) => d === "/tmp/bundles/run-4")).toHaveLength(1);
    expect(loadRecentBundleDirs(mockStorage)).toEqual(dirs);

    clearRecentBundleDirs(mockStorage);
    expect(loadRecentBundleDirs(mockStorage)).toEqual([]);
  });

  it("renders recent verified bundle chips for one-click re-verification and supports clearing", async () => {
    const verify = vi.spyOn(molApi, "verifyOpvBundle").mockImplementation(async (dir) => ({
      ok: true,
      report: report({ bundle_dir: dir }),
    }));
    openTab3();

    const dirInput = screen.getByPlaceholderText("请输入本地绝对目录路径...") as HTMLInputElement;
    fireEvent.change(dirInput, { target: { value: "/tmp/molforge-bundles/pm6-y6" } });
    fireEvent.click(screen.getByRole("button", { name: "Verify existing bundle" }));

    const chip = await screen.findByRole("button", {
      name: "Re-verify recent bundle /tmp/molforge-bundles/pm6-y6",
    });
    expect(verify).toHaveBeenCalledTimes(1);

    // Change input to something else, then click the recent chip to restore & re-verify
    fireEvent.change(dirInput, { target: { value: "/tmp/other" } });
    fireEvent.click(chip);
    await waitFor(() => {
      expect(verify).toHaveBeenCalledTimes(2);
    });
    expect(verify).toHaveBeenLastCalledWith("/tmp/molforge-bundles/pm6-y6");
    expect(dirInput.value).toBe("/tmp/molforge-bundles/pm6-y6");

    // Clear recent list
    fireEvent.click(screen.getByRole("button", { name: "Clear recent bundle directories" }));
    expect(screen.queryByLabelText("Recent verified bundle directories")).toBeNull();
    expect(loadRecentBundleDirs()).toEqual([]);
  });
});
