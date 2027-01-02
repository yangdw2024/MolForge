# Changelog

All notable changes to **MolForge** are documented in this file.

## v0.45.0 (2026-12-31)

### Rust Core & Server Security
- **Core Document & Project HTTP Routes Security Audit & Inline `/api/open` Path Hardening (`document.rs` & `eval_mcp_security_v026.rs`)**:
  - Fixed a genuine security bypass in `POST /api/open` (`molforge-core/crates/molforge-server/src/routes/document.rs`) where inline `content` / `content_base64` uploads bypassed path-traversal and extension allowlist validation; added `validate_inline_document_path` to fail-closed with HTTP `400` on empty/NUL/absolute/traversing paths or disallowed extensions.
  - Added 3 HTTP security integration tests in `molforge-core/crates/molforge-server/tests/eval_mcp_security_v026.rs` (`28 -> 31`, Rust workspace tests `123 -> 126`) covering `/api/open`, `/api/export`, `/api/project/{export,import}_mforge_bytes`, `/api/project/{save,open}_mforge`, `/api/build/preset`, and `/api/build/smiles` for `401` auth enforcement, `400`/`404` fail-closed validation, path/extension safety, and authenticated roundtrips.
- **Remaining OPV HTTP Routes Security Coverage & Dimer `d_pi_ang` Validation Fix (`analysis.rs` & `eval_mcp_security_v026.rs`)**:
  - Hardened `POST /api/opv/build_dimer_3d` in `molforge-core/crates/molforge-server/src/routes/analysis.rs` to reject negative or non-finite `d_pi_ang` values fail-closed with HTTP `400`.
  - Added 3 HTTP security integration tests in `molforge-core/crates/molforge-server/tests/eval_mcp_security_v026.rs` (`25 -> 28`, Rust workspace tests `120 -> 123`) covering `/api/opv/export_molecule`, `/api/opv/import_molecule`, `/api/opv/build_dimer_3d`, `/api/opv/build_blend_box_3d`, `/api/opv/qc_couplings`, and `/api/opv/fit_dihedral_rb` for `401` auth enforcement, `4xx` fail-closed validation (malformed JSON, invalid schema/XYZ, empty/non-finite dihedral scans, extreme counts), and authenticated `200`/structured responses.
- **OPV OCSR, Evaporation Slab & Data Lake HTTP Security Tests (`eval_mcp_security_v026.rs`)**:
  - Added `http_get_with_status` helper and 2 HTTP security integration tests covering `/api/opv/ocsr_extract`, `/api/opv/build_evap_slab_3d`, and `/api/opv/lake/{status,search,load,screen}` (`eval_mcp_security_v026`: `23 -> 25`, Rust workspace tests: `118 -> 120`).
  - Verified unauthenticated `401` rejection, malformed JSON `400` fail-closed handling, unsafe `image_path` traversal/extension/NUL-byte blocking on OCSR extraction, invalid XYZ rejection on evaporation slab generation, and valid authenticated `200` responses across all covered endpoints.
- **External `.itp` Absolute `#include` Path Hardening & OPV HTTP Write-Endpoint Security Tests (`opv_forcefield.rs` & `eval_mcp_security_v026.rs`)**:
  - Hardened `parse_external_itp` in `molforge-core/crates/molforge-core/src/opv_forcefield.rs` to reject Unix absolute (`/...`), UNC/backslash-rooted (`\...`), Windows drive-prefixed (`C:...`), and traversal (`..`) `#include` directives after stripping `#include` and quote/angle delimiters (fixing a gap where Unix absolute `#include` paths were previously accepted).
  - Added 2 HTTP integration security tests in `molforge-core/crates/molforge-server/tests/eval_mcp_security_v026.rs` (`21 -> 23`, Rust workspace `116 -> 118`) covering Bearer auth enforcement (401), malformed payload fail-closed handling (400), unsafe `#include` rejection, and authenticated happy-path roundtrips for `/api/opv/import_itp`, `/api/opv/refine_itp`, and `/api/opv/batch_ingest`.

### Desktop OPV Pipeline
- **Modular 3D Dimer & Periodic Blend Box Panel Extraction (`OpvDimerBlendPanel.tsx` & `OpvPipelineModal.tsx`)**:
  - Extracted Tab 3 (`builder3d`: donor/acceptor face-on π-π dimer SVD builder and Packmol-style periodic blend box builder) from `OpvPipelineModal.tsx` into a self-contained `desktop/src/components/editor/opv/OpvDimerBlendPanel.tsx` component, reducing `OpvPipelineModal.tsx` from `39.1 kB` to `29.3 kB` (~25% further reduction; >53% down from its original `63.5 kB` footprint).
  - Added 4 isolated Vitest component tests in `desktop/tests/opv_dimer_blend_panel.test.tsx` covering dimer build + `"split"` layout transition, periodic blend box build + `"3d"` layout transition, error propagation + busy reset, and busy-state button disabling (Desktop tests crossed 100: `97 -> 101` across `12/12` files, 0 `act(...)` warnings).
- **Modular Literature OCSR & Visual Verification Panel Extraction (`OpvVisualVerifyPanel.tsx` & `OpvPipelineModal.tsx`)**:
  - Extracted Tab 1 (`verify`: literature OCSR / built-in OPV scaffold hints, `OSC_AI_Lake` `n=1` polymer repeat-unit / random-terpolymer inputs, 2D Kekulé visual diff preview, and `opv.molecule.v1` JSON export/import) from `OpvPipelineModal.tsx` into a self-contained `desktop/src/components/editor/opv/OpvVisualVerifyPanel.tsx` component (reducing `OpvPipelineModal.tsx` from `55.8 kB` / 1,305 lines to `39.1 kB` / 953 lines, ~30% smaller, while preserving `manualSmiles` synchronization with the MD bundle exporter).
  - Added 4 isolated Vitest component tests in `desktop/tests/opv_visual_verify_panel.test.tsx` covering conditional polymer `n=1` fields, `molApi.opvOcsrExtract` preview rendering + JSON payload population, fail-closed invalid JSON import error handling, and busy-state button disabling (`93 -> 97` desktop tests across `11/11` files, 0 `act(...)` warnings).
- **Modular Bundle Verification Result Panel Extraction (`OpvBundleVerifyPanel.tsx` & `OpvPipelineModal.tsx`)**:
  - Extracted the OPV SHA-256 provenance bundle verification result card (status banner, schema badges, fail-closed failure summary for 0-file / unreadable digest / manifest error states, classified error tags, and `Copy Markdown` / `Copy JSON` actions) along with `classifyBundleErrorTag` and `formatBundleVerificationMarkdown` into `desktop/src/components/editor/opv/OpvBundleVerifyPanel.tsx` (re-exporting `formatBundleVerificationMarkdown` from `OpvPipelineModal.tsx` for full backwards compatibility), reducing `OpvPipelineModal.tsx` by ~150 lines (`63.5 kB -> 55.8 kB`) with zero behavior regression across all 9 OPV bundle verification tests.

### Desktop Code Mode
- **Modular API Catalog Panel Extraction (`CodeModeApiCatalogPanel.tsx` & `CodeModeConsole.tsx`)**:
  - Extracted the self-contained API Catalog toggle, search & category filter bar, host function list, parameterized call configuration form (checkbox/number/text/multiline drag-and-drop + file loader), call preview, and `Insert Call` / `Run Call` controls along with `CODE_MODE_CATALOG_CATEGORIES` and `functionCallTemplate` into `desktop/src/components/common/CodeModeApiCatalogPanel.tsx`, reducing `CodeModeConsole.tsx` by ~410 lines (`41.0 kB -> 22.6 kB`, ~45% smaller) with zero behavior regression across all 41 existing Code Mode console tests.
  - Added 4 focused unit & component tests in `desktop/tests/code_mode_api_catalog_panel.test.tsx` (`9 -> 10` Desktop test files, `89 -> 93` Vitest tests, 0 `act(...)` warnings).
- **Modular Output & Logs Panel Subcomponent Extraction (`CodeModeOutputPanel.tsx` & `CodeModeConsole.tsx`)**:
  - Extracted the Code Mode structured output (`Table` / `JSON`), export toolbar (`Copy Output` / `Export JSON` / `Export CSV` / `Export JSONL` / `Export SDF`), table keyword filter / `Passed Only` / sortable column headers (`aria-sort`), SDF row `Load` action, and `Logs` viewer (`Copy Logs` / `Clear Logs`) into a dedicated pure view subcomponent `desktop/src/components/common/CodeModeOutputPanel.tsx`, shrinking `CodeModeConsole.tsx` by ~260 lines (`52.6 kB -> 41.0 kB`) with zero behavior regression across all 41 Code Mode console tests.
- **Modular Run History Subcomponent Extraction (`CodeModeHistoryPanel.tsx` & `CodeModeConsole.tsx`)**:
  - Extracted the self-contained Run History panel (`Toggle run history`, Export/Import JSON, search & `All`/`OK`/`Error` status filters, Load/Re-run actions, and `Clear History`) plus its internal file input ref into a dedicated typed pure view component `desktop/src/components/common/CodeModeHistoryPanel.tsx`, reducing `CodeModeConsole.tsx` by ~130 lines with zero behavior regression (`89/89` Desktop Vitest tests passing) and ensuring loading a historical script also clears stale recipe-reset status feedback.
- **Active Built-in Recipe Tracking & One-Click Reset Recipe (`CodeModeConsole.tsx`)**:
  - Tracked the active built-in recipe (`activeRecipeId` with `aria-pressed` indicator) and added a disabled-when-unchanged **`Reset Recipe`** button (`aria-label="Reset Recipe"`) that restores the active template's default script with `role="status"` feedback (`Reset to <Recipe Label>`) and automatically clears status feedback on subsequent edits or recipe switches.
  - Added 2 Vitest tests in `desktop/tests/code_mode_console.test.tsx` (`39 -> 41`, Desktop total `87 -> 89`, 0 `act(...)` warnings).
