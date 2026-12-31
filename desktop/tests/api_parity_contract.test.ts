import { afterEach, describe, expect, it, vi } from "vitest";
import fs from "node:fs";
import path from "node:path";
import { molApi, type BundleVerificationReport } from "../src/services/api";

function readServerRouteSources(): string {
  const srcDir = path.resolve(__dirname, "../../molforge-core/crates/molforge-server/src");
  const files: string[] = [path.join(srcDir, "main.rs"), path.join(srcDir, "lib.rs")];
  const routesDir = path.join(srcDir, "routes");
  if (fs.existsSync(routesDir)) {
    for (const entry of fs.readdirSync(routesDir)) {
      if (entry.endsWith(".rs")) {
        files.push(path.join(routesDir, entry));
      }
    }
  }
  return files.map((f) => fs.readFileSync(f, "utf-8")).join("\n");
}

describe("API Parity Contract Verification", () => {
  it("ensures every frontend endpoint in api.ts is implemented in molforge-server", () => {
    const apiTsPath = path.resolve(__dirname, "../src/services/api.ts");
    const serverSrc = readServerRouteSources();

    expect(fs.existsSync(apiTsPath)).toBe(true);
    expect(serverSrc.length).toBeGreaterThan(1000);

    const apiTsContent = fs.readFileSync(apiTsPath, "utf-8");

    // Extract all "/api/..." string literals from api.ts
    const endpointRegex = /"(\/api\/[a-zA-Z0-9_/]+)"/g;
    const frontendEndpoints = new Set<string>();

    let match: RegExpExecArray | null;
    while ((match = endpointRegex.exec(apiTsContent)) !== null) {
      frontendEndpoints.add(match[1]);
    }

    expect(frontendEndpoints.size).toBeGreaterThan(25);

    const missingInBackend: string[] = [];
    for (const endpoint of frontendEndpoints) {
      if (!serverSrc.includes(`"${endpoint}"`)) {
        missingInBackend.push(endpoint);
      }
    }

    if (missingInBackend.length > 0) {
      console.error("Missing endpoints in Rust molforge-server:", missingInBackend);
    }

    expect(missingInBackend).toEqual([]);
  });

  it("ensures critical scientific routes (/api/ai/chat, clean_3d, insert_fragment, inspect_smiles, run_external) exist", () => {
    const serverSrc = readServerRouteSources();

    const criticalRoutes = [
      "/api/ai/chat",
      "/api/ai/eval",
      "/api/ai/doctor",
      "/api/edit/clean_3d",
      "/api/edit/insert_fragment",
      "/api/library/inspect_smiles",
      "/api/qc/run_external",
      "/api/document",
      "/api/atoms",
      "/api/elements",
      "/api/fragments",
      "/api/qc/tight_binding",
      "/api/qc/run_calchem",
      "/api/qc/run_xtb",
    ];

    for (const route of criticalRoutes) {
      expect(serverSrc).toContain(`"${route}"`);
    }
  });

  it("ensures /api/ai/doctor exposes code_mode_catalog in both backend and frontend contracts", () => {
    const serverSrc = readServerRouteSources();

    // Backend single source of truth serializes the 34-fn catalogue.
    expect(serverSrc).toContain("code_mode_catalog");
    expect(serverSrc).toContain("host_api_catalog");

    const apiTsPath = path.resolve(__dirname, "../src/services/api.ts");
    const apiTsContent = fs.readFileSync(apiTsPath, "utf-8");
    expect(apiTsContent).toContain("code_mode_catalog");
    expect(apiTsContent).toContain("HostFunctionSpec");
  });

  it("ensures code_mode_catalog carries structured params and return_type", () => {
    // Rust single source of truth in eval_vm.rs exposes HostParamSpec + defaults.
    const evalVmPath = path.resolve(
      __dirname,
      "../../molforge-core/crates/molforge-server/src/eval_vm.rs"
    );
    expect(fs.existsSync(evalVmPath)).toBe(true);
    const evalVmSrc = fs.readFileSync(evalVmPath, "utf-8");
    expect(evalVmSrc).toContain("HostParamSpec");
    expect(evalVmSrc).toContain("default_value");
    expect(evalVmSrc).toContain("return_type");

    // Frontend contract types keep the same field names (optional for parity
    // with older backends).
    const apiTsPath = path.resolve(__dirname, "../src/services/api.ts");
    const apiTsContent = fs.readFileSync(apiTsPath, "utf-8");
    expect(apiTsContent).toContain("HostParamSpec");
    expect(apiTsContent).toContain("params?: HostParamSpec[]");
    expect(apiTsContent).toContain("return_type?: string");

    // The pure-function module is wired to the console (no orphan module).
    const catalogModule = path.resolve(
      __dirname,
      "../src/components/common/codeModeCatalog.ts"
    );
    expect(fs.existsSync(catalogModule)).toBe(true);
    const catalogSrc = fs.readFileSync(catalogModule, "utf-8");
    expect(catalogSrc).toContain("resolveFunctionParams");
    expect(catalogSrc).toContain("formatRhaiLiteral");
    expect(catalogSrc).toContain("buildParameterizedCall");
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("sends POST /api/opv/verify-bundle and parses BundleVerificationReport", async () => {
    const mockReport: BundleVerificationReport = {
      ok: true,
      bundle_dir: "/tmp/opv_bundle",
      schema_versions: ["dynamol.run_bundle.v1", "provenance.v1", "molnova.scene.v1"],
      checked_files: 4,
      mismatches: 0,
      missing_files: 0,
      errors: [],
      checks: [
        {
          path: "system.gro",
          expected_sha256: "a".repeat(64),
          actual_sha256: "a".repeat(64),
          status: "ok",
        },
      ],
    };
    const fetchMock = vi.fn().mockResolvedValue({
      ok: true,
      status: 200,
      json: async () => ({ ok: true, report: mockReport }),
      text: async () => JSON.stringify({ ok: true, report: mockReport }),
    });
    vi.stubGlobal("fetch", fetchMock);

    const res = await molApi.verifyOpvBundle("/tmp/opv_bundle");
    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toContain("/api/opv/verify-bundle");
    expect(init.method).toBe("POST");
    expect(JSON.parse(String(init.body))).toEqual({ bundle_dir: "/tmp/opv_bundle" });
    expect(res.ok).toBe(true);
    expect(res.report.checked_files).toBe(4);
    expect(res.report.mismatches).toBe(0);
    expect(res.report.schema_versions).toContain("dynamol.run_bundle.v1");
  });
});
