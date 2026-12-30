# MolForge Studio 工程自进化手册（Append-Only Evolution Playbook）

> 本文档为**追加式**工程自进化手册：只新增、不改写历史条目。用于沉淀 MolForge 从 `v0.19.0` 到当前版本的真实演化轨迹、架构红线、每次 Sprint 的诊断/变更/门禁实测数据，以及下一阶段高杠杆候选里程碑。
>
> 维护规则：每次自进化 Sprint 完成后，在文末追加一节，不回改既有章节；数据必须来自真实终端执行结果，禁止“应该可行”的推测。

---

## 1. 版本演化轨迹（v0.19.0 → v0.25.0）

| 版本 | 日期 | 核心主题 | 关键产物 / 变更 |
| --- | --- | --- | --- |
| `v0.19.0` | 2026-12-29 | Code Mode + 治理基座 | 纯 Rust Rhai 沙箱 `molforge_eval`（燃料/深度/串长硬上限）；MCP `stdio` 双帧协议 + `16 MiB` 读入上限 + 输出字节预算；`--doctor` 构建指纹；`<2s` P2 架构门禁与严格 `v0.x` 版本同步；消除 11 处 NaN 不安全排序 |
| `v0.20.0` | 2026-12-29 | 零 panic 收口 | 生产代码 `.expect()` 清零（ratchet=0）；Rhai 从 9 扩到 33 个确定性宿主函数；golden round-trip 套件 |
| `v0.21.0` | 2026-12-29 | 单二进制 CLI | `molforge-server --eval/--inspect/--convert`；CLI 冒烟测试 |
| `v0.22.0` | 2026-12-29 | HTTP/CLI 对齐 | `POST /api/ai/eval`、`GET /api/ai/doctor` 与 Rhai 沙箱对齐；`--bench` 微基准 |
| `v0.23.0` | 2026-12-29 | 批筛 + 前端控制台 | `--screen` 高通量批筛 CLI；React 19 `CodeModeConsole` 组件 |
| `v0.24.0` | 2026-12-29 | 生产包闭环 | `CodeModeConsole` 挂入 `AiCopilotLayer`；Electron + React 19 生产包与 `--profile ci` 二进制验证 |
| `v0.25.0` | 2026-12-30 | 仓库治理 + 安全韧性 | 根目录 PyQt6/PyInstaller 僵尸文件清理；Vite 生产包代码分割；畸形输入安全回归套件；本手册建立 |

---

## 2. 架构红线（不可违反的硬约束）

以下约束由 `scripts/ci/verify_architecture_gates.py` 与 `scripts/ci/sync_versions.py --check` 机械强制，人工评审亦不得豁免：

1. **严格 `v0.x` 版本策略**：任何清单不得升到 `v1.0.0`；5 份清单（`molforge-core/Cargo.toml`、`desktop/package.json`、`npm/package.json`、`pypi/pyproject.toml`、`CITATION.cff`）必须完全一致。
2. **单向架构边界**：`molforge-core`（纯 Rust 科学内核，零 HTTP/UI/MCP）→ `molforge-server`（HTTP + MCP + Code Mode 薄壳）→ `desktop/`（Electron + React 19 + WebGPU 纯展示/命令分发）；渲染层不得静默篡改科学坐标、单位或键级。
3. **零生产 panic**：`crates/*/src/` 生产代码禁止 `.unwrap()` / `.expect()` / `panic!()` / `todo!()` / `unimplemented!()`（`[P2-ZERO-PROD-UNWRAP]`）。
4. **禁止宽泛 lint 静默**：不得出现 `#![allow(warnings)]` 或 `#![allow(clippy::all)]`（`[P2-NO-BROAD-ALLOW]`）。
5. **NaN 安全排序**：浮点排序禁用 `partial_cmp(...).unwrap_or(...)`，一律 `f64::total_cmp`（`[P2-NO-NAN-UNSAFE-SORT]`）。
6. **MCP/Code Mode 护栏**：双帧协议、读入上限、协议版本协商、输出字节预算、Rhai 燃料/深度/串长硬上限。
7. **公共仓库卫生**：被跟踪源码/脚本禁止硬编码本机盘符或 `C:\Users` / `/Users` / `/home` 路径（`[P2-PUBLIC-REPO-HYGIENE]`）。