- **One-Click Copy Logs & Clear Logs (`CodeModeConsole.tsx`)**:
  - Added a `Logs (N)` header bar above the Rhai `print(...)` log viewer with **`Copy Logs`** (`aria-label="Copy Logs"`, `role="status"` feedback `Copied logs` / graceful `Clipboard unavailable` fallback) and **`Clear Logs`** (`aria-label="Clear Logs"`, clears logs and log copy feedback without discarding Output JSON).
  - Added 2 Vitest tests in `desktop/tests/code_mode_console.test.tsx` (`37 -> 39`, Desktop total `85 -> 87`).
- **One-Click Copy Output & Copy Diagnostic (`CodeModeConsole.tsx`)**:
  - Added **`Copy Output`** (`aria-label="Copy Output JSON"`) next to `Export JSON` and **`Copy Diagnostic`** (`aria-label="Copy diagnostic"`) inside structured error alerts, with `role="status"` clipboard feedback (`Copied JSON` / `Copied diagnostic` / graceful `Clipboard unavailable` fallback) reset automatically on each new script run.
  - Added 2 Vitest tests in `desktop/tests/code_mode_console.test.tsx` (`35 -> 37`, Desktop total `81 -> 83`).
- **Run History Search & Status Filter (`codeModeCatalog.ts` & `CodeModeConsole.tsx`)**:
  - Exported `CodeModeHistoryStatusFilter` and `filterHistoryEntries` and added a live search box (`Filter run history`) plus `All` / `OK` / `Error` status filter pills with entry counts and empty-match feedback inside the Run History panel; clearing history also resets active search/status filters.
  - Added 2 Vitest tests in `desktop/tests/code_mode_console.test.tsx` (`33 -> 35`, Desktop total `79 -> 81`).
- **Multiline Parameter Binary-Extension Guard & One-Click Clear (`codeModeCatalog.ts` & `CodeModeConsole.tsx`)**:
  - Added fail-closed `DISALLOWED_PARAM_BINARY_EXTENSIONS` validation inside `validateMultilineParamFile` (blocking `.png`, `.jpg`, `.pdf`, `.zip`, `.exe`, `.cdx`, etc. with a clear plain-text format hint before `FileReader` reads the file) and added a disabled-when-empty **`Clear`** button inside multiline parameter forms that resets both textarea content and file status/alert badges.
  - Extended unit & component Vitest coverage in `desktop/tests/code_mode_console.test.tsx` for binary extension rejection (case-insensitive `.PDF`, ChemDraw binary `.cdx`, `.png`, `.zip`, `.exe`) and one-click `Clear` state reset.
- **Multiline Parameter Drag & Drop File Loading (`CodeModeConsole.tsx`)**:
  - Extracted shared `loadParamFile` pipeline and wired `onDragOver` / `onDragLeave` / `onDrop` drop zones around multiline molecular parameter fields (`screen_sdf`, `load_sdf_record`, `export_sdf_subset`, `import_xyz`, `import_mol`, `import_pdb`, `import_cdxml`), with dashed visual highlight (`data-drag-active`), inline drop hint, CRLF-to-LF normalization, and fail-closed 512 KiB size-cap validation.
  - Added Vitest regression test covering drag-over/drag-leave highlight state, valid `.xyz` drop loading, and oversized drop rejection without clobbering existing input (`code_mode_console.test.tsx` `32 -> 33`, Desktop total `76 -> 77`).
- **Multiline Parameter Local File Loader (`CodeModeConsole.tsx` & `codeModeCatalog.ts`)**:
  - Added a **`Load File`** action and inline status/error feedback inside multiline molecular parameter forms (`screen_sdf`, `load_sdf_record`, `export_sdf_subset`, `import_xyz`, `import_mol`, `import_pdb`, `import_cdxml`), with per-function file-extension filters (`multilineParamFileAccept`), CRLF-to-LF normalization, and fail-closed empty / 512 KiB size-cap validation (`validateMultilineParamFile`).
  - Added 2 Vitest regression tests covering extension filters, size-cap boundaries, local `.sdf` loading, and fail-closed empty/oversized rejection without clobbering existing input (Desktop tests `72 -> 74`).

### Security & Provenance Verification
- **HTTP `/api/opv/export_md_bundle` & `/api/opv/handoff` Security Boundary & Roundtrip Regression Tests (`eval_mcp_security_v026.rs`)**:
  - Added `http_opv_export_md_bundle_enforces_auth_path_safety_and_roundtrips_with_verify` and `http_opv_handoff_enforces_auth_path_and_wavefunction_extension_safety` exercising live `molforge-server` HTTP endpoints for Bearer auth (`401`), malformed JSON (`400`), missing/empty/relative/traversal/NUL-byte/protected-system `out_dir` (`400`), disallowed `wavefunction_path` extensions & traversal (`400`), valid `launch: false` handoff (`200`), and end-to-end `export_md_bundle` -> `verify-bundle` provenance roundtrip (`200`, `report.ok == true`, `checked_files > 0`) (`eval_mcp_security_v026` `19 -> 21`, Rust workspace `114 -> 116`).
- **HTTP `/api/opv/verify-bundle` Fail-Closed Boundary & Corrupt-Manifest Regression Tests (`eval_mcp_security_v026.rs`)**:
  - Factored `http_post_raw` out of `http_post_json` and added `http_opv_verify_bundle_fail_closed_on_malformed_requests_and_corrupt_manifests` exercising a live `molforge-server` over HTTP for malformed JSON payloads (`400`), empty/whitespace/NUL-byte/protected-system `bundle_dir` values (`400`), non-existent directories (`200` with `report.ok == false`), zero-artifact stripped bundles (`checked_files == 0`, `"no verifiable artifact"`), malformed SHA-256 digests (`"invalid sha256"`), and unsupported `dynamol.run_bundle.v2` schemas (`"unexpected bundle.json schema"`) (`eval_mcp_security_v026` `18 -> 19`, Rust workspace `113 -> 114`).
- **OPV Bundle Verifier Recent Directories History (`OpvPipelineModal.tsx`)**: Added fail-safe persisted recent verified bundle directory helpers (`loadRecentBundleDirs`, `recordRecentBundleDir`, `clearRecentBundleDirs`, deduplicated and capped at 5) plus a compact one-click re-verify chip bar and `清空` button in Tab 3 (`opv_bundle_verify.test.tsx` expanded from `7` to `9` tests; Desktop total `85/85`).
- **OPV Bundle Verifier One-Click Diagnostic Report Copy (`OpvPipelineModal.tsx`)**: Exported `formatBundleVerificationMarkdown` and added one-click `复制 Markdown` / `复制 JSON` clipboard actions with `role="status"` feedback in the OPV Bundle verification panel, enabling researchers to paste structured provenance audit reports directly into issues, PRs, or lab notebooks (`opv_bundle_verify.test.tsx` expanded from `5` to `7` tests; Desktop total `79/79`).
- **CLI `--verify-bundle` Fail-Closed Exit-Code & JSON Diagnostics Tests (`cli_smoke_v021.rs`)**:
  - Added `cli_verify_bundle_fail_closed_zero_artifact_malformed_digest_and_schema` verifying real binary exit codes and structured JSON diagnostics for missing `<dir>` (exit `2`), zero-artifact stripped bundles (exit `1`, `checked_files == 0`, `"no verifiable artifact"`), malformed SHA-256 digests (exit `1`, `"invalid sha256"`), and unsupported `dynamol.run_bundle.v2` schemas (exit `1`, `"unexpected bundle.json schema"`) (Rust tests `112 -> 113`).
- **Desktop OPV Bundle Fail-Closed Diagnostics (`OpvPipelineModal.tsx`)**:
  - Added a structured failure summary bar surfacing zero-artifact fail-closed rejections (`无有效核验制品 (0 文件)`), unreadable/malformed SHA-256 counts, manifest/protocol error counts, and categorized diagnostic tags (`EMPTY` / `DIGEST` / `SCHEMA` / `PATH` / `JSON` / `ERROR`) alongside 2 new Vitest regression tests (`opv_bundle_verify.test.tsx` `3 -> 5`, Desktop total `74 -> 76`).
- **Fail-Closed `verify_dynamol_run_bundle` Hardening (`molforge-core`)**:
  - Added strict 64-character hex SHA-256 validation (`is_valid_sha256_hex`) inside `record_expected` so truncated, empty, or malformed digests in `bundle.json` / `provenance.json` always fail closed with explicit diagnostics instead of silently passing or skipping.
  - Rejected non-array `provenance.json` `artifacts`, artifact entries missing a valid `path` or `sha256`, and stripped bundles declaring zero verifiable artifact digests (`checked_files == 0` now enforces `ok: false`).
  - Zero production `.unwrap()` / `.expect()` / `panic!` violations (`verify_architecture_gates.py` 0 violations).
- **Cross-Version Schema Compatibility & Fail-Closed Matrix Tests (`opv_ecosystem_e2e.rs`)**:
  - Added `verify_dynamol_run_bundle_cross_version_schema_and_fail_closed_matrix` covering legacy minimal bundles (omitting optional `qc_couplings` / `sha256_chain` with `mdp_file` alias), forward-compatible extra fields across all three manifests, empty-artifact bypass attempts, malformed/empty SHA-256 digests, unsupported `v2` schema versions, corrupt `molnova_scene.json`, and conflicting cross-manifest digests (Rust tests `111 -> 112`).

## v0.44.0 (2026-12-31)

- **第 36 个 Rhai 宿主 API `export_sdf_subset(text, indices_csv) -> string` (`molforge-core/crates/molforge-server/src/eval_vm.rs`)**: 在单一事实源 `HOST_API_CATALOG` 中新增 `export_sdf_subset`（`category: "export"`、`mutates: false`），支持按 1-based 逗号/空白分隔索引列表从 `$$$$` 多记录 SDF 载荷中零 panic 保序去重抽取命中子集（自动忽略非法/0/越界索引，单次上限 500 条防内存膨胀，且不修改当前活动分子）；同步将 CLI `--help`、MCP `molforge_eval`、`lib.rs` 及全链路契约测试从 `35 → 36` 对齐，新增 `export_sdf_subset_preserves_order_deduplicates_and_ignores_invalid_indices` 单元测试（Rust 全量测试 110 → 111）。
- **Code Mode 批筛表格一键导出多记录 `.sdf` 命中子集 (`desktop/src/components/common/codeModeCatalog.ts` + `CodeModeConsole.tsx`)**: 新增纯函数 `buildExportSdfSubsetScript(script, recordIndices)` 并扩展 `isMultilineParam` 覆盖 `export_sdf_subset.text`；当 `CodeModeConsole` 展示 `screen_sdf` 批筛表且存在有效 `ok: true` 命中行时，操作条自动渲染 **`Export SDF`** 按钮，按当前筛选并排序后的命中行顺序在后台调用 `export_sdf_subset` 下载 `molforge-screened-hits.sdf`（`chemical/x-mdl-sdfile;charset=utf-8`）同时保留当前批筛表；补齐纯函数与组件回归测试（前端全量测试 70 → 72，零 `act(...)` 警告；主入口稳定保持 `76.50 kB`）。

## v0.43.0 (2026-12-31)

- **Code Mode 表格切片 JSONL（NDJSON）导出与 OPV 拓扑自检模板 (`desktop/src/components/common/codeModeCatalog.ts` + `CodeModeConsole.tsx`)**: 新增纯函数 `serializeTableJsonl(rows)` 与 `serializeOutputJsonl(value)`（对表格型输出按行序列化为标准 NDJSON，空切片返回 `""`，非表格输出返回 `null`）；在 `CodeModeConsole` 操作条新增 **`Export JSONL`** 按钮（`application/x-ndjson;charset=utf-8`，自动导出当前经过关键字过滤、`Passed Only` 筛选与列排序后的命中行，非表格输出自动隐藏），打通批筛表向 Python / pandas / OPV 下游管线的直接流式衔接；同时在 `CODE_MODE_RECIPES` 中新增第 5 套内置脚本 **`OPV Topology Audit`**，一键审计当前分子的分子式、分子量、环数、自旋态与拓扑 Lint 状态。
- **JSONL 序列化与组件回归测试 (`desktop/tests/code_mode_console.test.tsx`)**: 新增纯函数单测与组件测试，覆盖空切片/非表格拒止、NDJSON 逐行解析回环、`OPV Topology Audit` 模板载入、组合 `Passed Only` + 列排序后导出的 `.jsonl` Blob 内容断言与非表格态按钮隐藏（前端全量测试 68 → 70，零 `act(...)` 警告；Rust 全量测试 110/110 全绿；桌面端主入口稳定保持 `76.50 kB`）。

## v0.42.0 (2026-12-31)

- **桌面端前端路由与重型弹窗代码拆分 (`desktop/src/App.tsx` + `desktop/src/views/EditorView.tsx`)**: 将 `App.tsx` 中 8 个顶层视图（`OverviewView`、`LibraryView`、`EditorView`、`AnalysisView`、`HubView`、`JobsView`、`ReportsView`、`SettingsView`）全部迁移为 `React.lazy` 动态导入并包裹主题适配的 `<Suspense fallback={<RouteLoading />}>`；将 `EditorView.tsx` 中 6 个重型条件弹窗与浮层（`OpvPipelineModal`、`PolymerStudioModal`、`CalculationSetupModal`、`OrbitalLadderModal`、`CoordinatesTableModal`、`AiCopilotLayer`）改为仅在打开态时通过 `<Suspense fallback={null}>` 按需挂载，使 `katex`（`261.81 kB` JS / `29.90 kB` CSS）彻底退出首屏主包。生产构建主入口 `dist/assets/index-*.js` 从 **`485.00 kB`（gzip `134.31 kB`）降至 `76.50 kB`（gzip `23.35 kB`，降幅 `-84.2%`）**，拆出 14 个独立异步 chunk，彻底消除逼近 Vite `500 kB` 阈值的膨胀风险。
- **异步路由切换与零警告回归测试 (`desktop/tests/lazy_routes.test.tsx`)**: 新增异步路由加载单测验证默认 `overview` 路由渲染以及切换至 `analysis`、`settings` 的 `React.lazy` + `Suspense` 异步解析行为，并断言零 React `act(...)` 警告（前端全量测试 67 → 68；Rust 全量测试 110/110 保持全绿）。

## v0.41.0 (2026-12-31)

- **第 35 个 Rhai 宿主 API `load_sdf_record(text, index) -> bool` (`molforge-core/crates/molforge-server/src/eval_vm.rs`)**: 在单一事实源 `HOST_API_CATALOG` 中新增 `load_sdf_record`（`category: "build"`、`mutates: true`），支持按 1-based 索引从 `$$$$` 分隔的多记录 SDF 载荷中零 panic 解析并载入单个分子至当前活动画布，避免 `screen_sdf` 响应夹带完整 MOL 块导致 MCP 输出预算膨胀；越界索引或损坏记录安全返回 `false` 且不污染当前分子；同步将 CLI `--help`、MCP `molforge_eval`、`lib.rs` 及全链路契约测试从 `34 → 35` 对齐（Rust 全量测试 109 → 110）。
- **Code Mode 批筛表格一键回载至画布 (`desktop/src/components/common/codeModeCatalog.ts` + `CodeModeConsole.tsx` + `api.ts`)**: 新增纯函数 `buildLoadSdfRecordScript(script, recordIndex)` 并扩展 `isMultilineParam` 覆盖 `load_sdf_record.text`；当 `CodeModeConsole` 展示 `screen_sdf` 批筛表时，在所有 `ok: true` 命中行自动渲染 **`Load`** 操作按钮，点击即按索引回载至 3D 视口、触发 `onDocumentMutated` 并更新顶部摘要，同时保留当前批筛表便于连续审阅多个命中分子；补齐纯函数与组件回归测试（前端全量测试 66 → 67，零 `act(...)` 警告）。

## v0.40.0 (2026-12-31)

- **OPV / DynaMol 产物包独立 SHA-256 核验与桌面端完整性徽章 (`desktop/src/components/editor/OpvPipelineModal.tsx`)**: 将 `dynamol.run_bundle.v1` 溯源核验从导出结果区块解耦，在 OPV Pipeline（Tab 3）操作条新增独立 **「核验已有溯源包」** 按钮（空目录拦截并自动 `.trim()`），独立展示 SHA-256 完整性状态徽章、核验目录、`schema_versions` 徽章以及失败时的逐文件篡改/缺失/非法路径诊断，无需重新导出即可直接校验已有本地或 HPC 回传产物目录。
- **全链路 HTTP 实机与前端组件回归测试 (`eval_mcp_security_v026.rs` + `desktop/tests/opv_bundle_verify.test.tsx`)**: 新增 `http_opv_verify_bundle_requires_auth_and_detects_tampering` 实机 HTTP 集成测试（验证 401 鉴权拦截、400 缺参/路径穿越拒止、200 合法溯源包核验通过及 1 字节篡改 `frame.gro` 检出，Rust 全量测试 108 → 109）；新增 `opv_bundle_verify.test.tsx` 3 项前端组件测试覆盖空路径校验、独立核验通过徽章及篡改/缺失诊断（前端全量测试 63 → 66，零 `act(...)` 警告）。

## v0.39.0 (2026-12-31)

- **Code Mode 表格行关键字过滤、`Passed Only` 快捷筛选与过滤切片导出 CSV (`desktop/src/components/common/codeModeCatalog.ts` + `CodeModeConsole.tsx`)**: 新增纯函数 `filterTableRows`（全列不区分大小写子串匹配 + 可选 `row.ok === true` 筛选，不修改原数组）与 `serializeTableCsv`（与 `serializeOutputCsv` 共享单一 RFC-4180 序列化实现）；`CodeModeConsole` 表格视图新增过滤输入框、条件 `Passed Only` 切换按钮与 `Reset` 按钮，实时在 `Table (filtered/total)` 徽章展示命中行数，无匹配时展示空态提示，且 `Export CSV` 自动导出当前**已过滤并排序**的命中子集。
- **筛选与切片导出回归测试 (`desktop/tests/code_mode_console.test.tsx`)**: 新增 `filterTableRows` / `serializeTableCsv` 边界单测及 `CodeModeConsole` 组合筛选（`Passed Only` + 排序 + 关键字 + 重置）并断言导出 CSV Blob 内容的组件测试（前端全量测试 61 → 63，零 `act(...)` 警告）。

## v0.38.0 (2026-12-31)

- **Code Mode 表格型输出内联预览、列排序与 `Table / JSON` 视图切换 (`desktop/src/components/common/codeModeCatalog.ts` + `CodeModeConsole.tsx`)**: 新增纯函数 `extractTableModel`、`sortTableRows` 与 `formatTableCell`，并与 `serializeOutputCsv` 共享确定性字段并集逻辑；`sortTableRows` 不修改原数组，支持数值、布尔与不区分大小写字符串排序且始终将缺失值（`null`/`undefined`）沉底；`CodeModeConsole` 对 `screen_sdf` `{ rows: [...] }` 或对象数组输出默认展示带点击列头排序（`aria-sort` + `↑`/`↓` 指示、`ok` 布尔态高亮）的紧凑表格预览，并可在 `Table (N)` 与原始 `JSON` 视图之间一键切换（非表格输出自动隐藏切换条并直显 JSON）。
- **表格模型与排序交互回归测试 (`desktop/tests/code_mode_console.test.tsx`)**: 新增 `extractTableModel` / `sortTableRows` / `formatTableCell` 边界单测（覆盖升序/降序、缺失值沉底、不可变性与浮点格式化），以及 `CodeModeConsole` 表格默认渲染、点击列头排序与 `Table / JSON` 切换组件测试（前端全量测试 59 → 61，零 `act(...)` 警告）。

## v0.37.0 (2026-12-31)