---

## 3. Sprint 1 记录（v0.24.0 → v0.25.0）

### 3.1 诊断（Sprint 起点问题清单）

1. **根目录历史遗留**：5 个 PyQt6/PyInstaller 时代产物仍被 Git 跟踪，且 `README.md` / `docs/TUTORIAL.md` 残留指向它们的失效描述。
2. **前端单块过大**：`desktop` 生产包主 chunk `index-*.js` 达 `989.80 kB`，触发 Vite `>500 kB` 告警。
3. **畸形输入抗崩溃缺口**：`infer_bonds_spatial` 对 `±inf` 坐标存在 `i32` 加法溢出 panic 隐患（`inf → i32::MAX → gx+1 溢出`）；缺少专门的畸形输入回归测试套件。
4. **无演化手册**：缺少跨版本演化的 append-only 手册，治理知识散落于 CHANGELOG/规则文档。

### 3.2 变更

1. **治理清理**：`git rm` 5 个僵尸文件；`.gitignore` 将 `_audit_20261116/`、`_repair_20261116/`、`_smoke_20261116/` 泛化为 `_audit_*/`、`_repair_*/`、`_smoke_*/`；更新 README/TUTORIAL 的失效遗留描述。
2. **Vite 代码分割**：`desktop/vite.config.ts` 增加 `build.rollupOptions.output.manualChunks`（函数式），按 `react-vendor`（react / react-dom / scheduler / react-is / zustand）、`katex`、`lucide-react` 拆分。
3. **安全回归套件**：新增 `molforge-core/crates/molforge-core/tests/security_malformed_inputs.rs`（7 个测试），并在生产代码 `io.rs::infer_bonds_spatial` 修复 `±inf` 坐标导致的整数加法溢出 panic（增加非有限坐标跳过 + `saturating_add`）。
4. **版本同步**：5 份清单 + `Cargo.lock` + `package-lock.json` + `CHANGELOG.md` + `README.md` + `README_ZH.md` 统一至 `0.25.0`。

### 3.3 门禁实测数据（本地实跑）

| 门禁 | 命令 | 结果 | 耗时 |
| --- | --- | --- | --- |
| P2 架构门禁 | `python scripts/ci/verify_architecture_gates.py` | **PASSED（0 violations）** | ~1.1s |
| 版本同步检查 | `python scripts/ci/sync_versions.py --check` | **OK（5 清单 == 0.25.0）** | ~0.1s |
| Rust 全量测试 | `cargo test --workspace` | **全绿**（含新增 7 个安全测试） | ~90s |
| Rust Clippy | `cargo clippy --workspace --all-targets -- -D warnings` | **0 warnings / 0 errors** | ~13s（首跑） |
| 前端类型检查 | `npm run typecheck` | **exit 0** | ~3.6s |
| 前端 Lint | `npm run lint` | **exit 0** | ~9.9s |
| 前端测试 | `npm test` | **22/22 通过** | ~2.8s |
| 前端生产构建 | `npm run build` | **exit 0，主 chunk 989.80 kB → 455.34 kB，无 >500 kB 告警** | ~6.6s（缓存）/ ~13.6s（冷） |

---

## 4. 下一阶段候选里程碑（v0.26.0 高杠杆项）

按「投入产出比 / 风险可控」排序，供下一 Sprint 选型：

1. **3D WebGPU 渲染管线性能与真实样本测试**：针对大体系（数千原子 / 大轨迹）建立帧率、显存与数值稳定性的可复现基准，替换当前以手工目检为主的验证方式。
2. **Electron E2E 冒烟闭环**：把 `npm run test:e2e`（Playwright/Electron）纳入门禁，覆盖「启动 → 建分子 → 2D/3D 同步 → 导出」主链路，防止前端回归。
3. **CalChem/OPV 全链路强化**：完善 `opv.qc_couplings.v1` → `dynamol.run_bundle.v1` → `molnova.scene.v1` 的跨仓契约真实样本闭环与 SHA-256 溯源校验。
4. **Rhai Code Mode 目录化**：为 33 个宿主函数补齐安全模糊测试（畸形脚本/超深表达式/超长字符串），与 Rust 侧畸形输入套件对齐。