- **Code Mode 结构化结果一键导出 JSON 与 RFC-4180 CSV (`desktop/src/components/common/codeModeCatalog.ts` + `CodeModeConsole.tsx`)**: 新增纯函数 `escapeCsvCell`、`extractTabularRows` 与 `serializeOutputCsv`，自动识别 `screen_sdf` 返回的 `{ rows: [...] }` 批筛表或直接对象数组，按首次出现顺序求字段并集并严格遵循 RFC-4180 规则转义逗号、双引号、CRLF 与嵌套对象；`CodeModeConsole` 输出面板新增紧凑导出工具条，支持任意输出一键下载 `molforge-code-mode-output.json`，表格型输出自动显示 `Export CSV` 一键下载 `molforge-code-mode-output.csv`（复用共享 `triggerBlobDownload` 辅助函数并自动清理 Object URL）。
- **前端组件与 CSV 序列化单测覆盖 (`desktop/tests/code_mode_console.test.tsx`)**: 新增 `serializeOutputCsv` / `escapeCsvCell` / `extractTabularRows` 边界单测（覆盖 `screen_sdf` 正常/坏记录混合字段并集、直接对象数组、特殊字符转义及标量/普通对象返回 `null`），以及 `CodeModeConsole` 导出交互组件测试（验证表格型输出同时展示 JSON/CSV 按钮并触发 Blob 下载，非表格输出仅展示 JSON 按钮，前端全量测试 57 → 59，零 `act(...)` 警告）。

## v0.36.0 (2026-12-31)

- **Code Mode 动态宿主函数计数与内置 `Multi-SDF Screen` 一键批筛 Recipe (`desktop/src/components/common/CodeModeConsole.tsx`)**: 消除标题栏硬编码的 `33 Host Fns` 漂移，改为动态绑定实时 `/api/ai/doctor` 返回的 `catalog.length`（断连回退 `34`）；在 `CODE_MODE_RECIPES` 中新增第 4 个只读内置模板 `Multi-SDF Screen`，将当前活动分子与内置水分子 V2000 拼装为 `$$$$` 分隔的多记录 SDF 载荷并直接调用 `screen_sdf(payload, 50)`，零副作用演示批筛工作流。
- **跨端 Recipe 实机验证与 WebGPU `stride=1` vs `stride=2` 量化显存基准 (`eval_vm.rs` + `code_mode_console.test.tsx` + `webgpu_engine_bench.test.ts`)**: `eval_vm.rs` 新增 `builtin_multi_sdf_recipe_runs_read_only_in_rhai_engine` 验证桌面内置模板在真实 Rhai 引擎中 100% 跑通且活动分子不可变（Rust 全量测试 107 → 108）；`webgpu_engine_bench.test.ts` 新增 `64³` `stride=1` vs `stride=2` 量化基准验证 `>= 3×` 三角形与显存字节节省、球心漂移 `< 0.5·step` 与径向法向 `avg |dot| > 0.99`；`code_mode_console.test.tsx` 新增动态计数与 Recipe 切换测试并消除 `act(...)` 警告（前端测试 55 → 57）。

## v0.35.0 (2026-12-31)

- **第 34 个 Rhai Code Mode 宿主函数 `screen_sdf(text, max_records)` (`molforge-server/src/eval_vm.rs` + `mcp.rs` + `lib.rs` + `main.rs`)**: 在纯 Rust Rhai 沙箱中暴露只读多分子 SDF（`$$$$` 分隔）批筛宿主 API（`category: "inspect"`、`mutates: false`）；`max_records` 钳制在 `1..=500`，基于 `molforge_core::io::split_sdf_records` 逐条调用 `parse_mol_v2000` 并返回 `{ total_in_payload, processed, passed, failed, truncated, rows }`（含分子式、分子量、原子/键/环数与化学校验状态，单条坏记录独立隔离且不修改当前活动分子）；单一事实源目录 `HOST_API_CATALOG`、`--doctor`、HTTP `/api/ai/doctor`、MCP `molforge_eval` 与 `--help` 同步升至 34 项。
- **桌面端 Code Mode 多行 SDF 载荷表单 (`desktop/src/components/common/codeModeCatalog.ts` + `code_mode_console.test.tsx`)**: 扩展 `isMultilineParam` 识别 `screen_sdf` 的 `text` 参数并渲染 `<textarea>`，补齐多行 `$$$$` 载荷的 Rhai 调用串生成单测。
- **端到端与安全回归测试 (`eval_vm.rs` + `eval_mcp_security_v026.rs` + `cli_smoke_v021.rs`)**: 新增 `screen_sdf_screens_multi_record_payload_without_mutating_active_molecule` 单测（覆盖正常/坏记录混合、`max_records` 上下限截断与活动分子不可变性），并在全量宿主函数解析测试中纳管 `screen_sdf`（Rust 全量测试 106 → 107）。

## v0.34.0 (2026-12-30)

- **多分子 `.sdf`（`$$$$` 分隔）拆分与逐条解析 (`molforge-core/src/io.rs`)**: 新增零 panic 纯函数 `split_sdf_records`（支持 LF/CRLF 并跳过末尾空白块）与 `parse_sdf_records`（按记录独立解析，单条畸形记录不会中断同文件其余分子）。
- **`--screen` 多记录 `.sdf` 自动展开与确定性并发扫描 (`molforge-server/src/cli.rs` + `main.rs`)**: 扫描到多分子 `.sdf` 时自动展开为 `file#1`、`file#2`… 逐条筛选并统计 `sdf_records_expanded`；新增 `--jobs <N>` / `-j <N>`（`1..=16`，基于标准库 `std::thread::scope` 无锁分片并在汇总时按原索引排序，保证多线程与单线程输出顺序 100% 一致）。
- **核心与 CLI 端到端回归测试**: `security_malformed_inputs.rs` 新增多记录含坏条目 SDF 隔离测试，`cli_smoke_v021.rs` 新增多记录 SDF 展开/`--strict` 与 `--jobs 4` vs `--jobs 1` 确定性等价测试（Rust 全量测试 103 → 106）。

## v0.33.0 (2026-12-30)

- **斜交（三斜）`.cub` 解析器安全加固与三线性上边界精度修复 (`desktop/src/engine/cubeIsosurface.ts`)**: `parseGaussianCube` 新增 `MAX_CUBE_VOXELS`（`64,000,000`）与 `MAX_CUBE_ATOMS`（`100,000`）防 OOM 上限，对原点、轴向量、格点数与原子行做有限性校验，fail-closed 拒绝含 `NaN`/非法体素值及多轨道打包（`N_MO > 1`）的畸形 `.cub`（不再静默丢弃并错位后续体素），并支持跨行 DSET_IDS MO 头；`sampleCubeTrilinear` 消除 `nx - 1.0001` 导致的格点上边界 `1e-4` 偏差并拦截非有限查询坐标。
- **三斜晶胞端到端保真回归套件 (`desktop/tests/webgpu_engine_bench.test.ts`)**: 新增 4 项确定性回归测试（前端测试 51 → 55），覆盖真实三斜 `.cub` 文本序列化与解析 + `A^{-T}` 物理空间球面法向精度（`avg |dot| > 0.99`）、三斜晶胞内部与精确上边界角点三线性 ESP 采样及 BWR 映射网格、负轴向格点数（直接 Å 约定）以及畸形头/DoS 超限/`NaN` 体素与查询的 fail-closed 拦截。

## v0.32.0 (2026-12-30)

- **高通量批筛 CLI 容错、结构化诊断与严格门禁模式 (`molforge-server/src/cli.rs` + `main.rs`)**: 重构并加固 `molforge-server --screen <dir>`：新增 `--recursive` / `-r`（深度上限 16、跳过符号链接、按规范化 `/` 相对路径确定性排序）、`--strict` / `--fail-on-error`（存在解析/脚本失败或空目录时返回 `ok: false` 与退出码 `1`，面向 CI/HPC 批筛流水线）与 `--max-ops <N>`（`1,000..=5,000,000` Rhai 步数预算）；严格隔离解析失败与 `--script` 运行期失败（输出 `parse_failed` / `eval_failed` / `skipped` / `elapsed_ms` 与逐条 `stage: "ok" | "parse" | "eval"`，不再把失败脚本误计入 `passed`）；升级 RFC-4180 CSV 导出（正确转义 `\r`、补充 `stage` 与 `eval` 列）。
- **批筛端到端回归测试 (`molforge-server/tests/cli_smoke_v021.rs`)**: 新增 3 项二进制端到端测试（Rust 全量测试 100 → 103），覆盖混合畸形 `.xyz`/`.sdf` + 忽略非化学文件 + `--strict` 退出码、`--script` 成功与 `--max-ops` 失控隔离、以及 `--recursive` 嵌套子目录确定性排序。

## v0.31.0 (2026-12-30)

- **Code Mode 历史持久化与版本化 JSON 脚本包 (`desktop/src/components/common/codeModeCatalog.ts` + `CodeModeConsole.tsx`)**: 新增 `CODE_MODE_HISTORY_STORAGE_KEY`、`CODE_MODE_HISTORY_SCHEMA`（`molforge.code_mode_history.v1`）、`loadPersistedHistory` / `savePersistedHistory`（容错损坏 JSON 与隐私/配额异常）以及 `serializeHistoryPack` / `parseHistoryPack`（fail-closed schema 与条目校验）；`CodeModeConsole` 运行历史跨会话自动持久化，并在历史面板新增 `Export JSON` 与 `Import JSON`（支持合并去重与错误告警）。
- **多行导入参数表单 (`isMultilineParam`)**: 为 `import_xyz` / `import_mol` / `import_pdb` / `import_cdxml` 的 `text`/`xml` 载荷字段渲染多行 `<textarea>`，保留完整换行符并自动生成合法的 `\n` 转义 Rhai 字符串字面量。
- **前端与 E2E 回归覆盖 (`code_mode_console.test.tsx` + `run-electron-e2e.mjs`)**: 新增 6 项单测与组件测试覆盖多行参数、存储容错、JSON 包往返/防注入、跨卸载持久化与导入交互；`run-electron-e2e.mjs` Scene `04c` 补齐 `Configure export_gjf` 参数表单与实时调用预览断言。

## v0.30.0 (2026-12-30)

- **物理空间 Cube 等值面法向修复与自适应步长元数据 (`desktop/src/engine/cubeIsosurface.ts`)**: 新增 `ADAPTIVE_STRIDE_VOXEL_THRESHOLD`（`1,500,000` 体素）与 `computeAdaptiveStride(dims)` 纯函数；`extractMarchingTetrahedra` 的中心差分/单侧差分按实际索引跨度归一化（消除网格边界的 2× 梯度阶跃），并用基矩阵 `A = [a0 | a1 | a2]` 的逆转置 `A^{-T}` 把索引空间梯度精确映射到物理笛卡尔空间（正交非等距网格即分量除以轴长，斜交网格同样严格成立，`|det(A)| < 1e-18` 退化时回退到索引空间归一化梯度）；新增可选 `options.stride` 覆盖（钳制为 `>= 1` 有限整数），并在 `SurfaceMeshData` 补齐 `stride` / `triangleCount` / `gridDims`（空网格早退分支亦同步填充）。
- **WebGPU 表面遥测闭环 (`WebGPUMolEngine.ts` + `Viewport3D.tsx`)**: `EngineTelemetry` 新增 `surfaceTriangles`（总三角形数）与 `surfaceStride`（最大步长，无表面时为 `0`），`setSurfaceMeshes` 同步更新并上报、`clearSurfaces` 归零；视口 HUD 在 `surfaceTriangles > 0` 时紧凑展示三角形数，并在 `surfaceStride > 1` 时显示 `stride ×N` 徽章提示自适应降采样已生效。
- **确定性高分辨率与各向异性保真基准 (`desktop/tests/webgpu_engine_bench.test.ts`)**: 新增 3 个回归测试——`128³`（`2,097,152` 体素）高斯球体 `stride=2` 保真（全有限顶点、单位法向、径向半径误差 < 1 体素步长、法向与径向 `|dot| > 0.98`、显存估算有限）、显著各向异性正交网格（`0.25/0.5/1.0 Å`）物理法向精度（`|dot| > 0.99`，永久防回归旧索引空间梯度畸变）、显式 `stride=2` 覆盖双轨对比（顶点数 `< 0.5×`，包围盒中心/半径漂移可控）。

## v0.29.0 (2026-12-30)

- **Signature-Driven Parameterized Code Mode (`molforge-server/src/eval_vm.rs`)**: Added `HostParamSpec { name, param_type, default_value }` and `params` / `return_type` fields to `HostFunctionSpec`, completing all 33 Rhai host functions so every `name(param: type, ...) -> return` signature can be reconstructed verbatim from its structured parameters. The catalogue remains the single source of truth consumed by `--doctor`, `GET /api/ai/doctor`, MCP `molforge_doctor`, and the desktop API Catalog (existing `name`/`category`/`signature`/`summary`/`mutates` fields are unchanged).
- **Rust Contract & Invariant Tests (`molforge-server/tests/eval_mcp_security_v026.rs`)**: Added a signature-reconstruction + `param_type` / non-empty `return_type` invariant test, plus `--doctor` CLI and HTTP `/api/ai/doctor` assertions that every catalogue entry carries `params` (with `default_value`) and `return_type` (spot-checking the 5-argument `export_gjf`).
- **Desktop Parameterized Call Form & Run History (`desktop/src/components/common/`)**: Added a zero-orphan pure-function module `codeModeCatalog.ts` (`resolveFunctionParams`, `formatRhaiLiteral`, `buildParameterizedCall`) and upgraded `CodeModeConsole.tsx` with a per-function `Configure` form (checkbox / number / text inputs pre-filled from defaults, live Rhai call preview, `Insert Call` / `Run Call`), plus a collapsible 12-entry session run history with `Load` / `Re-run` / `Clear History`.
- **Frontend Contract & Regression Tests (`desktop/tests/`)**: Extended `code_mode_console.test.tsx` (pure-function escaping/legalization, signature-fallback parsing, parameterized form, run history) and `api_parity_contract.test.ts` (`params` / `return_type` contract coverage).
- **Version Sync Hardening (`scripts/ci/sync_versions.py`)**: Capped `package-lock.json` root-version replacement at 2 entries so a coincidental transitive dependency version (e.g. `scheduler@0.28.0`) can no longer break a version transition.

## v0.28.0 (2026-12-30)

- **Fail-Closed OPV / DynaMol Bundle SHA-256 Verifier (`molforge-core/src/opv_ecosystem.rs`)**: Added zero-panic `verify_dynamol_run_bundle(bundle_dir)` with `BundleVerificationReport` and `BundleFileCheck` (`ok` / `mismatch` / `missing` / `unreadable`), validating `dynamol.run_bundle.v1`, `provenance.v1`, `molnova.scene.v1`, and `opv.qc_couplings.v1` schemas, blocking path traversal (`..` / absolute paths escaping the bundle root), and recomputing SHA-256 digests against recorded `sha256_chain` & manifest entries.
- **CLI & HTTP Parity (`molforge-server`)**: Added `molforge-server --verify-bundle <dir>` (exiting `0` when valid and non-zero on tamper/missing/traversal for CI & HPC pipelines) and `POST /api/opv/verify-bundle` reusing `security.rs` path validation.
- **One-Click Desktop Provenance Verification (`desktop/`)**: Added typed `verifyOpvBundle` in `api.ts` and a **「核验 SHA-256 溯源包」** button with live verified/tampered diagnostics badge in `OpvPipelineModal.tsx`.
- **Full-Stack Tamper-Detection Regression**: Added end-to-end tests covering valid bundles, 1-byte tampering, deleted files, and path-traversal injection across `opv_ecosystem_e2e.rs`, `cli_smoke_v021.rs`, and `api_parity_contract.test.ts`.

## v0.27.0 (2026-12-30)

- **3D WebGPU 大体系渲染管线加固 (`desktop/src/engine/`)**: 抽取零 GPU 依赖的纯函数实例缓冲打包器与显存预算估算器（`instancePacking.ts`：`packAtomInstances` / `packBondInstances` / `computeBoundingSphere` / `estimateSceneVramBytes` / `sanitizeFinite`），`WebGPUMolEngine` 生产管线改为复用这些纯函数，写入 GPU `Float32Array` 前对非有限坐标做安全净化、计算包围球时过滤非有限坐标（防单个 NaN/±Inf 坐标污染视口），并在 HUD 遥测中展示实算显存字节数。
- **Cube 等值面退化网格防护 (`cubeIsosurface.ts`)**: `extractMarchingTetrahedra` 对空网格/非有限 isovalue 早退、对含非有限体素值的立方体跳过、法向与顶点/颜色做有限性与单位化回退，确保常数场、超范围 isovalue、NaN 体素值下零崩溃且输出全有限顶点与单位法向。
- **确定性 5k 原子基准套件 (`desktop/tests/webgpu_engine_bench.test.ts`)**: 无真实 GPU 设备即可复现验证 5,000 原子 + 6,000 键大体系的字节对齐/全有限/包围盒精度/显存估算/打包耗时预算，32³ 合成高斯轨道等值面的全有限顶点、单位法向与正负双叶对称性，以及 0 原子、单原子、NaN/±Inf 坐标、常数场、极端 isovalue 等退化边界零崩溃。
- **Electron E2E Code Mode 断言 (`run-electron-e2e.mjs`)**: AI Copilot HUD 场景补入 `Code Mode` 切换与 `API Catalog` 可见性断言。
- **Rust 大体系 `--bench` (`molforge-server/src/cli.rs`)**: 新增确定性 2,000 原子线性碳寡聚体大体系基准，实测 `infer_bonds_spatial` 空间成键、`.mforge` 二进制导出与 XYZ 几何导出耗时（`ms/op`）及载荷字节数，输出 JSON 向后兼容，并在 `cli_smoke_v021.rs` 补 `--bench --iters 2` 有限非负断言。

## v0.26.0 (2026-12-30)

- **Rhai Code Mode 33-Function Single-Source Catalogue**: Introduced `HostFunctionSpec { name, category, signature, summary, mutates }` and `host_api_catalog()` in `eval_vm.rs` as the single source of truth for all 33 registered Rhai host functions, and exposed the serialized `code_mode_catalog` field (non-destructively, alongside the existing `host_functions`) in both `GET /api/ai/doctor` and `molforge-server --doctor`.
- **Zero-Panic Sandbox / MCP Security Regression Suite**: Added `tests/eval_mcp_security_v026.rs` covering the 33-entry catalogue completeness & engine resolvability, Rhai resource guards (operation fuel, expression/call depth, string/array length, structured syntax diagnostics), malformed host-function inputs (unknown preset, invalid imports, illegal element symbols, NaN/Inf coordinates, empty molecules, out-of-range numeric clamping), MCP dual framing + protocol negotiation + unknown-method rejection, and the HTTP `/api/ai/doctor` contract.
- **Testable Library Crate**: Split `molforge-server` into a `lib.rs` (public `doctor_report`, `eval_vm`, `mcp` API) plus a thin `main.rs` binary shell, so the catalogue, sandbox and MCP wire protocol are directly exercisable by integration tests.
- **Interactive Code Mode Catalog (Desktop)**: Added a live, collapsible "API Catalog" panel to `CodeModeConsole` that loads `code_mode_catalog` from `/api/ai/doctor` (graceful offline degradation), supports keyword/category filtering and click-to-insert call templates, plus `Ctrl+Enter`/`Cmd+Enter` run and a clear-output button; typed `getAiDoctor()` (with `HostFunctionSpec[]`) in `api.ts`.
- **Version Synchronizer Upgrade**: Extended `scripts/ci/sync_versions.py` to actually write a target version across the 5 manifests plus `Cargo.lock` and `package-lock.json` (previously check-only).

## v0.25.0 (2026-12-30)

- **Repository Governance Cleanup**: Removed 5 stale root-level PyQt6/PyInstaller launcher artifacts (`build_portable_exe.bat`, `molforge_bridge.spec`, `molforge_standalone.spec`, `run_molforge.bat`, `start_molforge_silent.vbs`), refreshed README/Tutorial legacy pointers to the current Rust + Electron build, and generalized `.gitignore` scratch-dir guards (`_audit_*/`, `_repair_*/`, `_smoke_*/`).
- **Frontend Production Bundle Code-Splitting**: Added `manualChunks` (`react-vendor`, `katex`, `lucide-react`) to `desktop/vite.config.ts`, cutting the main renderer chunk from ~990 kB to ~455 kB and eliminating the Vite >500 kB single-chunk warning.
- **Malformed-Input Security Suite**: Added `molforge-core/tests/security_malformed_inputs.rs` covering NaN/±inf XYZ coordinates, oversized/truncated lines, out-of-range & self-loop bonds, empty documents, corrupted/truncated/malicious-magic `.mforge` archives, and malformed CDXML/MOL/PDB — all with zero panics. Fixed a real integer-overflow panic in `infer_bonds_spatial` for ±inf coordinates.
- **Append-Only Engineering Evolution Playbook**: Added `docs/EVOLUTION_PLAYBOOK.md` recording the `v0.19.0 → v0.25.0` trajectory, architecture red lines, Sprint 1 gate results, and `v0.26.0` candidate milestones.

## v0.24.0 (2026-12-29)

- **In-App Code Mode Drawer (`AiCopilotLayer.tsx`)**: Mounted `CodeModeConsole` directly inside the MolForge AI Copilot floating window via a `AI 对话 / Code Mode` switcher, wired to `useStudioStore.refreshScene()` so Rhai script mutations immediately update the live 2D/3D viewport.
- **Full Production Bundle & Optimized Binary Verification**: Verified `desktop` production build (`npm run build` for Electron + React 19 Vite) alongside optimized Rust `--profile ci` binary micro-benchmarks.

## v0.23.0 (2026-12-29)

- **High-Throughput Batch Screening CLI (`--screen`)**: Added `molforge-server --screen <dir> [--out <report.json|report.csv>] [--script <rhai>]` scanning directories of `.xyz`/`.mol`/`.sdf`/`.pdb`/`.mol2`/`.cdxml`/`.gjf`/`.mforge` files into validated JSON or RFC-4180 CSV screening tables (formula, MW, atoms, bonds, rings, geometry, spin state, chemistry validity, lint issue count, and optional per-molecule Rhai projections).
- **Desktop Rhai Code Mode Console (`CodeModeConsole.tsx`)**: Added an interactive React 19 Code Mode console wired to `molApi.evalCodeMode` with 3 built-in scientific recipes, live JSON/log output, and structured diagnostic `how_to_fix` alerts, verified by `desktop/tests/code_mode_console.test.tsx`.

## v0.22.0 (2026-12-29)

- **Desktop-to-Rust Code Mode & Doctor HTTP API**: Added `POST /api/ai/eval` (running the 33-function Rhai sandbox directly against the live document) and `GET /api/ai/doctor` in `molforge-server`, plus typed `evalCodeMode` / `fetchDoctor` clients in `desktop/src/services/api.ts` verified by `api_parity_contract.test.ts`.
- **Pure-Rust Micro-Benchmark CLI (`--bench`)**: Added `molforge-server --bench [--iters <N>]` reporting ms/op for preset build, CDXML round-trip, linter, 2D declash, and Rhai Code Mode evaluation in structured JSON, covered by `cli_smoke_v021.rs`.

## v0.21.0 (2026-12-29)

- **Single-Binary Headless CLI (`molforge-server`)**: Added `--eval <script> [--input <file>]`, `--eval-file <path>`, `--inspect <file>` (formula, MW, rings, spin state, chemistry validation, lint JSON), and `--convert <in> <out>` supporting `.xyz`, `.mol`, `.sdf`, `.pdb`, `.mol2`, `.poscar`, `.cdxml`, `.gjf`, `.inp`, `.xtb`, and `.mforge`.
- **Binary CLI Smoke Tests**: Added `cli_smoke_v021.rs` covering `--version`, `--doctor`, `--eval`, `--inspect`, and `--convert` XYZ -> MOL -> CDXML round-trips.

## v0.20.0 (2026-12-29)

- **Zero-Panic Ratchet = 0**: Removed the last 4 legacy `.expect()` calls in production Rust code (`elements.rs`, `workflow.rs`, `main.rs`, `state.rs`) and tightened `[P2-ZERO-PROD-UNWRAP]` allowlist to `0`.
- **33-Function Rhai Code Mode**: Expanded `molforge_eval` from 9 to 33 deterministic host functions (discovery, chemistry/topology, multi-format import/export, QC input generation) and exposed `host_functions` in `--doctor`.
- **Golden Round-Trip Suite**: Added `roundtrip_golden_v020.rs` verifying periodic table integrity, all built-in presets, 5-format round-trips, QC exporters, and panic-free workflow routing.

## [v0.19.0] - 2026-12-30

### Added
- **Pure-Rust Code Mode MCP (`molforge_eval` via `rhai`) & Build Diagnostics (`--doctor` / `molforge_doctor`)**: Added a deterministic Rhai scripting sandbox (`molforge-server/src/eval_vm.rs`) with hard operation fuel (`500,000` default / `2,000,000` max), expression depth, and string/array caps so AI agents can compose multi-step molecular loading, linting, 2D declashing, and XYZ/CDXML export in a single MCP round-trip with structured `line:col` + `how_to_fix` diagnostics. Added compile-time `build.rs` fingerprinting exposed via `molforge-server --doctor` and MCP `molforge_doctor`.
- **Production-Hardened MCP `stdio` Transport (`mcp.rs`)**: Added dual wire framing (`Newline` JSON-RPC 2.0 + `Content-Length: N\r\n\r\n` LSP/MCP framing), bounded input reading (`16 MiB` cap) preventing OOM on malformed streams, `McpProtocol` negotiation (`2024-11-05` / `2025-06-18` / `2025-11-25`) with `structuredContent`, and per-result output byte budgeting (`MOLFORGE_MCP_RESULT_MB`, default `4 MiB`, returning actionable `OUTPUT_TOO_LARGE`).
- **Fast `<2s` P2 Architecture Ratchet Gate & Strict `v0.x` Version Sync (`scripts/ci/verify_architecture_gates.py`, `scripts/ci/sync_versions.py`)**: Enforces zero production panics/unwraps, no broad `#[allow(warnings)]`, NaN-safe float sorting, zero hardcoded local paths, manifest version parity across all 5 packages, and a hard pre-1.0 (`v0.x`) version lock.
- **Workspace Lints & Fast CI Profile (`molforge-core/Cargo.toml`)**: Enabled `[workspace.lints.rust]` (`warnings = "deny"`), `[workspace.lints.clippy]`, and `[profile.ci]` (`opt-level = 2`, `lto = false`, `codegen-units = 16`).

### Fixed
- **Eliminated 11 NaN-Unsafe Float Sorts Across `molforge-core`**: Replaced all `partial_cmp(...).unwrap_or(Ordering::Equal)` calls in `cdxml.rs`, `commands.rs`, `layout2d.rs`, `polymer.rs`, `qc.rs`, `summary.rs`, and `topology.rs` with `f64::total_cmp` to prevent Rust 1.81+ strict-weak-ordering panics on NaN inputs.

### Changed
- Updated `ENGINEERING_RULES.md` to reflect the Rust + Electron/React/WebGPU architecture and strict `v0.x` versioning policy, and refreshed `README_ZH.md` / `README.md` with one-line AI MCP onboarding instructions.

## [v0.18.0] - 2026-12-28

### Added
- **AmberTools GAFF2 5-/6-Membered Ring Perception & Aromatic Hydrogen Typing (`opv_forcefield.rs`, `opv_ecosystem.rs`)**: Added bounded ring-size perception (`cc`/`nc` vs. `ca`/`nb`), graph-based aromatic hydrogen typing (`ha`/`h4` even on `.xyz` imports lacking aromatic flags), GAFF2 iodine parameters (`i` for `DIO`), and AmberTools `gaff2.dat` bond/angle constants. On 3 unseen held-out OPV fragments (`2,2'-bithiophene`, `2-methylthiophene`, `1,4-difluorobenzene`) against Sobtop 2026.1.16 (GAFF2), bond $b_0$ MAE dropped to `0.00003 nm`, bond $k_b$ MAPE dropped from `21–25%` to `0.53%`, and equilibrium angle $\theta_0$ MAE dropped from `6.77°` to `0.11°` (max `2.76°`).
- **Linux GROMACS CI Gate (`gromacs-linux-verification`) & Zero Production `.unwrap()` Gate (`.github/workflows/ci.yml`)**: Automated Ubuntu `gmx grompp -maxwarn 0` + steepest-descent `gmx mdrun` verification on exported `caffeine`, `benzene`, and `thiophene` bundles alongside a hard CI check blocking any production `.unwrap()` in `molforge-core/crates/`.

### Fixed
- **Zero Production `.unwrap()` Governance Hardening**: Eliminated every production `.unwrap()` across both `molforge-core` (`cdxml.rs`, `commands.rs`, `jobs.rs`, `linter.rs`, `polymer.rs`, `topology.rs`) and `molforge-server` (`main.rs`, `security.rs`, `state.rs`, `routes/*.rs`) — `0` production `.unwrap()` calls remaining.
- **Repository Hygiene Cleanup**: Untracked legacy Nov-2026 process log dumps (`docs/desktop/{audit_20261119,fix_20261120,upgrade_20261127}`, including 1.76 MB JSON & 50+ `.log` files) and added `.gitignore` guards for `docs/audits/`, `docs/history/`, `*.log`, and `*.pdb`.
- **MolNova `.gro` Handoff & DIO Geometry (`opv_ecosystem.rs`, `opv_batch.rs`)**: Switched `handoff("molnova")` to export portable `.gro` with box/residue metadata (verified live with MolNova v4.3.5 600 DPI render `EXIT=0`) and refined `DIO` tetrahedral `2.14 Å` C–I geometry.
- **Release npm dist-tag Handling (`.github/workflows/release.yml`)**: Updated `publish-npm` to use `--tag next` + `npm dist-tag add` for legacy `8.2.0` SemVer compatibility.

## [v0.17.0] - 2026-12-28

### Added
- **Zero-Hardcoding OPV Data Lake & Virtual Screening Bridge (`opv_lake.rs`, `OpvLakePanel.tsx`, `LibraryView.tsx`)**: Added `/api/opv/lake/{status,search,load,screen}` endpoints and desktop library panel discovering local `OSC_AI_Lake` / `OSC_Molecules_Hub` strictly via `OSC_LAKE_DIR` / `OSC_HUB_DIR` environment variables, with graceful degradation to a built-in clean-room starter catalog (`PM6`, `Y6`, etc.) when unconfigured.

### Fixed
- **Missing HTTP route dispatch for `/api/export/*` and `/api/sync/*` (`molforge-server/src/main.rs`)**: Wired `/api/export/ssot_bundle`, `/api/sync/cdxml_reverse`, and `/api/export/ooxml_xlsx` to `routes::analysis::handle`, resolving 404 errors in `ReportsView`. Verified byte-for-byte read-only `.cdxml` reverse sync (`SHA-256` and `mtime` unchanged).
- **Live `calchem_cli` RESP charge extraction (`opv_forcefield.rs`)**: Switched single-molecule invocation from `--task energy` to `--task charges` (with graceful fallback to `--task energy` for older CLI builds) and parsed `task_settings.{resp,mk_esp,cm5,hirshfeld}_charges`. Verified live on thiophene (`B3LYP/6-31G(d,p)`): `charge_model=esp`, `charges_patched=9`, `net_charge_after=-0.0`.
- **MCP `molforge_export_md_bundle` forwarding (`mcp.rs`) & `--help` text (`main.rs`)**: Properly forwarded optional `qc_couplings` instead of hardcoding `None` (verified `qc_couplings_v1:esp`), and updated CLI `--help` to reflect 16 MCP tools.
- **Cross-repo `ecofig.style.v1` compatibility (`chartTheme.ts` + `run_showcase.py`)**: Added dual-flavor parsing/emission supporting both MolForge `snake_case` and WaveCraft `4.1+` `camelCase` (`presetId`/`paletteId`/`bgKind`/`primaryColor`/`printSizeId`).
- **Release workflow hardening (`.github/workflows/release.yml`)**: Fixed POSIX `.tar.gz` extraction bug (`./molforge-server` inside archive caused exit code 2 on Linux/macOS desktop jobs), added job timeouts, and decoupled partial-OS release publication so a stalled `macos-arm64` runner no longer skips Windows/Linux installers and registry publishing.
- **Zero ESLint warnings (`FragmentsLayer.tsx`, `OrbitalLadderModal.tsx`)**: Replaced `as any` with `as const` and resolved `react-hooks/exhaustive-deps`.

### Changed
- **Honest External Force-Field Benchmark (`docs/FORCEFIELD_BENCHMARK.md`, `paper/paper.md`)**: Recorded quantitative validation of 5 OPV conjugated fragments (61 atoms, 62 bonds, 93 angles) against **Sobtop 2026.1.16 (GAFF2)**, **CalChem `B3LYP/6-31G(d,p)` RESP/CM5**, and **DynaMol** (`5/5 PASS`), disclosing simplified angle templates (`MAE=6.77°`), bond $k_b$ MAPE (`20.9–25.5%`), default heuristic charge error (`RESP RMSE=0.213 e`), and Windows runner notes.

## [v0.16.0] - 2026-12-28

### Added
- **2D Live CIP `(R)/(S)` Stereocenter Badges (`render2d.ts` + `Molecule2DCanvas.tsx`)**: Implemented `perceiveStereocenterRS` for 4-coordinate explicit wedge/dash centers and 3-coordinate centers with inferred implicit hydrogen, returning `null` on CIP priority ties to prevent spurious labels. Added a compact `R/S` toggle button alongside `(E)/(Z)` badges.
- **2D Selection Rotation Handle**: Selecting two or more atoms displays a dashed bounding box with a top rotation handle (60 FPS live preview and degree readout), committing the full rotated fragment as a single undoable `MoveAtoms2D` command.
- **Publication 2D Vector SVG & 600 DPI PNG Export**: Added direct `SVG` and `600 DPI` (`1950 px` single-column) export buttons on the 2D canvas toolbar (`Shift+click` for transparent background), stripping selection overlays and adapting atom label background pills for crisp black-on-white/transparent output.
- **`.cdxml` Read-Only Directory Reverse-Sync Auto-Watch (`ReportsView.tsx`)**: Added a 5-second background polling toggle for read-only `.cdxml` directory synchronization with live timestamp updates (never overwrites original `.cdxml` files).
- **8-Repository OPV Ecosystem Showcase (`examples/ecosystem_8repo_showcase/run_showcase.py`) & Updated JOSS Paper (`paper/paper.md`)**: End-to-end reproducible `PM6:Y6:CF:DIO` evaporation-slab benchmark (`batch_ingest` → `OscBold .cdxml` → `3dc` slab → 25-point RB fit → `dynamol.run_bundle.v1` + `.itp` refinement → `molnova.scene.v1` + `ecofig.style.v1` → SHA-256 `verify_provenance.py`).

## [v0.15.2] - 2026-12-27

### Fixed
- **Live dynamic bridge port passthrough in Electron CSP, StatusBar & SettingsView**: `buildDesktopCsp(isDev, bridgePort)` now emits `connect-src` using the live `activeBridgePort` (preventing fallback CSP mismatches). Added `engine:status` IPC (`window.molforgeDesktop.system.getBridgeStatus()`) and `port` propagation on `engine:restart` / `engine:status-changed` so `StatusBar` and `SettingsView` display the actual bound port instead of hardcoded `:18765`. Verified end-to-end with forced port-conflict fallback (`58215` → `58222`).

## [v0.15.1] - 2026-12-27

### Fixed
- **Skip endocyclic `(E)/(Z)` badges in small rings (`render2d.ts`)**: Added BFS ring-membership guard (`<= 7` atoms) so endocyclic `C=N`/`C=C` bonds (such as Caffeine's imidazole ring) no longer display spurious `(Z)` stereochemistry badges; covered by unit test regression.
- **Dynamic loopback port fallback in Electron (`desktop/electron/main.ts`)**: Honors `MOLFORGE_PORT` and verifies `/api/health` ownership (`core === "molforge-rust"`). When default port `18765` is occupied by an unrelated local process, MolForge automatically allocates a free loopback port instead of showing `OFFLINE`.
- **UI polish caught by real-machine E2E screenshots**: Raised `LinterPanel` from `bottom-12` to `bottom-20` to clear the 3D bottom toolbar, removed literal Markdown backticks from labels in `BatchIngestPanel`/`EvapSlabPanel`/`QcForceFieldPanel`, and increased JSONL/ITP textarea heights for readability.

## [v0.15.0] - 2026-12-27

### Added
- **16-Tool Native Stdio MCP Server (`molforge-server --mcp`)**: Expanded from 8 to 16 tools by adding `molforge_lint_2d`, `molforge_declash_2d`, `molforge_export_cdxml`, `molforge_import_cdxml`, `molforge_assemble_polymer_2d`, `molforge_run_calchem_couplings`, `molforge_build_molnova_scene`, and `molforge_handoff_ecosystem`.
- **Multi-Component Evaporation Slab Builder (`opv_batch.rs` + `EvapSlabPanel.tsx`)**: Built-in pure-Rust 3D templates for 5 OPV processing solvents/additives (`CF`, `CB`, `o-XY`, `CN`, `DIO`), `build_multicomponent_slab_3d` with configurable Z vacuum gap (`evap_z_nm`), `energygrps`, and `freezegrps` exported cleanly into `md.mdp` and `workflow.json` (`evaporation` stage).
- **Batch Literature Ingestion (`osc-papers-daily` → `BatchIngestPanel.tsx`)**: Validates `opv.molecule.v1` JSONL/JSON arrays against schema rules, polymer `n=1` H-capped `repeat_unit_smiles` guardrails, OCSR confidence thresholds (`>= 0.80`), and 16-rule OSC Linter, with optional SSOT folder materialization and interactive KPI filtering.
- **Automated QC → `.itp` Refinement Loop**: Added `POST /api/opv/refine_itp` and one-click UI wiring inside `QcForceFieldPanel.tsx` to patch integer-normalized RESP/CM5 charges and 6-term Ryckaert-Bellemans dihedral overrides while preserving $sp^2$ planar `funct 4` impropers and emitting a SHA-256 digest.
- **Cross-Repo `ecofig.style.v1` Parity & 2D `(E)/(Z)` Badges**: Aligned `chartTheme.ts` (`acs-bold` closed-box clean no-grid default, `transparent-pub`, `cn-thesis`, JSON import/export, 600 DPI physical export, Origin CSV) and added live 2D CIP `(E)/(Z)` double-bond stereochemistry badges in `Molecule2DCanvas.tsx`.
- **Force-Field Benchmark Suite & Cross-Platform Desktop CI**: Added `benchmarks/forcefield_validation/run_ff_benchmark.py` (`RB RMSE 7.42e-7 kJ/mol`, heterocycle `.itp` neutrality `-3.47e-17 e`), `docs/FORCEFIELD_BENCHMARK.md`, and `linux-x64` AppImage / `macos-arm64` DMG jobs in `.github/workflows/release.yml`.

## [v0.14.0] - 2026-12-27

### Added
- **Native Stdio MCP Server (`molforge-server --mcp`)**: Pure-Rust zero-extra-dependency JSON-RPC 2.0 MCP server (`mcp.rs`) exposing 8 OPV/molecular tools (`molforge_health`, `molforge_build_preset`, `molforge_import_xyz`, `molforge_build_blend_box_3d`, `molforge_fit_dihedral_rb`, `molforge_export_opv_molecule`, `molforge_export_md_bundle`, `molforge_validate_itp`) for Claude Desktop, Cursor, Gemini CLI, Codex, and Antigravity.
- **GAFF2 Bond/Angle Lookup Tables & $sp^2$ Planar Improper Dihedrals (`opv_forcefield.rs`)**: Added `gaff2_bond_params`, `gaff2_angle_params`, and `write_improper_dihedrals_section` (`funct 4` periodic impropers on 3-coordinate $sp^2$ centers), wiring `impropers_count` into `bundle.json` and desktop TypeScript types.
- **Zero-Friction Auto-Downloading npm & PyPI CLI Wrappers**: Upgraded `@yangdw2024/molforge` (`npm/index.js`, `npm/bin/molforge.js`) and `molforge-studio` (`pypi/molforge_studio_cli/cli.py`) to auto-download `molforge-server` from GitHub Releases, verify `SHA256SUMS.txt` (fail-closed), cache locally, and launch `--server` or `--mcp` out of the box.
- **Genuine PM6:Y6 Binary Blend 3D Thin-Film Demo**: Added `partner_xyz` pure-Rust support to `POST /api/opv/build_blend_box_3d` and upgraded `examples/opv_pm6_y6_demo/run_demo.py` to a genuine PM6 (`C/H/S/F/O`) + Y6 (`C/H/S/N/F/O`) binary donor:acceptor closed-loop benchmark.
- **Desktop Electron CI Release & Academic Governance**: Added `build-desktop` (`windows-x64` NSIS + portable `.exe`) job to `.github/workflows/release.yml`, fixed `desktop/electron-builder.json5` `../LICENSE` path, and added JOSS manuscript (`paper/paper.md`, `paper/paper.bib`), `FAILURE_LEDGER.md`, and `ACCEPTANCE_CRITERIA.md`.

### Removed
- Removed all 6 stale `CalChem.git?tag=v0.3.0` optional Cargo dependencies in `molforge-core/crates/molforge-core/Cargo.toml` and `qc.rs`, eliminating 18 duplicate-package Cargo warnings.

## [v0.13.0] - 2026-12-27

### Added
- **QC-Coupled Force-Field Parameterization (`opv_forcefield.rs` + `opv.qc_couplings.v1`)**:
  - Formal `opv.qc_couplings.v1` JSON Schema (`docs/schemas/opv.qc_couplings.v1.schema.json`) carrying normalized RESP/CM5/ESP/ADCH/Mulliken partial charges, 6-term Ryckaert-Bellemans dihedral torsion fits, Marcus reorganization energies ($\lambda_h / \lambda_e$), electronic couplings ($V_{ij}$), and `.fchk` WaveCraft handoff paths.
  - Least-squares 6-term Ryckaert-Bellemans dihedral PES fitter (`POST /api/opv/fit_dihedral_rb`) and external `.itp` topology importer/validator (`POST /api/opv/import_itp`) for Sobtop / Multiwfn / OpenFF / acpype (rejecting absolute `#include` paths).
  - Upgraded `dynamol.run_bundle.v1` topology generator with chemical-environment GAFF2 atom typing, `[ pairs ]` (1-4), `[ dihedrals ]` (funct 3 RB + QC fit overrides), DynaMol v1.18+ `thin_film_3dc` slab electrostatics (`ewald-geometry = 3dc`), explicit `parameter_provenance` metadata, and Slurm/PBS/LSF `submit_hpc.sh` + zero-dependency `verify_provenance.py` SHA-256 verifier.
- **Live CalChem v0.8.0+ / v0.9.0 CLI Bridge**:
  - Added `POST /api/opv/qc_couplings` and `"calchem"` handoff target via `CALCHEM_BIN` / `PATH` (zero hardcoded paths); `qc.rs::run_calchem` now automatically falls back to live external `calchem_cli` when compiled without `--features calchem`.
- **Modular Desktop QC Force-Field Panel (`QcForceFieldPanel.tsx`)**:
  - Added dedicated Tab 3 inside `OpvPipelineModal.tsx` for CalChem CLI runs, RB dihedral fitting, Sobtop/OpenFF `.itp` import/validation, `thin_film_3dc`, and HPC scheduler export.
- **Cross-Platform Release Workflow & Reproducible OPV Demo**:
  - Added `.github/workflows/release.yml` (Windows/Linux/macOS `molforge-server` archives + `SHA256SUMS.txt` + idempotent npm/PyPI publishing).
  - Added zero-hardcoding `examples/opv_pm6_y6_demo/run_demo.py` demonstrating the full `opv.molecule.v1 -> opv.qc_couplings.v1 -> dynamol.run_bundle.v1 -> molnova.scene.v1` loop.

### Removed
- Removed obsolete `molforge-next/` experimental Tauri shell (and its legacy hardcoded batch launcher) to eliminate architectural drift and maintain a clean repository tree.

## [v0.12.0] - 2026-12-26

### Added
- **8-Repo OPV Ecosystem Orchestration Hub (`opv_ecosystem.rs` + `OpvPipelineModal.tsx`)**:
  - `opv.molecule.v1` contract import/export with `OSC_AI_Lake` `n=1` H-capped `repeat_unit_smiles` and random terpolymer molar-fraction (`unit2_smiles`, `unit1_mol_frac`) fields.
  - Pluggable zero-hardcoded-path local literature OCSR extraction (`MOLFORGE_OCSR_PYTHON` DECIMER/MolScribe, `osra`, or 50-OPV verified scaffold exact match) with side-by-side **Visual Diff Verification UI** (2D Kekulé render + formula/MW + 5-gate chemistry guardrails + 16-rule OSC Linter).
  - Conjugated-plane SVD face-on 3D $\pi$-$\pi$ donor-acceptor dimer builder (`>= 1.65 Å` steric guard) and Packmol-style collision-avoiding 3D periodic blend box builder wired to WebGPU unit-cell rendering.
  - Unified 9-engine QC input card orchestrator (`CalChem`, `Gaussian 16`, `ORCA`, `REST`, `PySCF`, `xTB`, `Q-Chem`, `CP2K`, `VASP`), `ActiveRunGuard` RAII process/scratch guard, zero-drive-path `dynamol.run_bundle.v1` exporter (`.gro`/relative `.top`/`.itp`/`.mdp`/`workflow.json`/LAMMPS + 4-stage SHA-256 `molforge.provenance.v1`), and one-click handoff to `MolNova` (`molnova.scene.v1`, 600 DPI Journal Glossy CPK) and `WaveCraft`.
- **ChemDraw-Parity 2D Editor, Copolymer Studio & SSOT/OOXML Publisher**:
  - `OscBold` default 2D publication preset (`14.40 pt` bond length, `1.35 pt` line width, `2.50 pt` bold wedge width, verified lossless with RDKit `Chem.MolsFromCDXML`), 16-rule OSC 2D Linter, and aliphatic-only 2D de-clash.
  - Dual-monomer (`Monomer A` / `Monomer B`) GCD-simplified copolymer assembler (`PolymerStudioModal.tsx`) with F/Cl & MW stoichiometry conservation.
  - Read-only single-file and recursive master-library `.cdxml` reverse sync (`0` bytes modified on hand-drawn `.cdxml`) plus SSOT folder & SHA-256 deduplicated-media OOXML `.xlsx` publisher (`ReportsView.tsx`).
- **6-Place Version Sync**: Aligned `molforge-core`, `desktop`, `npm` (`@yangdw2024/molforge`), `pypi` (`molforge-studio`), `CITATION.cff`, and `CHANGELOG.md` to `0.12.0`.

## [v0.10.3] - 2026-12-23

### Security
- **Enforced engine executable allowlist in `POST /api/preferences`** (`routes/workspace.rs`): all `*_path` engine overrides (`multiwfn_path`, `xtb_path`, `orca_path`, `gaussian_path`, `g16_path`, `gromacs_path`, `gmx_path`, `vmd_path`, `openbabel_path`, `obabel_path`, `calchem_path`, `rest_path`, `python_path`) are now validated via `sanitize_engine_override`, blocking arbitrary executables such as `cmd.exe` with HTTP `400`.
- Verified **16/16 PASS** on live red-team security suite (`qa_molforge_v0102_redteam.py`).

### Added
- **Fully Adjustable Panels & Floating Windows (WaveCraft-Aligned)**:
  - `AnalysisView`: resizable (`200–540px`, persisted in `localStorage`) and collapsible left catalog sidebar with double-click reset to `300px`.
  - `FloatingWindow`: Maximize/Restore button and left-edge resize handle alongside existing drag, edge/corner resize, minimize, double-click reset, and bounds persistence.
  - `InspectorPanel`: double-click divider reset to `320px`.
- Removed legacy tracked AI prompt doc (`docs/CHATGPT_3D渲染架构咨询_提示词.md`).
- Fixed stale `routes/qc_md.rs` references in `README.md` to `routes/analysis.rs`.

## [v0.10.2] - 2026-12-22

### Added
- **WaveCraft-Aligned Engineering & UI/UX Upgrade**:
  - 9 runtime CSS-variable themes centered on pure cool-neutral charcoal (`#0F1115 / #15181E / #1B1F27 / #232833`) with cobalt blue (`#3B82F6`) default accents (`obsidian` default, `arctic` light mode, 3×3 Settings grid).
  - Windows ClearType crisp typography (`-webkit-font-smoothing: auto`), `12–26px` global font scaling (default `13px`), and scientific font presets.
  - Persistent `FloatingWindow` cards and resizable split panes for 2D/3D workbench flexibility.
  - `Licorice (0.16 Å)` 3D display mode, 2-Pass isosurface depth pre-write, and zero-external-link strict-CSP offline 3D HTML export.
  - Publication-grade ACS/Nature white-background 2D charts decoupled from dark UI themes.
- **Complete Software Manual & Governance Suite**:
  - Added `README_ZH.md`, `docs/TUTORIAL.md`, `docs/VALIDATION.md`, `docs/THIRD_PARTY_ATTRIBUTION.md`, and silent Windows launcher `start_molforge_silent.vbs`.
  - Captured and embedded fresh `v0.10.2` full-feature E2E screenshots and workflow GIF (`docs/assets/`).

### Changed
- **Modularized `molforge-server`**: Split monolithic `main.rs` into maintainable route modules under `molforge-core/crates/molforge-server/src/routes/`.
- **Encoding & Engine Contract Hardening**: Added GBK/UTF-16/128 KiB `.fchk` probe and Multiwfn `3.8` vs `2026.x` compatibility gate.

### Fixed
- Fixed `localStorage` font-size parsing where `Number(null) === 0` clamped the default font size to `12px` instead of `13px`.
- Removed greenish/brownish tint from dark themes by switching to pure cool-neutral charcoal palettes.

## [v0.10.1]

- Fixed QA audit findings (P1-1 through P3-1): unified release chain across GitHub/PyPI/npm, fail-closed local HTTP security (`Host` / `Origin` / Bearer token / path traversal protection), and strict JSON error handling.

## [v0.10.0]

- Initial / latest documented release of **MolForge**: Lightweight AI-assisted molecular workbench for 2D/3D structure prep, inspection & local QC/MD engine orchestration (Electron + WebGPU + Rust)
- Deployed interactive project portal at https://yangdw2024.github.io/MolForge/
- Standardized CI verification, redlines audit compliance, and OSS governance files.
