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
7. **公共仓库卫生**：被跟踪源码/脚本禁止硬编码本机盘符或用户主目录（如 `<drive>:\<user>` / `/Users` / `/home`）路径（`[P2-PUBLIC-REPO-HYGIENE]`）。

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

---

## 5. Sprint 2 记录（v0.25.0 → v0.26.0）

### 5.1 诊断（Sprint 起点问题清单）

1. **目录缺乏单一事实源**：33 个 Rhai 宿主函数只有一份 `HOST_FUNCTIONS` 名字列表，与注册代码、文档、前端分散，目录与实现可静默漂移，前端也无法动态发现可用函数。
2. **沙箱/MCP 护栏缺少对抗回归**：燃料/深度/串长/数组上限、畸形输入抗崩溃、MCP 双帧与协议版本协商没有专门的集成测试套件，只能靠零散的单测覆盖。
3. **`molforge-server` 仅为二进制 crate**：`host_api_catalog()`、MCP 协议等公共逻辑无法被集成测试进程内调用，只能靠子进程黑盒验证（脆弱、慢、难断言）。
4. **`sync_versions.py` 只读不写**：版本升级需手工改 5 份清单 + `Cargo.lock` + `package-lock.json`，易漏改。

### 5.2 变更

1. **单一事实源目录（eval_vm.rs）**：新增 `HostFunctionSpec { name, category, signature, summary, mutates }`、`HOST_API_CATALOG`（33 项）、`host_api_catalog()`、`host_function_names()`，删除 `HOST_FUNCTIONS` 常量；错误提示改指向 `code_mode_catalog`。
2. **无破坏性暴露（lib.rs 的 `doctor_report()`）**：在保留全部既有字段的前提下追加顶层 `code_mode_catalog`（`host_api_catalog()` 序列化结果），同时覆盖 `--doctor` CLI 与 `GET /api/ai/doctor` HTTP。
3. **库/二进制分层**：新增 `src/lib.rs`（pub `doctor_report` / `eval_vm` / `mcp` / `routes` / `security` / `state` / `cli`），`main.rs` 收窄为薄二进制壳；MCP 帧协议/会话/协议枚举提升为 pub 供集成测试进程内调用；顺手修复 lib 化后暴露的 `clippy::result_unit_err`（`validate_origin` 错误类型 `()`→`&'static str`）与 `clippy::new_without_default`（`McpSession` 补 `Default`）。
4. **对抗安全回归（tests/eval_mcp_security_v026.rs，15 测）**：目录完整性 + 引擎可解析性、燃料/深度/串长/数组上限、语法诊断含 `line`、畸形输入（未知 preset / 非法导入 / 非法元素符号 / NaN/Inf 坐标 / 空分子 / 越界数值钳制）、MCP 双帧 + 三版本协商 + 未知方法拒绝 + 非法 JSON-RPC（`-32700` 子进程验证）、HTTP `/api/ai/doctor` 契约。
5. **前端闭环（desktop）**：`api.ts` 增 `HostFunctionSpec` 与 `getAiDoctor()`（`code_mode_catalog?`，保留 `fetchDoctor` 别名）；`CodeModeConsole.tsx` 挂载异步拉取目录、可折叠 "API Catalog" 面板（关键词/分类筛选 + 点击插入模板）、`Ctrl+Enter`/`Cmd+Enter` 运行、清空输出；扩充 `code_mode_console.test.tsx`（5 测）与 `api_parity_contract.test.ts`（3 测）。
6. **版本同步器升级**：`sync_versions.py` 支持可写（5 清单 + `Cargo.lock` + `package-lock.json`），统一至 `0.26.0`，并追加 CHANGELOG、更新 README/README_ZH。

### 5.3 门禁实测数据（本地实跑）

| 门禁 | 命令 | 结果 |
| --- | --- | --- |
| P2 架构门禁 | `python scripts/ci/verify_architecture_gates.py` | **PASSED（0 violations）** |
| 版本同步检查 | `python scripts/ci/sync_versions.py --check` | **OK（5 清单 == 0.26.0）** |
| Rust 全量测试 | `cargo test --workspace` | **全绿（95 tests，含 15 个新安全测试）** |
| Rust Clippy | `cargo clippy --workspace --all-targets -- -D warnings` | **0 warnings / 0 errors** |
| 前端类型检查 | `npm run typecheck` | **exit 0** |
| 前端 Lint | `npm run lint` | **exit 0** |
| 前端测试 | `npm test` | **26/26 通过** |
| 前端生产构建 | `npm run build` | **exit 0，主 chunk 458.75 kB（无 >500 kB 告警）** |

### 5.4 学到的工程模式

1. **目录即文档、序列化即暴露**：`HOST_API_CATALOG` 是唯一事实源，`doctor_report()` 只做序列化，前端/测试/CLI 共用一份，杜绝"文档与注册漂移"。
2. **库/二进制分层使集成测试白盒化**：MCP 帧协议与沙箱护栏改为进程内断言（快、确定、可精确断言），仅保留 1 个 `-32700` 子进程端到端冒烟。
3. **护栏测试必须用真实触发器**：Rhai 无 `mut` 关键字、无字符串 `*` 重复算子——先探测真实错误码再写断言，避免把"语法错误"误判成"深度/长度上限"。
4. **lib 化是 clippy 激活的预期成本**：公共 API 化会激活二进制 crate 时代被隐藏的 `result_unit_err` / `new_without_default`，应一次性收口而非用 allow 掩盖。

### 5.5 下一阶段候选里程碑（v0.27.0 高杠杆项）

1. **3D WebGPU 渲染管线性能与真实样本基准**：大体系（数千原子/大轨迹）帧率、显存与数值稳定性可复现基准，替换手工目检。
2. **Electron E2E 冒烟闭环**：把 `npm run test:e2e` 纳入门禁，覆盖"启动→建分子→2D/3D 同步→导出"主链路。
3. **CalChem/OPV 跨仓契约真实样本闭环**：`opv.qc_couplings.v1 → dynamol.run_bundle.v1 → molnova.scene.v1` 真实样本 + SHA-256 溯源校验。
4. **签名驱动的参数化目录表单**：前端依据 `signature` 生成带参数输入的调用表单，替代裸文本模板插入。

---

## 6. Sprint 3 记录（v0.26.0 → v0.27.0）

### 6.1 诊断（Sprint 起点问题清单）

1. **3D 渲染数值稳定性缺口**：`WebGPUMolEngine.rebuildBuffers` 直接把 `coords` 写入 GPU `Float32Array`，单个 `NaN/±Inf` 坐标会进入实例缓冲污染整个 3D 视口；`decodeBinaryMolecule` 的包围盒对 `±Inf` 无防护（`boundingRadius` 会变 `Infinity`、`center` 变 `NaN`），破坏相机 fit 与雾效。
2. **实例打包逻辑内联且不可测**：原子/键实例打包、半径与选中态计算全部内联在 `rebuildBuffers` 里，与 WGSL 布局（32B 原子 / 64B 键）耦合，无法脱离真实 GPU 设备做确定性基准，也没有显存估算。
3. **Cube 等值面退化网格未收口**：`extractMarchingTetrahedra` 对空网格、常数场、超范围 isovalue、非有限体素值缺少显式防护，`NaN` 体素可能经梯度/插值泄漏为 `NaN` 法向或顶点。
4. **Rust `--bench` 缺少大体系维度**：现有微基准只覆盖咖啡因量级，无法反映数千原子下 `infer_bonds_spatial` 与序列化的真实耗时。

### 6.2 变更

1. **纯函数缓冲打包模块（`desktop/src/engine/instancePacking.ts`）**：新增 `sanitizeFinite` / `packAtomInstances` / `packBondInstances` / `computeBoundingSphere` / `estimateSceneVramBytes`，作为 32B 原子 / 64B 键实例布局的单一事实源。
2. **引擎复用纯函数（`WebGPUMolEngine.ts`）**：`rebuildBuffers` 改用 `packAtomInstances` / `packBondInstances`（写入前净化非有限坐标），`setMolecule` 用 `computeBoundingSphere` 重算净化后的包围球并用于相机 fit 与雾效，`estimateSceneVramBytes` 的结果写入 `EngineTelemetry.vramBytes` 并在 HUD 显示显存占用；`GPUBuffer` 替换路径延续「先 `destroy()` 旧缓冲再重建」的不变式。
3. **等值面数值加固（`cubeIsosurface.ts`）**：`extractMarchingTetrahedra` 导出并对空网格/非有限 isovalue 早退、跳过含非有限体素值的立方体、法向单位化与顶点/颜色有限性回退，保证零崩溃且输出全有限顶点。
4. **确定性基准套件（`desktop/tests/webgpu_engine_bench.test.ts`，7 测）**：5,000 原子 + 6,000 键大体系（字节对齐/全有限/包围盒精度/显存估算/打包耗时）、32³ 合成高斯轨道等值面（全有限顶点/单位法向/正负双叶对称）、畸形与退化边界（0 原子、单原子、NaN/±Inf、常数场、极端 isovalue、NaN 体素）。
5. **Electron E2E（`run-electron-e2e.mjs`）**：AI Copilot HUD 场景补入 `Code Mode` 切换与 `API Catalog` 可见性断言。
6. **Rust 大体系基准（`cli.rs` + `cli_smoke_v021.rs`）**：新增确定性 2,000 原子线性碳寡聚体基准（`infer_bonds_spatial` / `.mforge` 二进制导出 / XYZ 几何导出），输出 `large_system` 段与三项 `ms/op`，保持 JSON 向后兼容；补 `--bench --iters 2` 有限非负冒烟断言。

### 6.3 门禁实测数据（本地实跑）

| 门禁 | 命令 | 结果 |
| --- | --- | --- |
| P2 架构门禁 | `python scripts/ci/verify_architecture_gates.py` | **PASSED（0 violations）** |
| 版本同步检查 | `python scripts/ci/sync_versions.py --check` | **OK（5 清单 == 0.27.0）** |
| Rust 全量测试 | `cargo test --workspace` | **全绿（96 tests，含新增大体系基准冒烟）** |
| Rust Clippy | `cargo clippy --workspace --all-targets -- -D warnings` | **0 warnings / 0 errors** |
| 前端类型检查 | `npm run typecheck` | **exit 0** |
| 前端 Lint | `npm run lint` | **exit 0** |
| 前端测试 | `npm test` | **33/33 通过（含 7 个新基准/稳定性测试）** |
| 前端生产构建 | `npm run build` | **exit 0，主 chunk 461.30 kB（无 >500 kB 告警）** |

### 6.4 大体系基准数据（`molforge-server --bench --iters 50`，debug profile）

| 指标 | 值 |
| --- | --- |
| `atom_count` | 2000 |
| `bond_count`（`infer_bonds_spatial` 感知） | 1999 |
| `infer_bonds_spatial_2000` | 8.796 ms/op |
| `mforge_binary_export_2000` | 24.368 ms/op |
| `xyz_geometry_export_2000` | 0.621 ms/op |
| `.mforge` 载荷 | 28405 B |
| XYZ 载荷 | 86025 B |

### 6.5 学到的工程模式

1. **实例布局单一事实源**：把「原子 8 float=32B、键 16 float=64B」的 WGSL 布局抽成纯函数后，生产管线与基准测试共用同一份代码，0 重复、0 孤儿，并让无 GPU 的确定性基准成为可能。
2. **净化 vs 过滤按语义分流**：写入 GPU 缓冲用「净化」把非有限坐标替换为有限回退值（保证缓冲全有限）；计算包围球用「过滤」直接跳过非有限坐标（避免把畸形点拉偏盒体），两者目标不同、实现分离。
3. **等值面退化防御要落到最小单元**：常数场/超范围 iso 天然无穿越面可安全返回空网格；但 `NaN` 体素必须按「立方体」粒度跳过，否则会经梯度与线性插值泄漏成 `NaN` 法向。
4. **大体系基准用确定性构造而非真实文件**：2,000 原子 zigzag 碳链用公式生成，无需外部样本即可稳定复现空间成键与序列化的 O(N) 行为。

### 6.6 下一阶段候选里程碑（v0.28.0 高杠杆项）

1. **真实大体系帧率与显存基准**：在 WebGPU 下实测数千原子/大轨迹的 fps 与 `GPUBuffer` 显存（`estimateSceneVramBytes` 已就绪），对比 Canvas2D 回退路径。
2. **Electron E2E 纳入门禁**：把 `npm run test:e2e` 挂进外层门禁，覆盖「启动 → 建分子 → 2D/3D 同步 → Code Mode → 导出」主链路，防前端回归。
3. **等值面自适应 stride 的保真回归**：对 >1.5M 网格的 stride=2 路径补全顶点/法向保真基准，确认退化抽样不破坏等值面拓扑。
4. **签名驱动参数化目录表单**：前端依据 `signature` 生成带参数输入的调用表单，替代裸文本模板插入。

---

## 7. Sprint 4 记录（v0.27.0 → v0.28.0）

### 7.1 诊断（Sprint 起点问题清单）

1. **跨仓产物包缺少离线防篡改闭环**：MolForge 已能导出携带 `sha256_chain` 的 `dynamol.run_bundle.v1`、`provenance.v1`、`molnova.scene.v1` 与 `opv.qc_couplings.v1`，但缺少覆盖内核、CLI、HTTP 与桌面端的 fail-closed 离线核验器，无法在 CI/HPC 或桌面 UI 一键拦截产物篡改、文件缺失或路径穿越。
2. **Rust `Result` 别名遮蔽收口**：`opv_ecosystem.rs` 内新增辅助函数 `read_json_object` 需显式使用 `std::result::Result<Value, String>` 以避免与 `crate::Result<T>` 冲突。

### 7.2 变更

1. **纯 Rust 零 panic 核验内核（`molforge-core/src/opv_ecosystem.rs`）**：新增 `BundleFileCheck`、`BundleVerificationReport` 与 `verify_dynamol_run_bundle(bundle_dir)`，核验多份 JSON 契约 `schema`、阻断 `..` 及绝对路径穿越，并逐一重算磁盘产物 SHA-256 与记录哈希比对（任何篡改/缺失/损坏均 fail-closed 返回 `ok: false`）。
2. **Server CLI 与 HTTP 贯通（`molforge-server`）**：新增 `molforge-server --verify-bundle <dir>`（合法 exit 0，异常非零退出，供 CI/HPC 流水线集成）与 `POST /api/opv/verify-bundle`（复用 `security.rs` 路径校验）。
3. **前端一键核验（`desktop/`）**：`api.ts` 新增 `BundleVerificationReport` 与 `verifyOpvBundle`；`OpvPipelineModal.tsx` 在导出结果区新增 **「核验 SHA-256 溯源包」** 按钮及实时绿/红状态徽章与异常明细。
4. **全层防篡改回归测试**：`opv_ecosystem_e2e.rs`（合法/1 字节篡改/缺文件/路径穿越）、`cli_smoke_v021.rs`（`--verify-bundle` 退出码校验）、`api_parity_contract.test.ts`（`POST /api/opv/verify-bundle` 契约解析）。
5. **版本与文档同步**：5 份清单 + `Cargo.lock` + `package-lock.json` + `CHANGELOG.md` + `README.md` / `README_ZH.md` 统一至 `0.28.0`。

### 7.3 门禁实测数据（本地实跑）

| 门禁 | 命令 | 结果 |
| --- | --- | --- |
| P2 架构门禁 | `python scripts/ci/verify_architecture_gates.py` | **PASSED（0 violations）** |
| 版本同步检查 | `python scripts/ci/sync_versions.py --check` | **OK（5 清单 == 0.28.0）** |
| Rust 全量测试 | `cargo test --workspace --jobs 2` | **全绿（98 tests，含防篡改 e2e + CLI 退出码测试）** |
| Rust Clippy | `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings` | **0 warnings / 0 errors** |
| 前端类型检查 | `npm run typecheck` | **exit 0** |
| 前端 Lint | `npm run lint` | **exit 0** |
| 前端测试 | `npm test` | **34/34 通过（含 `verifyOpvBundle` 契约测试）** |
| 前端生产构建 | `npm run build` | **exit 0，主 chunk 462.90 kB（无 >500 kB 告警）** |

### 7.4 学到的工程模式

1. **半成品接力可无缝收口**：即使豆包 CLI 因本机桥接重启中断在最后收尾阶段，只要核心垂直切片已落盘，总管只需做 1 行编译修复 + 补齐契约测试 + 跑通全量 8 项门禁即可零返工闭环。
2. **避免 Cargo 文件锁争抢**：远程桥接下不要并发发起 `cargo test` 与 `cargo clippy`，应顺序串联进单一后台任务并配合 `--jobs 2`，彻底规避 RPC 超时与编译目录锁等待。

### 7.5 下一阶段候选里程碑（v0.29.0 高杠杆项）

1. **签名驱动的参数化 Code Mode 表单 + 运行历史**：前端依据 `HostFunctionSpec.signature` 自动生成参数输入表单与历史脚本回放，提升 33 个 Rhai 宿主函数的实战易用性。
2. **等值面自适应 stride（>1.5M 体素）保真回归**：对 `128³` 高分辨体素网格的 `stride=2` 路径补齐拓扑、包围盒与法向保真基准。
3. **Electron E2E 实跑纳入门禁**：自动化执行 `npm run test:e2e` 覆盖启动→建模→2D/3D→Code Mode→导出主链路。

---

## 8. Sprint 5 记录（v0.28.0 → v0.29.0）

### 8.1 诊断（Sprint 起点问题清单）

1. **`signature` 是唯一可机读的参数信息**：`HostFunctionSpec` 只有 `name/category/signature/summary/mutates`，前端只能从 `signature` 切出裸参数名插入占位模板，无法按类型渲染参数表单、给出安全默认值或做类型合法化。
2. **版本同步脚本对锁文件过度匹配**：`sync_versions.py` 的 `write_package_lock` 用 `re.subn` 全文替换旧版本号，恰逢传递依赖 `scheduler@0.28.0` 与项目版本同号，导致 `0.28.0 → 0.29.0` 时命中 3 处（2 处根条目 + 1 处依赖）而抛错。

### 8.2 变更

1. **Rust 单一事实源扩展（`eval_vm.rs`）**：新增 `HostParamSpec { name, param_type, default_value }`，为 `HostFunctionSpec` 增加 `params` 与 `return_type`，并把全部 33 个 Rhai 宿主函数补齐结构化参数（无参函数用 `&[]`），使每条 `signature` 都能由 `name + params + return_type` 逐字重建；`--doctor` / `GET /api/ai/doctor` / MCP `molforge_doctor` 自动随序列化携带新字段。
2. **Rust 契约与不变量测试（`eval_mcp_security_v026.rs`）**：新增「签名逐字重建 + `param_type ∈ {string,int,float,bool}` + `return_type` 非空」不变量，以及 `--doctor` CLI 与 `GET /api/ai/doctor` 响应逐条校验 `params`（含 `default_value`）与 `return_type`（抽查 5 参数 `export_gjf`）。
3. **前端类型与纯函数模块**：`api.ts` 新增 `HostParamSpec`，并在 `HostFunctionSpec` 上以可选字段 `params?` / `return_type?` 兼容旧服务端；新增零孤儿纯函数模块 `codeModeCatalog.ts`（`resolveFunctionParams` / `formatRhaiLiteral` / `buildParameterizedCall`），被 `CodeModeConsole.tsx` 直接导入。
4. **桌面端交互升级（`CodeModeConsole.tsx`）**：保留 `Insert ${fn.name}` 与既有行为；为带参函数新增 `Configure` 表单（`bool`→checkbox、`int`/`float`→number、`string`→text，预填默认值）、实时 Rhai 调用预览、`Insert Call` / `Run Call`；新增 12 条会话级运行历史（`Load` / `Re-run` / `Clear History`）。
5. **前端测试补齐**：`code_mode_console.test.tsx` 保留原 5 测并新增纯函数与参数化表单/历史共 7 测（合计 12）；`api_parity_contract.test.ts` 新增 `params` / `return_type` 契约覆盖（合计 5）。
6. **版本同步加固与文档同步**：`sync_versions.py` 的 `write_package_lock` 限制 `count=2`（只替换根条目），随后 5 份清单 + `Cargo.lock` + `package-lock.json` + `CHANGELOG.md` + `README.md` / `README_ZH.md` 统一至 `0.29.0`。

### 8.3 门禁实测数据（本地实跑）

| 门禁 | 命令 | 结果 |
| --- | --- | --- |
| P2 架构门禁 | `python scripts/ci/verify_architecture_gates.py` | **PASSED（0 violations）** |
| 版本同步检查 | `python scripts/ci/sync_versions.py --check` | **OK（5 清单 == 0.29.0）** |
| Rust 全量测试 | `cargo test --workspace --jobs 2` | **全绿（100 tests，含签名重建 + doctor 契约测试）** |
| Rust Clippy | `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings` | **0 warnings / 0 errors** |
| 前端类型检查 | `npm run typecheck` | **exit 0** |
| 前端 Lint | `npm run lint` | **exit 0** |
| 前端测试 | `npm test` | **42/42 通过（`code_mode_console` 12 + `api_parity_contract` 5）** |
| 前端生产构建 | `npm run build` | **exit 0，主 chunk 469.25 kB（无 >500 kB 告警）** |

### 8.4 学到的工程模式

1. **签名重建作为不变量测试**：把 `signature` 降级为「派生结果」，用 `params + return_type` 在测试里逐字重建并断言相等，任何参数补齐错误都会立即红，杜绝目录与文档漂移。
2. **可选字段 + 签名回退双保险**：前端 `params?` / `return_type?` 保持对旧服务端兼容；`resolveFunctionParams` 在缺省时从 `signature` 解析并给安全默认值，使 UI 在新旧后端都能工作。
3. **纯函数与组件分层**：把 Rhai 字面量转义/参数解析/调用拼接抽成无副作用的 `.ts` 模块，`vitest` 可直接单测字符串边界（引号/换行/±Inf/非法数），无需渲染组件。
4. **锁文件根条目与传递依赖同号碰撞**：npm lockfile 的根 `version` 可能与传递依赖恰好同号，版本同步必须限定「仅根条目」的替换数量，而不是全文 `re.subn`。

### 8.5 下一阶段候选里程碑（v0.30.0 高杠杆项）

1. **Electron E2E 参数化表单纳入门禁**：在 `run-electron-e2e.mjs` 覆盖「展开 Configure → 改参数 → Run Call → 历史回放」主链路。
2. **运行历史持久化与导出**：用 `localStorage` 跨会话保留历史，支持一键导出/导入 `.json` 脚本集。
3. **导入类参数表单的粘贴体验**：为 `import_xyz/mol/pdb/cdxml` 提供多行文本域与文件选择，减少长字符串在单行输入框中的编辑摩擦。

---

## 9. Sprint 6 记录（v0.29.0 → v0.30.0）

### 9.1 诊断（Sprint 起点问题清单）

1. **各向异性/斜交 `.cub` 网格法向畸变**：旧 `gradAt` 只在索引空间做负中心差分并归一化，既未按实际索引跨度归一（网格边界单侧差分会引入 2× 梯度阶跃），也从未用基矩阵 `A = [a0 | a1 | a2]` 的逆转置 `A^{-T}` 映射回物理笛卡尔空间——非等距/斜交网格下法向显著偏离真实径向。
2. **>1.5M 体素网格缺保真回归**：`stride=2` 自适应路径已存在但无确定性基准，无法证明降采样不破坏等值面拓扑、包围盒与法向精度。
3. **表面遥测缺失**：渲染引擎没有暴露三角形数/实际步长，HUD 无法提示自适应降采样是否已生效，也无法定位大网格 GPU 缓冲膨胀。

### 9.2 变更

1. **`desktop/src/engine/cubeIsosurface.ts`**：新增 `ADAPTIVE_STRIDE_VOXEL_THRESHOLD`（`1_500_000`）与 `computeAdaptiveStride(dims)`；`extractMarchingTetrahedra` 的 `gradAt` 按 `di/dj/dk = max(1, ip-im)` 归一中心/单侧差分（消除边界 2× 阶跃），再用 `A^{-T}` 把索引空间梯度精确映射到物理空间（`|det(A)| < 1e-18` 时优雅回退到索引空间归一化梯度）；新增可选末参 `options?: { stride?: number }`（钳制为 `>= 1` 有限整数），并在 `SurfaceMeshData` 补齐 `stride` / `triangleCount` / `gridDims`（空网格早退分支亦同步填充）。
2. **`WebGPUMolEngine.ts` + `Viewport3D.tsx`**：`EngineTelemetry` 新增 `surfaceTriangles`（总三角形数）与 `surfaceStride`（最大步长，无表面时为 `0`），`setSurfaceMeshes` 计算并随既有 `vramBytes` 一起上报、`clearSurfaces` 归零；HUD 在 `surfaceTriangles > 0` 时紧凑展示三角形数，并在 `surfaceStride > 1` 时显示 `stride ×N` 徽章。
3. **`desktop/tests/webgpu_engine_bench.test.ts`**：新增 3 个确定性回归测试——`128³`（`2,097,152` 体素）高斯球体 `stride=2` 保真、显著各向异性正交网格（`0.25/0.5/1.0 Å`）物理法向精度（永久防回归旧索引空间梯度畸变）、显式 `stride=2` 覆盖双轨对比。
4. **版本与文档同步**：5 份清单 + `Cargo.lock` + `package-lock.json` + `CHANGELOG.md` + `README.md` / `README_ZH.md` 统一至 `0.30.0`。

### 9.3 门禁实测数据（本地实跑）

| 门禁 | 命令 | 结果 |
| --- | --- | --- |
| P2 架构门禁 | `python scripts/ci/verify_architecture_gates.py` | **PASSED（0 violations）** |
| 版本同步检查 | `python scripts/ci/sync_versions.py --check` | **OK（5 清单 == 0.30.0）** |
| Rust 全量测试 | `cargo test --workspace --jobs 2` | **全绿（100 tests）** |
| Rust Clippy | `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings` | **0 warnings / 0 errors** |
| 前端类型检查 | `npm run typecheck` | **exit 0** |
| 前端 Lint | `npm run lint` | **exit 0** |
| 前端测试 | `npm test` | **45/45 通过（含 3 个新增保真测试）** |
| 前端生产构建 | `npm run build` | **exit 0，主 chunk 470.89 kB（无 >500 kB 告警）** |

### 9.4 `128³` 与各向异性实测指标（本地实跑）

| 指标 | 值 |
| --- | --- |
| `128³` 体素数 | `2,097,152`（> `1.5M` 阈值） |
| `computeAdaptiveStride([128,128,128])` | `2` |
| `128³` 提取顶点 / 三角形 | `104,760` 顶点 / `34,920` 三角形 |
| `128³` 径向半径平均误差 | `0.00125 Å`（max `0.00706 Å`，体素步长 `0.0945 Å`） |
| `128³` 解析半径 `R`（σ=2.0, iso=0.25） | `3.3302 Å` |
| `128³` 法向 vs 径向 `avg |dot|` | `1.00000` |
| 各向异性（`0.25/0.5/1.0 Å`）顶点 | `6,408` |
| 各向异性 `avg |dot(n, r̂)|` | `0.99977` |

### 9.5 学到的工程模式

1. **`A^{-T}` 是物理空间法向的唯一正确映射**：对正交非等距网格退化为「分量除以轴长」，但用逆转置统一实现后斜交网格无需特判，一套代码覆盖两种情形。
2. **退化回退必须显式**：`|det(A)| < 1e-18` 时回退到索引空间归一化梯度，避免奇异基矩阵经除法泄漏 NaN/Inf。
3. **保真基准用解析场 + 几何不变量**：高斯球/二次球面 + `|dot(n, r̂)|` 与径向误差断言，能永久防回归旧索引空间梯度畸变，且无需真实 `.cub` 样本即可确定性复现。
4. **遥测字段与 GPU 缓冲生命周期分离**：三角形数/步长在 `setSurfaceMeshes` 计算并随既有遥测快照上报，`clearSurfaces` 归零，HUD 仅在 `>0`/`>1` 时显示，避免无表面时的噪声。

### 9.6 下一阶段候选里程碑（v0.31.0 高杠杆项）

1. **Electron E2E 等值面与遥测纳入门禁**：在 `run-electron-e2e.mjs` 覆盖「加载 `.cub` → 自适应 `stride` 徽章出现 → 高清 PNG 导出」主链路。
2. **斜交（非正交）网格真实样本测试**：用真实 VASP/Gaussian 斜交 `.cub` 验证 `A^{-T}` 映射在真实数据上的法向精度，补一条端到端样本。
3. **表面提取性能基准**：对 >1.5M 网格的 `stride=1` vs `stride=2` 提取耗时与显存做确定性对比，指导默认阈值调优。

---

## 10. Sprint 7 记录（v0.30.0 → v0.31.0）

### 10.1 诊断（Sprint 起点问题清单）

1. **Code Mode 运行历史易失**：`CodeModeConsole` 的运行历史仅存内存 `useState`，关闭 AI 浮层或重启桌面端即清空，无法沉淀常用 Rhai 筛选工作流，也缺少脚本包导入导出机制。
2. **多行分子载荷在单行输入框中丢失换行**：`import_xyz` / `import_mol` / `import_pdb` / `import_cdxml` 的 `text`/`xml` 参数原本渲染为 `<input type="text">`，粘贴多行分子文本会被折叠换行导致解析失败。
3. **本机豆包 CLI 月度额度耗尽**：本轮调度豆包 CLI 时返回 `paid_quota_exhausted`（`本月额度已用完`），由编排总管按零浪费原则直接接管完成垂直切片与全量 8 项门禁验收。

### 10.2 变更

1. **纯函数持久化与多行规则（`desktop/src/components/common/codeModeCatalog.ts`）**：新增 `CODE_MODE_HISTORY_STORAGE_KEY`、`CODE_MODE_HISTORY_SCHEMA`（`molforge.code_mode_history.v1`）、`CODE_MODE_HISTORY_LIMIT`、`CodeModeHistoryEntry`、`isMultilineParam`、`loadPersistedHistory` / `savePersistedHistory`（容错损坏 JSON 与配额/隐私存储异常）以及 `serializeHistoryPack` / `parseHistoryPack`（fail-closed schema 与条目净化）。
2. **`CodeModeConsole.tsx` 升级**：复用 `codeModeCatalog.ts` 共享类型与上限；启动自动恢复历史并在运行/清空时同步落盘；对 `import_*` 的 `text`/`xml` 参数渲染 `<textarea rows={4}>` 保留完整换行；在 `History` 面板新增 `Export JSON` 与 `Import JSON`（合并去重 + 错误 `role="alert"` 告警且不破坏既有历史）。
3. **前端与 E2E 回归（`code_mode_console.test.tsx`、`run-electron-e2e.mjs`）**：新增 6 项单测/组件测试（45 → 51 tests），覆盖多行参数识别、存储异常容错、JSON 包往返与 fail-closed 拒绝、跨卸载持久化、`import_xyz` 多行转义预览及 JSON 导入交互；`run-electron-e2e.mjs` Scene `04c` 增加 `Configure export_gjf` 参数表单与预览断言。
4. **版本与文档同步**：5 份版本清单 + 锁文件同步至 `0.31.0`（严格 `v0.x`），更新 `CHANGELOG.md`、`README.md`、`README_ZH.md`。

### 10.3 门禁实测数据（本地实跑）

| 门禁 | 命令 | 结果 |
| --- | --- | --- |
| P2 架构门禁 | `python scripts/ci/verify_architecture_gates.py` | **PASSED（0 violations）** |
| 版本同步检查 | `python scripts/ci/sync_versions.py --check` | **OK（5 清单 == 0.31.0）** |
| Rust 全量测试 | `cargo test --workspace --jobs 2` | **全绿（100/100 passed）** |
| Rust Clippy | `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings` | **0 warnings / 0 errors** |
| 前端类型检查 | `npm run typecheck` | **exit 0** |
| 前端 Lint | `npm run lint` | **exit 0** |
| 前端测试 | `npm test` | **51/51 通过（7 test files，含 6 个新测试）** |
| 前端生产构建 | `npm run build` | **exit 0，主 chunk 474.57 kB / gzip 131.20 kB（无 >500 kB 告警）** |

### 10.4 学到的工程模式

1. **导入 JSON 必须 fail-closed 且隔离既有状态**：显式校验版本化 `schema`（`molforge.code_mode_history.v1`）与非空合法条目数组，失败时仅渲染告警而不覆写当前历史与 `localStorage`。
2. **共享纯函数消除组件测试隔离陷阱**：`localStorage` 持久化上线后，所有 `CodeModeConsole` 测试分组的 `beforeEach` 必须清理 `window.localStorage`，避免前序用例状态泄漏。

### 10.5 下一阶段候选里程碑（v0.32.0 高杠杆项）

1. **斜交（非正交）`.cub` 完整解析与 `A^{-T}` 法向端到端回归**：覆盖三斜/斜交晶胞 `.cub` 文件解析、三线性 ESP 采样与物理空间法向精度。
2. **Rust `molforge-core` 边界与大体系性能深化**：扩展 `--screen` 高通量批筛对畸形 SDF/XYZ 混合输入的容错与汇总报告。
3. **Electron E2E 自动化门禁实跑**：补齐参数化表单、历史持久化与表面遥测 HUD 的端到端真机回归。

---

## 11. Sprint 8 记录（v0.31.0 → v0.32.0）

### 11.1 诊断（Sprint 起点问题清单）

1. **`--screen` 脚本失败被静默计入 `passed`**：`molforge-server/src/cli.rs` 原实现在 `--script` 触发 Rhai 语法/运行期/步数超限错误时，仍把该分子记为 `ok: true` 并累加 `passed`，导致 CI/HPC 批筛无法区分解析失败与脚本失败。
2. **缺少严格门禁退出码、递归目录与诊断指标**：`--screen` 此前恒定返回退出码 `0`，不支持 `--strict` / `--fail-on-error`（无法阻断含坏样本或空目录的批筛流水线）、不支持 `--recursive` 扫描嵌套候选分子库，且未统计 `parse_failed` / `eval_failed` / `skipped` 与 `elapsed_ms`。
3. **CSV 导出丢弃 `--script` 结果且未转义 `\r`**：原 CSV 头缺少 `stage` 与 `eval` 列，且 `esc` 未转义 `\r`，含 CRLF 的错误消息可能破坏 RFC-4180 行边界。

### 11.2 变更

1. **`molforge-core/crates/molforge-server/src/cli.rs` + `main.rs`**：将 `--screen` 拆分为纯函数与独立入口（`collect_screen_files`、`escape_csv_cell`、`render_screen_csv`、`run_screen_cli`），零 `unwrap`/`expect`/`panic!`；新增 `--recursive` / `-r`（深度上限 16、跳过符号链接、按规范化 `/` 相对路径确定性排序）、`--strict` / `--fail-on-error`（`failed > 0` 或 `total == 0` 时输出 `ok: false` 并返回退出码 `1`）与 `--max-ops <N>`（`1,000..=5,000,000`）；细化 `parse_failed` / `eval_failed` / `skipped` / `elapsed_ms` 与逐行 `stage: "ok" | "parse" | "eval"`；升级 RFC-4180 CSV 转义（含 `\r`）并补充 `stage` 与 `eval` 列；同步更新 `--help` 文案。
2. **`molforge-core/crates/molforge-server/tests/cli_smoke_v021.rs`**：新增 3 项端到端二进制测试（Rust 全量测试 100 → 103）：混合畸形 `.xyz`/`.sdf` + 跳过 `.txt` + `--strict` 退出码校验、`--script` 正常产出与 `--max-ops 1000` 失控脚本隔离（验证 `stage: "eval"` 与已解析分子 `formula` 保留）、以及 `--recursive` 嵌套子目录与空目录 `--strict` 行为。
3. **版本与文档同步**：5 份清单 + 锁文件同步至 `0.32.0`（严格 `v0.x`），更新 `CHANGELOG.md`、`README.md`、`README_ZH.md`。

### 11.3 门禁实测数据（本地实跑）

| 门禁 | 命令 | 结果 |
| --- | --- | --- |
| P2 架构门禁 | `python scripts/ci/verify_architecture_gates.py` | **PASSED（0 violations）** |
| 版本同步检查 | `python scripts/ci/sync_versions.py --check` | **OK（5 清单 == 0.32.0）** |
| Rust 全量测试 | `cargo test --workspace --jobs 2` | **全绿（103/103 passed，含 3 项 `--screen` 新测试）** |
| Rust Clippy | `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings` | **0 warnings / 0 errors** |
| 前端类型检查 | `npm run typecheck` | **exit 0** |
| 前端 Lint | `npm run lint` | **exit 0** |
| 前端测试 | `npm test` | **51/51 通过（7 test files）** |
| 前端生产构建 | `npm run build` | **exit 0，主 chunk 474.57 kB / gzip 131.20 kB（无 >500 kB 告警）** |

### 11.4 学到的工程模式

1. **批处理 CLI 必须区分「解析失败」与「后处理脚本失败」**：把 `stage`（`ok` / `parse` / `eval`）与 `parse_failed` / `eval_failed` 独立暴露，既保留已解析分子的化学摘要便于排障，又防止失败脚本被错误计入 `passed`。
2. **默认向后兼容 + `--strict` 显式 fail-closed**：保持无 `--strict` 时的宽容退出码 `0` 不破坏既有批筛脚本，同时用 `--strict` 满足 CI/HPC 流水线的严格阻断需求。

### 11.5 下一阶段候选里程碑（v0.33.0 高杠杆项）

1. **斜交（三斜）`.cub` 完整解析、三线性 ESP 采样与 `A^{-T}` 法向端到端回归**：在 `cubeIsosurface.ts` + `webgpu_engine_bench.test.ts` 验证非正交晶胞 `.cub` 文本解析、ESP 采样精度与物理空间法向不变量。
2. **`--screen` 多记录 `.sdf`（`$$$$` 分隔）拆分与并行化**：支持单个多分子 `.sdf` 文件自动展开为逐条记录筛选，并引入可控并发度加速千级分子库扫描。
3. **Electron E2E 自动化门禁实跑**：补齐参数化表单、历史持久化与表面遥测 HUD 的端到端真机回归。

---

## 12. Sprint 9 记录（v0.32.0 → v0.33.0）

### 12.1 诊断（Sprint 起点问题清单）

1. **`.cub` 解析器缺少 DoS 上限、有限性校验与非法体素拦截**：`parseGaussianCube` 未校验格点总数上限与原点/轴向量有限性，且在遇到 `NaN`/非法体素 token 时静默跳过导致后续所有体素索引错位；多轨道打包（`N_MO > 1`）与跨行 DSET_IDS MO 头也未显式拦截或处理。
2. **`sampleCubeTrilinear` 存在上边界 `1e-4` 偏差与非有限查询泄漏**：原 `Math.min(nx - 1.0001, fi)` 在格点精确上表面引入 `0.0001` 体素偏移，且未拦截 `NaN`/`Infinity` 坐标查询。
3. **缺少真实三斜（斜交）`.cub` 文本端到端回归**：此前 `A^{-T}` 仅覆盖程序构造的正交各向异性网格，未验证「三斜 `.cub` 文本序列化 → 解析 → 三线性 ESP 采样 → `A^{-T}` 物理法向」全链路。

### 12.2 变更

1. **`desktop/src/engine/cubeIsosurface.ts`**：新增 `MAX_CUBE_VOXELS`（`64,000,000`）与 `MAX_CUBE_ATOMS`（`100,000`）防 OOM 守卫；对原点、轴向量、格点数与原子行做严格有限性检查；fail-closed 拒绝含 `NaN`/非法体素值及多轨道打包（`N_MO > 1`）文件并支持跨行 DSET_IDS MO 头；修复 `sampleCubeTrilinear` 上边界钳制（精确命中 `nx - 1` 无 `1e-4` 偏移）并拦截非有限查询坐标。
2. **`desktop/tests/webgpu_engine_bench.test.ts`**：新增 4 项确定性回归测试（前端测试 51 → 55），覆盖三斜 `.cub`（含 MO 头）解析与 `A^{-T}` 球面物理法向（`avg |dot| > 0.99`）、三斜晶胞内部及精确上边界角点三线性 ESP 采样与 `buildEspSurfaceMesh` BWR 映射、负轴向格点数（直接 Å 约定）以及畸形头/DoS 超限/`NaN` 体素与查询的 fail-closed 防护。
3. **版本与文档同步**：5 份清单 + 锁文件统一至 `0.33.0`（严格 `v0.x`），更新 `CHANGELOG.md`、`README.md`、`README_ZH.md`。

### 12.3 门禁实测数据（本地实跑）

| 门禁 | 命令 | 结果 |
| --- | --- | --- |
| P2 架构门禁 | `python scripts/ci/verify_architecture_gates.py` | **PASSED（0 violations）** |
| 版本同步检查 | `python scripts/ci/sync_versions.py --check` | **OK（5 清单 == 0.33.0）** |
| Rust 全量测试 | `cargo test --workspace --jobs 2` | **全绿（103/103 passed）** |
| Rust Clippy | `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings` | **0 warnings / 0 errors** |
| 前端类型检查 | `npm run typecheck` | **exit 0** |
| 前端 Lint | `npm run lint` | **exit 0** |
| 前端测试 | `npm test` | **55/55 通过（7 test files，含 4 项三斜 `.cub` 新测试）** |
| 前端生产构建 | `npm run build` | **exit 0，主 chunk 475.78 kB / gzip 131.65 kB（无 >500 kB 告警）** |

### 12.4 学到的工程模式

1. **体素解析必须 fail-closed 禁止静默跳过**：一旦允许静默忽略非法 token，整个三维张量都会发生 1-element 错位而毫无报错，科学可视化中这类「静默错误」比显式报错危害更大。
2. **三线性上边界用 `i0 = Math.min(n - 2, Math.floor(f))` 替代 `n - 1.0001`**：既避免越界索引，又保证精确上表面 `t = 1.0` 零偏差采样。

### 12.5 下一阶段候选里程碑（v0.34.0 高杠杆项）

1. **`--screen` 多分子 `.sdf`（`$$$$` 分隔）自动拆分与可控并发扫描**：在 `molforge-server/src/cli.rs` 支持单个多记录 `.sdf` 展开为逐条记录筛选（`file#rec_idx`），并引入可控线程并发加速大分子库批筛。
2. **Electron E2E 自动化门禁实跑**：在桌面端实跑 `run-electron-e2e.mjs`，回归参数化表单、历史持久化与表面遥测 HUD。
3. **WebGPU 表面提取性能基准**：对 `>1.5M` 网格的 `stride=1` vs `stride=2` 耗时与显存建立确定性对比，指导默认阈值调优。

---

## 13. Sprint 10 记录（v0.33.0 → v0.34.0）

### 13.1 诊断（Sprint 起点问题清单）

1. **多分子 `.sdf` 仅读取首条记录**：科研中常见的 PubChem/ZINC/OPV 候选库常以单个 `$$$$` 分隔的多记录 `.sdf` 文件存在，`--screen` 此前直接调用 `open_by_extension` 仅解析首条记录，静默丢弃后续分子。
2. **批筛仅支持单线程顺序执行**：面对百/千级候选分子库与 `--script` Rhai 过滤时无法利用多核 CPU，同时又必须保证并发执行后 JSON/CSV 行序与单线程 100% 一致。

### 13.2 变更

1. **`molforge-core/crates/molforge-core/src/io.rs`**：新增零 panic 纯函数 `split_sdf_records`（兼容 LF/CRLF 并过滤末尾空白块）与 `parse_sdf_records`（逐条独立解析，单条坏记录不中断后续分子）。
2. **`molforge-core/crates/molforge-server/src/cli.rs` + `main.rs`**：新增 `expand_screen_work_items` 与 `screen_single_item`，对多记录 `.sdf` 自动展开为 `file#1`、`file#2`… 并在报告中暴露 `sdf_records_expanded` 与 `jobs`；新增 `--jobs <N>` / `-j <N>`（`1..=16`），采用零额外依赖的 `std::thread::scope` + `AtomicUsize` 无锁分片并在汇总阶段按原索引排序，确保并发输出顺序 100% 确定性；同步更新 `--help` 文案。
3. **核心与 CLI 端到端回归测试**：`security_malformed_inputs.rs` 新增 1 项多记录含坏条目 SDF 隔离测试（7 → 8），`cli_smoke_v021.rs` 新增 2 项端到端测试（9 → 11），覆盖多记录 `.sdf` 展开/坏记录隔离/`--strict` 以及 `--jobs 4` vs `--jobs 1` 确定性等价（Rust 全量测试 103 → 106）。
4. **版本与文档同步**：5 份清单 + 锁文件同步至 `0.34.0`（严格 `v0.x`），更新 `CHANGELOG.md`、`README.md`、`README_ZH.md`。

### 13.3 门禁实测数据（本地实跑）

| 门禁 | 命令 | 结果 |
| --- | --- | --- |
| P2 架构门禁 | `python scripts/ci/verify_architecture_gates.py` | **PASSED（0 violations）** |
| 版本同步检查 | `python scripts/ci/sync_versions.py --check` | **OK（5 清单 == 0.34.0）** |
| Rust 全量测试 | `cargo test --workspace --jobs 2` | **全绿（106/106 passed，含 3 项 SDF/并发新测试）** |
| Rust Clippy | `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings` | **0 warnings / 0 errors** |
| 前端类型检查 | `npm run typecheck` | **exit 0** |
| 前端 Lint | `npm run lint` | **exit 0** |
| 前端测试 | `npm test` | **55/55 通过（7 test files）** |
| 前端生产构建 | `npm run build` | **exit 0，主 chunk 475.78 kB / gzip 131.65 kB（无 >500 kB 告警）** |

### 13.4 学到的工程模式

1. **零依赖确定性并发模型**：使用 `std::thread::scope` + `AtomicUsize` 抢占索引，每个工作线程仅写本地 `Vec<(usize, Outcome)>` 并在 `join` 后按 `idx` 排序，既无锁竞争、零 `unwrap`/`expect`，又保证并发与单线程输出逐字节一致。
2. **多记录文件展开保持单记录向后兼容**：仅当 `split_sdf_records(&text).len() > 1` 时追加 `#1`/`#2` 后缀，单记录或畸形 `.sdf` 继续保留原文件名，避免破坏既有脚本与测试契约。

### 13.5 下一阶段候选里程碑（v0.35.0 高杠杆项）

1. **Electron E2E 自动化门禁实跑与覆盖深化**：实跑 `run-electron-e2e.mjs` 并在真机路径回归参数化表单、历史持久化与表面遥测 HUD。
2. **WebGPU 等值面 `stride=1` vs `stride=2` 确定性性能与显存基准**：为 `>1.5M` 网格的自适应步长阈值提供量化实测依据。
3. **`molforge-server` HTTP `/api/ai/eval` 与 MCP `molforge_eval` 批量分子脚本工作流强化**：补齐批量筛选摘要与多记录 SDF 导入支持。

---

## 14. Sprint 11 记录（v0.34.0 → v0.35.0）

### 14.1 诊断（Sprint 起点问题清单）

1. **Rhai Code Mode / MCP 缺少多记录 SDF 批筛宿主能力**：`v0.34.0` 已在 `molforge-core::io` 落地零 panic `split_sdf_records` 与 `--screen` 展开，但通过 MCP `molforge_eval` 或桌面端 Code Mode 控制台执行的 AI 脚本仍只能通过 `import_mol` 覆盖式导入单条分子，无法在不污染当前活动分子的前提下一次性筛选 `$$$$` 分隔的多分子 SDF 载荷。
2. **多行载荷表单未覆盖筛选类宿主函数**：`desktop/src/components/common/codeModeCatalog.ts` 的 `isMultilineParam` 仅识别 `import_*`，新增 `screen_sdf(text, max_records)` 需要同步渲染 `<textarea>` 以完整保留 `$$$$` 多行分隔结构。

### 14.2 变更

1. **`molforge-core/crates/molforge-server/src/eval_vm.rs`**：在单一事实源 `HOST_API_CATALOG` 中新增第 34 个只读宿主函数 `screen_sdf(text: string, max_records: int) -> map`（`category: "inspect"`、`mutates: false`）；在 Rhai 沙箱中注册零 panic 实现：将 `max_records` 钳制至 `1..=500`，调用 `split_sdf_records(text)` 并逐条 `parse_mol_v2000`，返回 `{ total_in_payload, processed, passed, failed, truncated, rows }`（包含分子式、保留 3 位小数的分子量、原子/键/环数与 `chemistry_valid`，坏记录独立隔离且不修改当前活动分子）；新增单测 `screen_sdf_screens_multi_record_payload_without_mutating_active_molecule`。
2. **全链路单一事实源同步（`33 → 34`）**：同步更新 `lib.rs`、`main.rs`（`--help`）、`mcp.rs`（`molforge_eval` 工具描述）、`cli_smoke_v021.rs`、`eval_mcp_security_v026.rs`（含 `every_catalogued_function_resolves_in_the_real_rhai_engine` 实机调用表）。
3. **桌面端参数表单适配 (`desktop/src/components/common/codeModeCatalog.ts` + `code_mode_console.test.tsx`)**：扩展 `isMultilineParam` 支持 `screen_sdf` 的 `text` 参数，并在前端单测中验证多行 `$$$$` 载荷的 Rhai 字面量转义与调用拼接。
4. **版本与文档同步**：5 份清单 + 锁文件同步至 `0.35.0`（严格 `v0.x`），更新 `CHANGELOG.md`、`README.md`、`README_ZH.md`。

### 14.3 门禁实测数据（本地实跑）

| 门禁 | 命令 | 结果 |
| --- | --- | --- |
| P2 架构门禁 | `python scripts/ci/verify_architecture_gates.py` | **PASSED（0 violations）** |
| 版本同步检查 | `python scripts/ci/sync_versions.py --check` | **OK（5 清单 == 0.35.0）** |
| Rust 全量测试 | `cargo test --workspace --jobs 2` | **全绿（107/107 passed，含 `screen_sdf` 混合/截断/不可变新测试）** |
| Rust Clippy | `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings` | **0 warnings / 0 errors** |
| 前端类型检查 | `npm run typecheck` | **exit 0** |
| 前端 Lint | `npm run lint` | **exit 0** |
| 前端测试 | `npm test` | **55/55 通过（7 test files）** |
| 前端生产构建 | `npm run build` | **exit 0，主 chunk 475.81 kB / gzip 131.67 kB（无 >500 kB 告警）** |

### 14.4 学到的工程模式

1. **宿主 API 扩展的「五点联动」清单**：在 `molforge-server` 中新增任何 Rhai 宿主函数时，必须同步更新 `HOST_API_CATALOG`、引擎注册块、`eval_mcp_security_v026.rs` 的实机调用表与计数断言、CLI/MCP 文案以及前端 `isMultilineParam`（若含多行化学文本载荷），依赖 `host_catalog_signature_is_reconstructed_from_params_and_return_type` 与 `every_catalogued_function_resolves_in_the_real_rhai_engine` 自动兜底零漂移。
2. **只读批筛与活动分子隔离**：批筛类宿主函数不借用 `shared_mol` 的可变引用，且默认通过 `max_records.clamp(1, 500)` 与 `split_sdf_records` 控制内存和输出规模，既保护画布状态又契合 MCP payload 上限。

### 14.5 下一阶段候选里程碑（v0.36.0 高杠杆项）

1. **Electron E2E 自动化门禁实跑与覆盖深化**：实跑 `run-electron-e2e.mjs` 并在真机路径回归 `screen_sdf` 多行表单、历史持久化与表面遥测 HUD。
2. **WebGPU 等值面 `stride=1` vs `stride=2` 确定性性能与显存基准**：为 `>1.5M` 网格的自适应步长阈值提供量化实测依据。
3. **Code Mode 内置一键 Recipe 扩充**：在 `CodeModeConsole` 新增多分子 SDF 批筛与量子化学批导出模板，直接联动第 34 个宿主函数 `screen_sdf`。

---

## 15. Sprint 12 记录（v0.35.0 → v0.36.0）

### 15.1 诊断（Sprint 起点问题清单）

1. **桌面端 Code Mode 标题硬编码漂移**：`CodeModeConsole.tsx` 标题栏仍硬编码为 `Code Mode (Rhai · 33 Host Fns)`，未与 `v0.35.0` 的第 34 个宿主函数及实时 `/api/ai/doctor` 目录同步，后续新增宿主函数还会继续漂移。
2. **缺少联动 `screen_sdf` 的一键内置模板**：`CODE_MODE_RECIPES` 仅覆盖审计、2D 去冲突与 Gaussian GJF 预览，缺少只读多记录 SDF 批筛示范模板与对应的后端 Rhai 实机一致性回归。
3. **WebGPU `stride=1` vs `stride=2` 缺少 64³ 三角形与显存缩减量化护栏**：`desktop/tests/webgpu_engine_bench.test.ts` 尚缺 `stride=2` 相对 `stride=1` 的三角形数与 `surfaceBufferBytes` 缩减倍率断言；同时 `code_mode_console.test.tsx` 存在未收敛的 `act(...)` stderr 告警。

### 15.2 变更

1. **`desktop/src/components/common/CodeModeConsole.tsx`**：将标题栏计数改为动态读取 `catalog ? catalog.length : 34`（消除硬编码漂移）；在 `CODE_MODE_RECIPES` 新增第 4 个只读模板 `Multi-SDF Screen`（将当前活动分子 `export_mol()` 与内置水分子 V2000 拼装为 `$$$$` 多记录载荷并调用 `screen_sdf(payload, 50)`，零副作用演示批筛）。
2. **`molforge-core/crates/molforge-server/src/eval_vm.rs`**：新增单测 `builtin_multi_sdf_recipe_runs_read_only_in_rhai_engine`，在真实 Rhai 引擎中直接运行桌面端内置 `Multi-SDF Screen` 模板脚本，断言 `total_in_payload == 2`、`passed == 2`、`failed == 0`、`rows[0].formula == "C6H6"`、`rows[1].formula == "H2O"` 且活动分子不变（Rust 全量测试 107 → 108）。
3. **`desktop/tests/code_mode_console.test.tsx` + `api_parity_contract.test.ts`**：新增动态宿主函数计数与 `Multi-SDF Screen` 模板切换测试，等待 mount 副作用收敛以消除 `act(...)` 警告，并同步契约注释为 `34-fn`（前端测试 55 → 57）。
4. **`desktop/tests/webgpu_engine_bench.test.ts`**：新增 `64³` 高斯球体 `stride=1` vs `stride=2` 量化基准，验证 `stride=2` 带来 `>= 3×` 三角形与 `surfaceBufferBytes` 缩减、球心漂移 `< 0.5·step` 与径向法向 `avg |dot| > 0.99`。
5. **版本与文档同步**：5 份清单 + 锁文件同步至 `0.36.0`（严格 `v0.x`），更新 `CHANGELOG.md`、`README.md`、`README_ZH.md`。

### 15.3 门禁实测数据（本地实跑）

| 门禁 | 命令 | 结果 |
| --- | --- | --- |
| P2 架构门禁 | `python scripts/ci/verify_architecture_gates.py` | **PASSED（0 violations）** |
| 版本同步检查 | `python scripts/ci/sync_versions.py --check` | **OK（5 清单 == 0.36.0）** |
| Rust 全量测试 | `cargo test --workspace --jobs 2` | **全绿（108/108 passed，含内置 Recipe 实机验证）** |
| Rust Clippy | `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings` | **0 warnings / 0 errors** |
| 前端类型检查 | `npm run typecheck` | **exit 0** |
| 前端 Lint | `npm run lint` | **exit 0** |
| 前端测试 | `npm test` | **57/57 通过（7 test files，0 act 警告）** |
| 前端生产构建 | `npm run build` | **exit 0，主 chunk 476.35 kB / gzip 131.87 kB（无 >500 kB 告警）** |

### 15.4 学到的工程模式

1. **UI 能力计数必须由后端目录实时驱动**：凡是存在单一事实源目录（`HOST_API_CATALOG` → `/api/ai/doctor`）的能力计数，前端标题与徽章应直接读取 `catalog.length` 并仅在断连时回退默认值，永久杜绝文档/界面数字滞后。
2. **前端内置脚本模板需在后端 VM 双向实跑**：将桌面端 `CODE_MODE_RECIPES` 的核心 Rhai 脚本纳入 Rust `eval_vm.rs` 单元测试，确保模板语法、V2000 格式与宿主函数签名任何变更都会在 CI 阶段立刻暴露。

### 15.5 下一阶段候选里程碑（v0.37.0 高杠杆项）

1. **Electron E2E 自动化门禁实跑与覆盖深化**：实跑 `run-electron-e2e.mjs` 并在真机路径回归 `Multi-SDF Screen` 模板、多行 `screen_sdf` 表单、历史持久化与表面遥测 HUD。
2. **OPV / DynaMol 产物校验器桌面端联动**：在桌面端 UI 直接调用 `molforge-server --verify-bundle` / 后端 HTTP 校验接口展示 `dynamol.run_bundle.v1` 完整性徽章。
3. **Code Mode 结果一键导出 JSON/CSV**：为 `CodeModeConsole` 输出面板增加导出按钮，让 `screen_sdf` 的筛选结果可直接下载为结构化文件。

---

## 16. Sprint 13 记录（v0.36.0 → v0.37.0）

- **日期**：2026-12-31
- **垂直切片目标**：为桌面端 Code Mode 输出面板落地结构化 **JSON 与严格 RFC-4180 CSV 一键导出**，打通 `screen_sdf` 多分子批筛结果直接下载分析的最后一公里。
- **执行方式**：豆包 CLI 本月付费额度耗尽（`paid_quota_exhausted`），按策略由编排总管通过本地代理桥接直接完成端到端实现与全量八重门禁验证。

### 16.1 核心改动

1. **纯函数表格识别与 RFC-4180 CSV 序列化（`desktop/src/components/common/codeModeCatalog.ts`）**
   - 新增 `escapeCsvCell`、`extractTabularRows` 与 `serializeOutputCsv`，零额外依赖支持两类表格载荷：`screen_sdf` 返回的 `{ rows: Record<string, unknown>[] }` 以及直接对象数组 `Record<string, unknown>[]`。
   - 按首次出现顺序确定性计算所有行的字段并集（优雅处理 `screen_sdf` 中成功行与失败行字段不一致的情况），对包含逗号、双引号、`\r`/`\n` 的值及嵌套对象/数组严格按 RFC-4180 双引号转义，并输出标准 `\r\n` 行尾；标量、空数组或非表格对象返回 `null`。
2. **输出面板导出工具条与共享下载封装（`desktop/src/components/common/CodeModeConsole.tsx`）**
   - 新增 `outputValue` 状态与 `useMemo(() => serializeOutputCsv(outputValue), [outputValue])`，在 `runScript` 与 `clearOutput` 中同步维护。
   - 抽取共享 `triggerBlobDownload` 辅助函数（统一供历史导出、`Export JSON` 与 `Export CSV` 复用并即时 `URL.revokeObjectURL` 防内存泄漏）。
   - 输出面板顶部新增紧凑工具条：任意非空输出提供 `Export JSON`（`molforge-code-mode-output.json`），表格型输出自动显示 `Export CSV`（`molforge-code-mode-output.csv`）。
3. **测试与文档同步（`desktop/tests/code_mode_console.test.tsx` + 5 处版本清单 + `CHANGELOG.md` / `README.md` / `README_ZH.md`）**
   - 新增 RFC-4180 CSV 边界单测与 `CodeModeConsole` 导出交互组件测试（覆盖 `screen_sdf` 双按钮展示与 Blob 下载、非表格输出隐藏 CSV 按钮，前端测试 57 → 59，零 `act(...)` 警告）。
   - 严格锁定 `v0.x`：`sync_versions.py 0.37.0` 同步五处版本清单及锁文件。

### 16.2 外环八重门禁验收结果

- `python scripts/ci/verify_architecture_gates.py`：PASSED（0 violations）
- `python scripts/ci/sync_versions.py --check`：OK（all 5 manifests == `0.37.0`，strict `v0.x` verified）
- `cargo test --workspace --jobs 2`：108/108 passed
- `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：0 warnings / 0 errors
- `desktop`: `npm run typecheck` 通过、`npm run lint` 0 errors/warnings、`npm test` 7/7 文件 59/59 通过（0 `act(...)` 警告）、`npm run build` 通过（主 chunk `477.97 kB` / gzip `132.34 kB`）

### 16.3 本轮经验沉淀

1. **RFC-4180 严格行尾与 Windows Excel 兼容性**：CSV 序列化必须使用 `\r\n` 行尾并在末行保留终止 `\r\n`，同时对混合 schema 行按首次出现顺序求字段并集，确保 `screen_sdf` 成功/失败混合结果无需二次清洗即可直接导入 Excel 或 pandas。
2. **jsdom 环境下的 `URL.createObjectURL` 桩测试规范**：jsdom 默认不定义 `URL.createObjectURL`/`URL.revokeObjectURL`，单测应使用带显式函数签名的 `vi.fn<...>` 临时替换并在 `finally` 还原，避免 `vi.spyOn` 报错或触发 `@typescript-eslint/no-unused-vars`。

### 16.4 下一阶段候选里程碑（v0.38.0 高杠杆项）

1. **Electron E2E 自动化门禁实跑与覆盖深化**：实跑 `run-electron-e2e.mjs` 并在真机路径回归 `Multi-SDF Screen`、JSON/CSV 输出导出与表面遥测 HUD。
2. **OPV / DynaMol 产物校验器桌面端联动**：在桌面端 UI 直接调用 `molforge-server --verify-bundle` / 后端 HTTP 校验接口展示 `dynamol.run_bundle.v1` 完整性徽章。
3. **Code Mode 输出筛选表预览与列排序**：在 `CodeModeConsole` 中为 `screen_sdf` 等表格型输出提供可切换的紧凑表格预览视图（Table / Raw JSON）。

---

## 17. Sprint 14 记录（v0.37.0 → v0.38.0）

- **日期**：2026-12-31
- **垂直切片目标**：为桌面端 Code Mode 表格型输出落地**默认内联表格预览、点击列头确定性排序与 `Table / JSON` 视图切换**，与 Sprint 11–13 的 `screen_sdf` 批筛模板及 JSON/CSV 导出形成完整端内分析闭环。
- **执行方式**：豆包 CLI 本月付费额度耗尽（`paid_quota_exhausted`），按降级策略由编排总管通过本地代理桥接完成端到端实现与全量八重门禁验证。

### 17.1 核心改动

1. **共享表格模型与纯函数确定性排序（`desktop/src/components/common/codeModeCatalog.ts`）**
   - 新增 `extractTableModel`、`sortTableRows` 与 `formatTableCell`，并将 `serializeOutputCsv` 重构为复用 `extractTableModel`，消除字段并集逻辑重复。
   - `sortTableRows` 不修改原数组，支持数值、布尔与不区分大小写自然字符串排序，以原始索引作为平局决胜键，并强制将缺失值（`null`/`undefined`）在升序与降序下均沉底。
2. **Code Mode 内联表格预览与视图切换（`desktop/src/components/common/CodeModeConsole.tsx`）**
   - 新增 `outputViewMode`（`"table" | "json"`）与 `sortState` 状态；当 `evalCodeMode` 返回表格型结果（`screen_sdf` `{ rows: [...] }` 或对象数组）时默认进入 `Table (N)` 预览视图并重置排序状态，非表格输出自动隐藏切换条并直显原始 JSON。
   - 输出表格支持点击任意列头切换升序/降序（带 `aria-sort` 语义属性与 `↑`/`↓` 视觉指示），对 `ok` 布尔状态列提供祖母绿/玫红语义高亮，并与 `Export JSON` / `Export CSV` 工具条自然整合。
3. **测试与文档同步（`desktop/tests/code_mode_console.test.tsx` + 5 处版本清单 + `CHANGELOG.md` / `README.md` / `README_ZH.md`）**
   - 新增 `extractTableModel` / `sortTableRows` / `formatTableCell` 边界单测及 `CodeModeConsole` 表格渲染、列头排序与 `Table / JSON` 切换组件测试（前端测试 59 → 61，零 `act(...)` 警告）。
   - 严格锁定 `v0.x`：`sync_versions.py 0.38.0` 同步五处版本清单及锁文件。

### 17.2 外环八重门禁验收结果

- `python scripts/ci/verify_architecture_gates.py`：PASSED（0 violations）
- `python scripts/ci/sync_versions.py --check`：OK（all 5 manifests == `0.38.0`，strict `v0.x` verified）
- `cargo test --workspace --jobs 2`：108/108 passed
- `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：0 warnings / 0 errors
- `desktop`: `npm run typecheck` 通过、`npm run lint` 0 errors/warnings、`npm test` 7/7 文件 61/61 通过（0 `act(...)` 警告）、`npm run build` 通过（主 chunk `481.33 kB` / gzip `133.32 kB`）

### 17.3 本轮经验沉淀

1. **表格预览与 CSV 导出共享单一事实源**：将列并集提取收敛到 `extractTableModel` 后，前端内联表格与导出的 RFC-4180 CSV 列顺序天然 100% 一致，避免两套代码漂移。
2. **缺失值沉底对混合批筛表至关重要**：`screen_sdf` 同时包含成功分子（带 `mw`/`formula`）与解析失败行（仅带 `error`），排序时让 `null`/`undefined` 在升序与降序下均固定排在末尾，可防止错误行抢占升序榜单顶部。

### 17.4 下一阶段候选里程碑（v0.39.0 高杠杆项）

1. **OPV / DynaMol 产物校验器桌面端联动**：在桌面端 UI 直接调用 `molforge-server --verify-bundle` / 后端 HTTP 校验接口展示 `dynamol.run_bundle.v1` 完整性徽章。
2. **Electron E2E 自动化门禁实跑与覆盖深化**：实跑 `run-electron-e2e.mjs` 并在真机路径回归 `Multi-SDF Screen` 表格排序、JSON/CSV 输出导出与表面遥测 HUD。
3. **Code Mode 表格行筛选与快速检索**：在 `Table` 视图顶部增加轻量关键字过滤与 `Passed Only` 切换，方便从百条级 `screen_sdf` 结果中即时定位目标分子。

---

## 18. Sprint 15 记录（v0.38.0 → v0.39.0）

- **日期**：2026-12-31
- **垂直切片目标**：为桌面端 Code Mode 内联表格视图落地**实时关键字行过滤、`Passed Only` 快捷筛选与筛选/排序后切片 CSV 导出**，补齐百条级 `screen_sdf` 批筛结果的端内定位、二次筛除与精简导出闭环。
- **执行方式**：豆包 CLI 本月付费额度耗尽（`paid_quota_exhausted`），按降级策略由编排总管通过本地代理桥接完成端到端实现与全量八重门禁验证。

### 18.1 核心改动

1. **表格筛选与切片 CSV 序列化纯函数（`desktop/src/components/common/codeModeCatalog.ts`）**
   - 新增 `filterTableRows(rows, query, passedOnly)`：不修改原数组，支持不区分大小写的全列非空单元格子串检索，并可叠加 `row.ok === true` 过滤。
   - 新增 `serializeTableCsv(columns, rows)`：直接将给定列头与行切片序列化为 RFC-4180 CRLF CSV，`serializeOutputCsv` 改为委托该函数，确保全量与切片导出共用同一转义与格式逻辑。
2. **Code Mode 表格过滤条与切片导出联动（`desktop/src/components/common/CodeModeConsole.tsx`）**
   - 新增 `tableFilterText` 与 `tablePassedOnly` 状态；检测到结果包含 `ok` 列时自动显示 `Passed Only` 切换按钮，并在有激活筛选条件时显示 `Reset` 按钮与 `Table (filtered/total)` 计数标签；筛选无命中时渲染 `No matching rows.` 空态提示。
   - 重构排序与 CSV 导出管线：`filteredTableRows → sortedTableRows → serializeTableCsv(outputTable.columns, sortedTableRows)`，使 `Export CSV` 自动导出当前所见即所得的筛选并排序结果切片；重新运行脚本或清空输出时自动重置筛选条件。
3. **测试与文档同步（`desktop/tests/code_mode_console.test.tsx` + 5 处版本清单 + `CHANGELOG.md` / `README.md` / `README_ZH.md`）**
   - 新增 `filterTableRows` / `serializeTableCsv` 纯函数单测及 `CodeModeConsole` 筛选、排序、切片 CSV `Blob` 内容校验与重置交互测试（前端测试 61 → 63，零 `act(...)` 警告）。
   - 严格锁定 `v0.x`：`sync_versions.py 0.39.0` 同步五处版本清单及锁文件。

### 18.2 外环八重门禁验收结果

- `python scripts/ci/verify_architecture_gates.py`：PASSED（0 violations）
- `python scripts/ci/sync_versions.py --check`：OK（all 5 manifests == `0.39.0`，strict `v0.x` verified）
- `cargo test --workspace --jobs 2`：108/108 passed
- `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：0 warnings / 0 errors
- `desktop`: `npm run typecheck` 通过、`npm run lint` 0 errors/warnings、`npm test` 7/7 文件 63/63 通过（0 `act(...)` 警告）、`npm run build` 通过（主 chunk `482.99 kB` / gzip `133.69 kB`）

### 18.3 本轮经验沉淀

1. **所见即所得的切片导出管线**：将 `Export CSV` 直接绑定到 `sortedTableRows`（经过 `filterTableRows → sortTableRows`）而非原始 `result`，科研用户勾选 `Passed Only` 并按 `mw` 排序后即可一键导出干净的达标候选子表。
2. **jsdom 环境读取 `Blob` 内容优先使用 `FileReader`**：在 jsdom + Node 混合测试环境中，Node 原生 `new Response(jsdomBlob).text()` 会把 jsdom `Blob` 退化为 `"[object Blob]"`，改用 `FileReader.readAsText(blob)` 可稳定校验真实导出的 CRLF CSV 文本。

### 18.4 下一阶段候选里程碑（v0.40.0 高杠杆项）

1. **OPV / DynaMol 产物校验器桌面端联动**：在桌面端 UI 直接调用 `molforge-server --verify-bundle` / 后端 HTTP 校验接口展示 `dynamol.run_bundle.v1` 完整性徽章。
2. **Electron E2E 自动化门禁实跑与覆盖深化**：实跑 `run-electron-e2e.mjs` 并在真机路径回归 `Multi-SDF Screen` 表格筛选/排序、切片 CSV 导出与表面遥测 HUD。
3. **Code Mode `screen_sdf` 表格点击行即刻加载至画布**：在 `Table` 视图中为达标分子行增加一键 `Load` 操作，将批筛命中结构直接送入 3D 视口审阅。

---

## 19. Sprint 16 记录（v0.39.0 → v0.40.0）

- **日期**：2026-12-31
- **垂直切片目标**：打通桌面端 **OPV / DynaMol `dynamol.run_bundle.v1` 独立 SHA-256 产物校验器**（无需重新导出即可校验已有本地/HPC 目录），并补齐 `POST /api/opv/verify-bundle` 实机 HTTP 鉴权/防篡改集成测试与前端组件测试。
- **执行方式**：编排总管体检定标并派发本机 **`codex-cli`（`gpt-5.6-luna`）** 完成前后端垂直切片编码与测试文件编写；随后由编排总管独立执行全量八重门禁验证、版本同步与文档归档。

### 19.1 核心改动

1. **桌面端独立溯源包核验与完整性徽章（`desktop/src/components/editor/OpvPipelineModal.tsx`）**
   - `handleVerifyBundle` 增加 `.trim()` 与空路径校验拦截（空目录直接提示中文错误且不发起无效网络请求）。
   - 在 Tab 3（`导出 & 移交`）操作条新增独立 **「核验已有溯源包」** 按钮（`aria-label="Verify existing bundle"`），直接校验 `mdOutDir` 指向的既有目录。
   - 将 `{bundleVerify && (...)}` 完整性卡片从 `{mdBundleRes && (...)}` 中抽离为独立展示块，无论新导出后复核还是直接核验已有目录，均清晰呈现通过/异常状态、核验目录、`schema_versions` 徽章以及失败时的逐文件篡改/缺失/非法路径诊断。
2. **实机 HTTP 鉴权与防篡改集成测试（`molforge-core/crates/molforge-server/tests/eval_mcp_security_v026.rs`）**
   - 新增 `http_opv_verify_bundle_requires_auth_and_detects_tampering`：拉起真实 `molforge-server` HTTP 服务，实测未鉴权返回 `401`、缺参或相对路径穿越（`../escape`）返回 `400`、真实导出的 `dynamol.run_bundle.v1` 返回 `200` 且 `report.ok == true`、篡改 `frame.gro` 1 字节后检出 `report.ok == false` 且 `mismatches >= 1`（Rust 全量测试 108 → 109）。
3. **前端组件测试与文档同步（`desktop/tests/opv_bundle_verify.test.tsx` + 5 处版本清单 + `CHANGELOG.md` / `README.md` / `README_ZH.md`）**
   - 新增 `opv_bundle_verify.test.tsx` 3 项组件测试覆盖空路径拦截、带空白路径裁剪与独立通过徽章渲染、以及篡改/缺失逐文件诊断（前端全量测试 63 → 66，零 `act(...)` 警告）。
   - 严格锁定 `v0.x`：`sync_versions.py 0.40.0` 同步五处版本清单及锁文件。

### 19.2 外环八重门禁验收结果

- `python scripts/ci/verify_architecture_gates.py`：PASSED（0 violations）
- `python scripts/ci/sync_versions.py --check`：OK（all 5 manifests == `0.40.0`，strict `v0.x` verified）
- `cargo test --workspace --jobs 2`：109/109 passed（含新增 `http_opv_verify_bundle_requires_auth_and_detects_tampering`）
- `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：0 warnings / 0 errors
- `desktop`: `npm run typecheck` 通过、`npm run lint` 0 errors/warnings、`npm test` 8/8 文件 66/66 通过（0 `act(...)` 警告）、`npm run build` 通过（主 chunk `483.68 kB` / gzip `133.82 kB`）

### 19.3 本轮经验沉淀

1. **避免把独立读取型能力藏在写操作结果条件块内**：此前 `核验 SHA-256 溯源包` 与结果徽章仅在 `mdBundleRes` 存在时渲染，导致用户无法在不覆盖原目录的前提下核验历史/HPC 产物包；将只读核验入口与结果面板提升至平级后，真正形成「导出—落盘—跨会话复核」闭环。
2. **契约 mock 测试不能替代实机 HTTP 鉴权与路径安全测试**：为 `POST /api/opv/verify-bundle` 补齐真实端口的 `401 / 400 / 200 ok / 200 tamper` 端到端测试后，从核心哈希校验到 HTTP 路由鉴权实现了全层零盲区。

### 19.4 下一阶段候选里程碑（v0.41.0 高杠杆项）

1. **Electron E2E 自动化门禁实跑与覆盖深化**：实跑 `run-electron-e2e.mjs` 并在真机路径回归 OPV 独立溯源包核验、Code Mode 表格筛选/排序与切片 CSV 导出。
2. **Code Mode `screen_sdf` 表格行按索引按需回载至 3D 画布**：通过轻量索引重解析（不把完整 MOL 块塞入全量表格响应，避免撑爆 Rhai/MCP 预算）实现批筛命中分子一键送入视口审阅。
3. **Code Mode 脚本历史导入/导出与内置模板扩展**：新增 OPV 关键描述符/拓扑自检模板，并补齐历史包跨版本 schema 兼容性单测。

---

## 20. Sprint 17 记录（v0.40.0 → v0.41.0）

- **日期**：2026-12-31
- **垂直切片目标**：新增第 35 个 Rhai 宿主函数 `load_sdf_record(text, index) -> bool`，并在桌面端 Code Mode `screen_sdf` 内联表格视图落地达标行一键 **`Load`** 回载至 3D 画布能力（不向 `screen_sdf` 响应塞入完整 MOL 块，避免撑爆 MCP 输出预算与 CSV 体积）。
- **执行方式**：编排总管体检定标并派发本机 **`codex-cli`（`gpt-5.6-luna`）** 端到端实现 Rust 宿主 API、全链路 `34 → 35` 契约同步、桌面端纯函数与 UI 交互及单测；随后由编排总管独立完成版本同步、文档校准与全量八重门禁验证。

### 20.1 核心改动

1. **第 35 个 Rhai 宿主 API `load_sdf_record(text, index) -> bool`（`molforge-core/crates/molforge-server/src/eval_vm.rs`）**
   - 在单一事实源 `HOST_API_CATALOG` 中注册 `load_sdf_record`（`category: "build"`、`mutates: true`）；零 panic 实现先校验 `index >= 1` 并通过 `split_sdf_records` 切片，对目标记录调用 `parse_mol_v2000`，合法时替换当前活动分子并返回 `true`，越界或损坏记录 fail-closed 返回 `false` 且不修改活动分子。
   - 新增单测 `load_sdf_record_loads_valid_record_and_rejects_bad_or_oob_without_mutating`；同步对齐 `lib.rs`、`main.rs`（`--help`）、`mcp.rs`（`molforge_eval` 描述）、`cli_smoke_v021.rs` 与 `eval_mcp_security_v026.rs`（含 `every_catalogued_function_resolves_in_the_real_rhai_engine`，Rust 全量测试 109 → 110）。
2. **桌面端批筛表一键回载至 3D 画布（`desktop/src/components/common/codeModeCatalog.ts` + `CodeModeConsole.tsx` + `api.ts`）**
   - 扩展 `isMultilineParam` 支持 `load_sdf_record.text`，新增纯函数 `buildLoadSdfRecordScript(script, recordIndex)` 将尾部 `screen_sdf(payloadExpr, maxExpr)` 确定性改写为 `load_sdf_record(payloadExpr, recordIndex)`。
   - `CodeModeConsole` 记录 `lastRunScript`，在 `screen_sdf` 表格视图自动渲染 `Action` 列并对所有 `ok: true` 命中行提供 `Load` 按钮，点击后调用 `molApi.evalCodeMode` 载入目标分子、触发 `onDocumentMutated` 并更新顶部摘要，同时保留当前批筛表便于连续审阅多个命中分子。
3. **前端测试与文档同步（`desktop/tests/code_mode_console.test.tsx` + 5 处版本清单 + `CHANGELOG.md` / `README.md` / `README_ZH.md`）**
   - 补齐 `buildLoadSdfRecordScript`、`isMultilineParam("load_sdf_record", "text")` 及 `CodeModeConsole` 点击 `Load` 回载组件测试（前端全量测试 66 → 67，零 `act(...)` 警告）。
   - 严格锁定 `v0.x`：`sync_versions.py 0.41.0` 同步五处版本清单及锁文件。

### 20.2 外环八重门禁验收结果

- `python scripts/ci/verify_architecture_gates.py`：PASSED（0 violations）
- `python scripts/ci/sync_versions.py --check`：OK（all 5 manifests == `0.41.0`，strict `v0.x` verified）
- `cargo test --workspace --jobs 2`：110/110 passed（35 函数目录全量实机解析通过）
- `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：0 warnings / 0 errors
- `desktop`: `npm run typecheck` 通过、`npm run lint` 0 errors/warnings、`npm test` 8/8 文件 67/67 通过（0 `act(...)` 警告）、`npm run build` 通过（主 chunk `485.00 kB` / gzip `134.31 kB`）

### 20.3 本轮经验沉淀

1. **按索引按需回载兼顾吞吐与交互**：把「批量摘要筛选（`screen_sdf`）」与「按索引加载单条结构（`load_sdf_record`）」拆为正交宿主原语后，百条级批筛结果既不会撑爆 MCP 输出预算或污染 CSV 列，又能在桌面端实现点击行即刻送入 3D 画布审阅。
2. **加载动作不覆写批筛表状态**：点击行 `Load` 仅更新画布与顶部摘要而不清空当前 `outputValue` / 筛选排序状态，科研人员可在过滤后的候选列表中依次浏览多条命中结构。

### 20.4 下一阶段候选里程碑（v0.42.0 高杠杆项）

1. **主前端 chunk 体积治理（`485.00 kB` 逼近 `500 kB` 红线）**：在 `desktop/vite.config.ts` 或路由/弹窗层对重型面板（如 `OpvPipelineModal`、`AnalysisView`、`CodeModeConsole`）做按需 `React.lazy` 拆包，将主 chunk 从 `485 kB` 降至 `<380 kB`，为后续特性留出长期安全余量。
2. **Electron E2E 自动化门禁实跑与覆盖深化**：实跑 `run-electron-e2e.mjs`，在真机路径回归 OPV 独立溯源包核验与 Code Mode `Multi-SDF Screen` 表格 `Load` / 筛选 / 切片 CSV 导出。
3. **Code Mode OPV 内置脚本模板与历史包兼容性扩展**：新增 OPV 描述符/拓扑自检模板并补齐历史包跨版本 schema 兼容性单测。

---

## 21. Sprint 18 记录（v0.41.0 → v0.42.0，2026-12-31）

### 21.1 客观体检与垂直切片选型
- **诊断发现**：在 `v0.41.0` 基线中，桌面端 Vite 生产构建主入口 `dist/assets/index-*.js` 已增至 **`485.00 kB`（gzip `134.31 kB`）**，逼近 Vite `500 kB` 体积警告阈值。静态检查 `desktop/src/App.tsx` 与 `desktop/src/views/EditorView.tsx` 确认：8 个顶层路由视图以及 6 个重型条件弹窗/浮层（含仅在 AI Copilot 打开时才使用的 `katex` 渲染依赖）全部采用静态顶层 `import`，导致 Electron 冷启动首屏一次性解析全量视图与弹窗代码。
- **切片拍板（由 `codex-cli` 执行代码实现，主控总管独立验收全部 8 项门禁）**：实施 **桌面端前端路由与重型弹窗代码拆分（Code Splitting & Lazy Loading）**，在不改动 Rust 后端与既有 UI 交互的前提下，将主入口包压缩至远低于 `350 kB`。

### 21.2 核心交付
1. **顶层路由懒加载 (`desktop/src/App.tsx`)**：将 `OverviewView`、`LibraryView`、`EditorView`、`AnalysisView`、`HubView`、`JobsView`、`ReportsView`、`SettingsView` 全部改为 `React.lazy` 动态加载，并新增主题适配的无障碍 `<RouteLoading />` `Suspense` 占位组件。
2. **重型条件弹窗按需挂载 (`desktop/src/views/EditorView.tsx`)**：将 `OpvPipelineModal`、`PolymerStudioModal`、`CalculationSetupModal`、`OrbitalLadderModal`、`CoordinatesTableModal`、`AiCopilotLayer` 改为 `React.lazy` 且仅在 `open`/`isOpen` 为真时通过 `<Suspense fallback={null}>` 挂载，`katex` 彻底脱离首屏依赖。
3. **回归单测 (`desktop/tests/lazy_routes.test.tsx`)**：新增异步路由切换测试（`overview → analysis → settings`）并断言零 `act(...)` 警告。

### 21.3 门禁与实测指标（8/8 全绿）
- `python scripts/ci/sync_versions.py --check`：5 处清单与 lockfile 严格同步至 `0.42.0`（Strict `v0.x`）。
- `python scripts/ci/verify_architecture_gates.py`：PASSED（0 violations，生产源码零 `.unwrap()`/`.expect()`/`panic!`）。
- `cargo test --workspace --jobs 2`：**110/110 passed**。
- `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：**0 warnings / 0 errors**。
- `desktop`: `npm run typecheck` 通过、`npm run lint` 0 问题、`npm test` **9/9 文件 68/68 通过**（0 `act(...)` 警告）、`npm run build` 1.53s 零警告：
  - 主入口 `dist/assets/index-*.js`：**`485.00 kB → 76.50 kB`（`-84.2%`）**；gzip：**`134.31 kB → 23.35 kB`（`-82.6%`）**。
  - 共拆出 14 个独立异步 chunk（`EditorView` 163.54 kB、`OpvPipelineModal` 59.24 kB、`AnalysisView` 41.79 kB、`AiCopilotLayer` 34.45 kB + 懒加载 `katex` 261.81 kB 等）。

### 21.4 Sprint 19（v0.43.0）优先候选
1. **Code Mode 表格导出 JSONL / SDF 命中子集导出**：在 `screen_sdf` 过滤/排序表格视图旁补充「导出命中记录为多记录 `.sdf`」或 `.jsonl` 能力，打通筛选 → 导出 → 下游 OPV/MD 管线闭环。
2. **OPV Pipeline / DynaMol 跨版本历史溯源包兼容性单测与 Code Mode OPV 内置脚本模板**：补齐 `dynamol.run_bundle.v1` 历史字段兼容测试与一键 OPV 描述符/拓扑自检脚本模板。
3. **EditorView 2D/3D 子模块按需拆分**：进一步评估将 `EditorView`（`163.54 kB`）内重量级子面板或 WebGPU 管线按需拆分的收益。

---

## 22. Sprint 19 记录（v0.42.0 → v0.43.0，2026-12-31）

### 22.1 客观体检与垂直切片选型
- **诊断发现**：Sprint 18 完成桌面端代码拆分后，主入口已降至 `76.50 kB`。巡检任务队列发现本机 `codex-cli` 当日额度暂至 11:53 冷却且豆包 CLI 本月额度已尽，因此本轮由编排总管直接执行聚焦高收益切片：在 Code Mode 控制台（`CodeModeConsole.tsx` / `codeModeCatalog.ts`）中，表格视图仅支持整表 JSON 与切片 CSV 导出，缺少面向 Python / pandas / OPV 下游管线的标准 NDJSON / JSONL 流式切片导出，且内置脚本模板尚无一键 OPV 拓扑与自旋态自检模板。
- **切片拍板**：实现 **Code Mode 过滤/排序切片 JSONL（NDJSON）导出 + `OPV Topology Audit` 内置模板**，并补齐纯函数与组件级回归单测。

### 22.2 核心交付
1. **NDJSON 序列化纯函数 (`desktop/src/components/common/codeModeCatalog.ts`)**：新增 `serializeTableJsonl(rows)`（空切片返回 `""`，逐行 `JSON.stringify` + `\n`）与 `serializeOutputJsonl(value)`（复用 `extractTabularRows`，非表格返回 `null`）。
2. **`Export JSONL` 与 `OPV Topology Audit` 模板 (`desktop/src/components/common/CodeModeConsole.tsx`)**：新增第 5 套内置脚本 `OPV Topology Audit`（聚合 `mol_name`、`formula`、`molecular_weight`、`atom_count`、`bond_count`、`ring_count`、`spin_state`、`lint`）；操作条新增 `Export JSONL` 按钮（`application/x-ndjson;charset=utf-8`，自动导出当前筛选排序后的 `sortedTableRows`，非表格输出自动隐藏）。
3. **回归单测 (`desktop/tests/code_mode_console.test.tsx`)**：新增 2 项测试覆盖 `serializeTableJsonl`/`serializeOutputJsonl` 边界、`OPV Topology Audit` 载入及 `Passed Only` + 排序后导出 `.jsonl` Blob 逐行内容断言（零 `act(...)` 警告）。

### 22.3 门禁与实测指标（8/8 全绿）
- `python scripts/ci/sync_versions.py --check`：5 处清单与 lockfile 严格同步至 `0.43.0`（Strict `v0.x`）。
- `python scripts/ci/verify_architecture_gates.py`：PASSED（0 violations，生产源码零 `.unwrap()`/`.expect()`/`panic!`）。
- `cargo test --workspace --jobs 2`：**110/110 passed**。
- `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：**0 warnings / 0 errors**。
- `desktop`: `npm run typecheck` 通过、`npm run lint` 0 问题、`npm test` **9/9 文件 70/70 通过**（0 `act(...)` 警告）、`npm run build` 4.06s 零警告（主入口 `index-*.js` 保持 **`76.50 kB` / gzip `23.34 kB`**）。

### 22.4 Sprint 20（v0.44.0）优先候选
1. **Rhai Code Mode 第 36 个宿主函数 `export_sdf_subset(text, indices) -> string`**：在纯 Rust 沙箱中按 1-based 命中索引列表安全抽取多记录 `.sdf` 子集，并在桌面端 `CodeModeConsole` 补齐一键 `Export SDF` 闭环。
2. **OPV / DynaMol 历史溯源包跨版本 schema 兼容性单测**：在 Rust 集成测试中覆盖 `dynamol.run_bundle.v1` 旧版可选字段缺省与扩展字段向后兼容回归。
3. **EditorView 重量级 2D/3D 面板进一步按需拆分**：评估将 `EditorView`（`163.54 kB`）内 2D/3D 独立子模块拆分的体积收益。

---

## 23. Sprint 20 记录（v0.43.0 → v0.44.0，2026-12-31）

### 23.1 客观体检与垂直切片选型
- **诊断发现**：Sprint 17–19 已打通 `screen_sdf` 批筛表、一键单分子 `Load` 与筛选切片 CSV / JSONL 导出，但用户在完成 50+ 分子批筛、关键字过滤与按分子量/性质排序后，仍无法将「过滤并排序后的命中分子子集」直接导出为单个多记录 `.sdf` 文件交由下游 OPV / 分子对接 / GROMACS 管线继续处理。本轮 `codex-cli` 仍处于冷却期，由编排总管直接完成全栈 Rust + TypeScript 垂直切片并独立复核全部 8 项门禁。
- **切片拍板**：实现 **第 36 个 Rhai 宿主函数 `export_sdf_subset(text, indices_csv) -> string` + 桌面端 Code Mode 一键 `Export SDF` 闭环**。

### 23.2 核心交付
1. **Rust 沙箱第 36 个宿主 API (`molforge-core/crates/molforge-server/src/eval_vm.rs`)**：新增 `export_sdf_subset(text: string, indices_csv: string) -> string`（`category: "export"`、`mutates: false`），复用 `split_sdf_records` 按 1-based 索引保序去重抽取多记录 `$$$$` 子集，安全忽略非法/0/越界索引，单次上限 500 条防内存膨胀；同步更新 `lib.rs`、`main.rs`、`mcp.rs`、`cli_smoke_v021.rs`、`eval_mcp_security_v026.rs` 契约至 `36`，新增 `export_sdf_subset_preserves_order_deduplicates_and_ignores_invalid_indices` 单元测试。
2. **桌面端批筛子集导出闭环 (`desktop/src/components/common/codeModeCatalog.ts` + `CodeModeConsole.tsx`)**：新增 `buildExportSdfSubsetScript(script, recordIndices)` 与 `isMultilineParam("export_sdf_subset", "text")`；在 `CodeModeConsole` 操作条按条件渲染 **`Export SDF`** 按钮，后台调用 `export_sdf_subset` 按当前筛选/排序顺序导出 `molforge-screened-hits.sdf`（`chemical/x-mdl-sdfile;charset=utf-8`）且保留当前批筛表。
3. **回归单测 (`desktop/tests/code_mode_console.test.tsx`)**：新增 2 项测试覆盖脚本改写边界（保序、去重、非法索引过滤）及排序后点击 `Export SDF` 断言调用参数、`.sdf` Blob 内容与表格保留。

### 23.3 门禁与实测指标（8/8 全绿）
- `python scripts/ci/sync_versions.py --check`：5 处清单与 lockfile 严格同步至 `0.44.0`（Strict `v0.x`）。
- `python scripts/ci/verify_architecture_gates.py`：PASSED（0 violations，生产源码零 `.unwrap()`/`.expect()`/`panic!`）。
- `cargo test --workspace --jobs 2`：**111/111 passed**（110 → 111）。
- `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：**0 warnings / 0 errors**。
- `desktop`: `npm run typecheck` 通过、`npm run lint` 0 问题、`npm test` **9/9 文件 72/72 通过**（70 → 72，0 `act(...)` 警告）、`npm run build` 3.69s 零警告（主入口 `index-*.js` 保持 **`76.50 kB` / gzip `23.34 kB`**）。

### 23.4 Sprint 21（v0.45.0）优先候选
1. **OPV / DynaMol 历史溯源包跨版本 schema 兼容性单测**：在 Rust 集成测试中覆盖 `dynamol.run_bundle.v1` 旧版可选字段缺省、未知扩展字段向后兼容及损坏 JSON fail-closed 回归。
2. **EditorView 子模块进一步按需拆分**：评估将 `EditorView`（`163.54 kB`）内 2D/3D 重量级子面板或 WebGPU 管线按需拆分的冷启动收益。
3. **Code Mode 参数表单示例校验与多行文本快捷上传（`.sdf` / `.xyz` / `.mol`）**：在 `screen_sdf` / `import_*` 参数表单旁支持直接拖入或选择本地文件填充多行载荷。

---

## 24. Sprint 21 记录（v0.44.0 → v0.45.0，2026-12-31）

### 24.1 体检诊断与里程碑选型
- **核心短板**：静态审计 `molforge-core/crates/molforge-core/src/opv_ecosystem.rs` 的离线溯源包核验器 `verify_dynamol_run_bundle` 时，发现三处真实的 fail-closed 完整性缺口：
  1. **零制品绕过漏洞**：当恶意或截断清单移除 `bundle.json` 的 `sha256_chain` 且将 `provenance.json` 的 `artifacts` 置为空数组 `[]` 时，`expected` 为空，原逻辑仅判断 `mismatches == 0 && missing_files == 0 && errors.is_empty()`，导致 `checked_files == 0` 仍误判 `ok: true`。
  2. **非法/空摘要静默跳过**：`provenance.json` 中若存在非数组 `artifacts`、缺失 `path`、缺失或空 `sha256`，或非 64 位十六进制 SHA-256 摘要，原循环直接 `continue` 跳过或未校验格式，未触发 fail-closed 报错。
  3. **跨版本 schema 兼容回归覆盖不足**：缺少历史极简包（无可选 `qc_couplings` / `sha256_chain`、使用旧字段 `mdp_file`）与前向扩展未知字段的兼容性矩阵测试。
- **执行策略**：编排总管直接完成垂直切片加固与 7 场景矩阵回归测试，串行通过全部 8 项外层晋级门禁。

### 24.2 核心改动
1. **`verify_dynamol_run_bundle` Fail-Closed 核验加固（`molforge-core/crates/molforge-core/src/opv_ecosystem.rs`）**：
   - 新增零 panic 辅助函数 `is_valid_sha256_hex(hash: &str) -> bool`（严格校验 64 字符 ASCII 十六进制）；在 `record_expected` 中对畸形/截断 SHA-256 直接记入 `errors` 与 `"unreadable"` 检查项。
   - 严格校验 `provenance.json` 的 `artifacts` 类型（非数组报错）及每条制品的 `path` / `sha256` 有效性（缺失或空值不再静默跳过）。
   - 当 `expected.is_empty()` 时追加 `"bundle declares no verifiable artifact SHA-256 digests"` 诊断，并将 `report.ok` 门控收紧为 `report.checked_files > 0 && report.mismatches == 0 && report.missing_files == 0 && report.errors.is_empty()`。
2. **跨版本 Schema 兼容与 Fail-Closed 矩阵回归测试（`molforge-core/crates/molforge-core/tests/opv_ecosystem_e2e.rs`）**：
   - 新增 `verify_dynamol_run_bundle_cross_version_schema_and_fail_closed_matrix`，覆盖：(1) 历史极简包（省略可选 `qc_couplings` / `sha256_chain`、兼容 `mdp_file` 别名）与三清单前向扩展未知字段；(2) 空制品绕过拦截；(3) 非法/截断与空 `sha256` 拦截；(4) 不支持的未来 `v2` schema（`dynamol.run_bundle.v2` / `molforge.provenance.v2`）拦截；(5) 损坏 `outputs/molnova_scene.json` 拦截；(6) `bundle.json` 与 `provenance.json` 跨清单摘要冲突拦截。
3. **版本同步与文档更新**：全仓 5 处清单及 lockfile 同步至 `0.45.0`（严格 `v0.x`），同步 `README.md`、`README_ZH.md`、`CHANGELOG.md`。

### 24.3 8 项外层晋级门禁实测结果
- `python scripts/ci/verify_architecture_gates.py`：PASSED（0 violations，生产源码零 `.unwrap()`/`.expect()`/`panic!`）
- `python scripts/ci/sync_versions.py --check`：PASSED（5 manifests == `0.45.0`，strict `v0.x` verified）
- `cargo test --workspace --jobs 2`：**112/112 passed**（`opv_ecosystem_e2e`: 3 → 4）
- `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：0 warnings / 0 errors
- `desktop`: `npm run typecheck` 通过、`npm run lint` 通过、`npm test` **9/9 文件 72/72 passed**（0 `act(...)` 警告）、`npm run build` 通过（`3.78s`，主入口 `dist/assets/index-*.js` 保持 **`76.50 kB`** / gzip `23.34 kB`）

### 24.4 下轮候选（Sprint 22 / v0.46.0）
1. **Code Mode 参数表单多行载荷本地文件加载（`.sdf` / `.xyz` / `.mol`）**：在 `CodeModeConsole.tsx` 参数表单中为 `screen_sdf` / `load_sdf_record` / `export_sdf_subset` / `import_*` 提供本地文件一键加载（含体积上限与错误提示）及 Vitest 回归测试。
2. **Code Mode 表格排序/筛选状态持久化与批筛列定制**：支持按 SMILES/分子式/关键指标列切换可见性，并在跨次运行间保持用户筛选偏好。
3. **MCP `verify_dynamol_run_bundle` 工具与 CLI `molforge doctor --verify-bundle` 输出结构化错误码增强**：将 `checked_files == 0` / 畸形摘要等诊断透传到桌面端 OPV 核验弹窗的可视化摘要条。

---

## 25. Sprint 22 记录（v0.45.0，2026-12-31）

### 25.1 体检诊断与里程碑选型
- **核心短板**：桌面端 Rhai Code Mode 参数化表单虽然支持多行分子载荷（`screen_sdf` / `load_sdf_record` / `export_sdf_subset` / `import_*`），但用户仍只能手动复制粘贴大段 `.sdf` / `.xyz` / `.mol` / `.pdb` / `.cdxml` 文本，缺少本地文件一键载入、按函数自动过滤扩展名、Windows CRLF 换行规范化以及体积上限防卡死校验。
- **执行策略**：编排总管直接实现垂直切片与 Vitest 回归测试；本轮保持版本锁定在 `0.45.0`（未执行 `0.46.0` 版本号递增），全量串行验证 8 项外层晋级门禁。

### 25.2 核心改动
1. **多行载荷文件过滤与体积校验纯函数（`desktop/src/components/common/codeModeCatalog.ts`）**：
   - 新增 `CODE_MODE_PARAM_FILE_MAX_BYTES = 512 * 1024`（512 KiB，匹配 Rhai 沙箱字符串上限）、`multilineParamFileAccept(fnName)`（按 `screen_sdf` / `import_xyz` / `import_mol` / `import_pdb` / `import_cdxml` 自动映射 `accept` 扩展名）与 `validateMultilineParamFile(file)`（fail-closed 拦截空文件与超限文件）。
2. **Code Mode 参数表单 **`Load File`** 一键载入（`desktop/src/components/common/CodeModeConsole.tsx`）**：
   - 在 `isMultilineParam` 参数输入区下方新增 **`Load File`** 按钮（隐藏 `<input type="file">`）、`FileReader` 读取与 `\r\n → \n` 归一化，以及无障碍 `role="status"` / `role="alert"` 实时回执；同时将外层参数行容器由 `<label>` 调整为 `<div>`，消除嵌套 `<label>` 语义瑕疵。
3. **Vitest 回归测试（`desktop/tests/code_mode_console.test.tsx`）**：
   - 新增 2 项测试，覆盖扩展名映射、512 KiB 边界校验、本地 `.sdf` 载入与换行规范化，以及空文件 / 超限文件报错且不覆盖已有输入（Desktop 测试 `72 → 74`）。

### 25.3 8 项外层晋级门禁实测结果
- `python scripts/ci/verify_architecture_gates.py`：PASSED（0 violations）
- `python scripts/ci/sync_versions.py --check`：PASSED（5 manifests == `0.45.0`，strict `v0.x` verified）
- `cargo test --workspace --jobs 2`：**112/112 passed**
- `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：0 warnings / 0 errors
- `desktop`: `npm run typecheck` 通过、`npm run lint` 通过、`npm test` **9/9 文件 74/74 passed**（0 `act(...)` 警告）、`npm run build` 通过（`1.86s`，主入口 `dist/assets/index-*.js` 保持 **`76.50 kB`** / gzip `23.34 kB`）

### 25.4 下轮候选（Sprint 23）
1. **OPV 核验错误码透传桌面端**：将 `checked_files == 0` / 畸形 SHA-256 摘要等结构化诊断透传至桌面端 OPV 溯源包核验弹窗摘要条与回归测试。
2. **Code Mode 批筛表状态持久化与列定制**：支持跨次运行保留筛选/排序偏好及关键指标列显隐切换。
3. **Code Mode 参数表单拖拽上传（Drag & Drop）**：在多行载荷 `<textarea>` 上支持直接拖入 `.sdf` / `.xyz` / `.mol` 文件复用现有 `validateMultilineParamFile` 校验链路。

---

## 26. Sprint 23 记录（v0.45.0，2026-12-31）

### 26.1 体检诊断与里程碑选型
- **核心短板**：Sprint 21 将后端 `verify_dynamol_run_bundle` 收紧为严格的 fail-closed 核验（拦截零制品绕过、畸形/空 SHA-256 摘要、非法 schema 等），但桌面端 `OpvPipelineModal.tsx` 的失败摘要栏仅显示 `溯源异常 · ${mismatches} 处不匹配 / ${missing_files} 处缺失`；当因 `checked_files == 0` 或畸形摘要触发 fail-closed 时，顶部会显示误导性的 `0 处不匹配 / 0 处缺失`，缺乏结构化错误归类徽章。
- **执行策略**：编排总管直接实现桌面端结构化诊断摘要条并补齐 Vitest 回归测试，保持版本一致锁定在 `0.45.0`（严格 `v0.x`），全量串行验证 8 项外层晋级门禁。

### 26.2 核心改动
1. **桌面端 OPV 溯源失败结构化摘要条（`desktop/src/components/editor/OpvPipelineModal.tsx`）**：
   - 在保持原有标题文本向后兼容的前提下，为 `!bundleVerify.ok` 面板新增结构化诊断摘要条（`aria-label="OPV bundle failure summary"`），清晰展示 **`无有效核验制品 (0 文件)`**（`checked_files === 0`）、**`N 处不可读/畸形摘要`** 与 **`N 项清单/协议错误`** 徽章。
   - 新增前端诊断分类标签（`EMPTY` / `DIGEST` / `SCHEMA` / `PATH` / `JSON` / `ERROR`），同时将列表 `key` 补齐索引后缀以消除重复诊断文本引起的 React key 碰撞风险。
2. **Vitest 回归测试（`desktop/tests/opv_bundle_verify.test.tsx`）**：
   - 新增 2 项测试，分别验证零制品 fail-closed 报告（`checked_files: 0` + `EMPTY` 徽章）以及畸形摘要/非法 schema 报告（`unreadable` 计数 + `DIGEST` / `SCHEMA` 徽章），`opv_bundle_verify.test.tsx` 测试数 `3 → 5`，Desktop 总测试 `74 → 76`。

### 26.3 8 项外层晋级门禁实测结果
- `python scripts/ci/verify_architecture_gates.py`：PASSED（0 violations）
- `python scripts/ci/sync_versions.py --check`：PASSED（5 manifests == `0.45.0`，strict `v0.x` verified）
- `cargo test --workspace --jobs 2`：**112/112 passed**
- `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：0 warnings / 0 errors
- `desktop`: `npm run typecheck` 通过、`npm run lint` 通过、`npm test` **9/9 文件 76/76 passed**（0 `act(...)` 警告）、`npm run build` 通过（`3.69s`，主入口 `dist/assets/index-*.js` 保持 **`76.50 kB`** / gzip `23.35 kB`）

### 26.4 下轮候选（Sprint 24）
1. **Code Mode 参数表单拖拽上传（Drag & Drop）**：在多行载荷 `<textarea>` 上支持直接拖入 `.sdf` / `.xyz` / `.mol` 文件，复用 `validateMultilineParamFile` 校验链路并补齐拖放视觉反馈与 Vitest 测试。
2. **Code Mode 批筛表筛选/排序偏好持久化与列显隐切换**：跨次运行保留用户筛选偏好，支持按关键指标列快速隐藏/显示。
3. **CLI `molforge doctor --verify-bundle` 退出码与结构化 JSON 摘要测试补强**：确保命令行调用在零制品与畸形摘要场景下返回非零退出码并输出完整诊断。

## 27. Sprint 24 记录（v0.45.0，2026-12-31）

### 27.1 诊断与单一垂直切片选型
- **基线状态**：`master` 分支 `d426d62`（`v0.45.0`），工作区干净、0 个运行中后台任务；Rust 112/112、Desktop 76/76、架构与版本门禁全绿。
- **本轮切入点**：针对 Sprint 22 落地多行分子参数 `Load File` 按钮后仍需打开系统文件对话框的交互断层，补齐 **`CodeModeConsole` 多行参数表单拖拽上传（Drag & Drop）与可视化拖放区**，实现化学家直接将本地 `.sdf` / `.xyz` / `.mol` / `.pdb` / `.cdxml` 文件拖入参数框即可自动读取、规范化换行并走统一 512 KiB 安全校验。

### 27.2 核心实现与改动清单
- `desktop/src/components/common/CodeModeConsole.tsx`：
  - 抽取统一文件加载管线 `loadParamFile(paramName, file)`，复用 `validateMultilineParamFile`（空文件与 512 KiB 上限 fail-closed 拦截）、`FileReader` 读取与 `\r\n → \n` 规范化逻辑，由 `handleParamFileChange` 与拖拽事件共享。
  - 新增 `dragActiveParam` 状态与 `handleParamDragOver` / `handleParamDragLeave` / `handleParamDrop` 处理器（并在切换/收起 `toggleConfigure` 时复位），为所有 `isMultilineParam` 表单项外层容器挂载无障碍拖放区（`aria-label="Drop zone for <fn> <param>"`、`data-drag-active`），拖入时展示虚线高亮边框与 `"Drop file to load into <param>"` 提示，超限/空文件拖拽拒绝时保持现有文本框内容不被覆盖。
- `desktop/tests/code_mode_console.test.tsx`：
  - 新增组件回归测试 `supports drag-and-drop file loading with visual drop zone highlight and size guard`，覆盖 `dragOver` 高亮与提示、`dragLeave` 复位、合法 `.xyz` 拖放读取与换行规范化（`role="status"`）、以及超限文件拖放拦截（`role="alert"` 且不覆盖已有内容），单测数 `32 → 33`（Desktop 总计 `76 → 77`）。
- `CHANGELOG.md`：在 `v0.45.0` → `### Desktop Code Mode` 补充拖拽上传条目（严格锁定 `v0.45.0`，不跨版本升号）。

### 27.3 8 项独立门禁实测结果
1. `python scripts/ci/verify_architecture_gates.py`：PASS（0 violations）
2. `python scripts/ci/sync_versions.py --check`：PASS（5 份清单 == `0.45.0`，strict `v0.x`）
3. `cargo test --workspace --jobs 2`：PASS（`112/112` passed）
4. `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：PASS（0 warnings / 0 errors）
5. `desktop: npm run typecheck`：PASS（exit 0）
6. `desktop: npm run lint`：PASS（exit 0）
7. `desktop: npm test`：PASS（`9/9` files，`77/77` passed，0 `act(...)` warnings）
8. `desktop: npm run build`：PASS（`3.52s`，主入口 `dist/assets/index-BFN4FpHT.js` `76.50 kB` / gzip `23.35 kB`；`AiCopilotLayer` `38.75 kB` / gzip `11.26 kB`）

### 27.4 下一轮（Sprint 25）候选切片
1. **CLI `molforge doctor --verify-bundle` 退出码与结构化 JSON 摘要回归测试**：在 `cli_smoke_v021.rs` 中补齐零制品与畸形 SHA-256 场景的 CLI 非零退出码与 JSON 诊断断言。
2. **Code Mode 参数表单多行载荷拖拽拒绝非文本二进制扩展名（`.png` / `.zip` / `.exe`）提示与一键清空按钮**：进一步提升大载荷操作容错与清理效率。
3. **OPV Bundle 校验历史记录与一键复制诊断报告（Markdown/JSON）**：方便 HPC 排障直接附带核验摘要提交工单或归档。

## 28. Sprint 25 记录（v0.45.0，2026-12-31）

### 28.1 诊断与单一垂直切片选型
- **基线状态**：`master` 分支 `47cd7a7`（`v0.45.0`），工作区干净、0 个运行中后台任务；Rust 112/112、Desktop 77/77、架构与版本门禁全绿。
- **本轮切入点**：针对 Sprint 21 加固 `verify_dynamol_run_bundle` 与 Sprint 23 补齐桌面端展示后，CLI 二进制入口 `molforge-server --verify-bundle` 仅覆盖正常包与单文件篡改、尚未覆盖缺参/零制品/畸形 SHA-256/不兼容 v2 Schema 的端到端退出码与结构化 JSON 诊断缺口，执行 **CLI `--verify-bundle` Fail-Closed 退出码与诊断契约测试补强**。

### 28.2 核心实现与改动清单
- `molforge-core/crates/molforge-server/tests/cli_smoke_v021.rs`：
  - 新增端到端 CLI 二进制集成测试 `cli_verify_bundle_fail_closed_zero_artifact_malformed_digest_and_schema`，覆盖 4 类 fail-closed 边界：
    1. 缺失 `<dir>` 参数（`--verify-bundle`）：返回退出码 `2` 且 stderr 输出用法提示；
    2. 剥离 `sha256_chain` 与 `artifacts` 的零制品绕过包：返回退出码 `1`，JSON `ok: false`、`checked_files: 0`，`errors` 包含 `"no verifiable artifact"`；
    3. `provenance.json` 注入非 64 位十六进制畸形摘要（`"deadbeef-not-64-hex"`）：返回退出码 `1`，JSON `ok: false`，`errors` 包含 `"invalid sha256"`；
    4. `bundle.json` 伪造未来不兼容版本（`"dynamol.run_bundle.v2"`）：返回退出码 `1`，JSON `ok: false`，`errors` 包含 `"unexpected bundle.json schema"`。
  - Rust 全量测试 `112 → 113`，生产代码零 `.unwrap()` / `.expect()` / `panic!`。
- `CHANGELOG.md`：在 `v0.45.0` → `### Security & Provenance Verification` 补充 CLI `--verify-bundle` 契约回归条目（严格锁定 `v0.45.0`）。

### 28.3 8 项独立门禁实测结果
1. `python scripts/ci/verify_architecture_gates.py`：PASS（0 violations）
2. `python scripts/ci/sync_versions.py --check`：PASS（5 份清单 == `0.45.0`，strict `v0.x`）
3. `cargo test --workspace --jobs 2`：PASS（`113/113` passed）
4. `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：PASS（0 warnings / 0 errors）
5. `desktop: npm run typecheck`：PASS（exit 0）
6. `desktop: npm run lint`：PASS（exit 0）
7. `desktop: npm test`：PASS（`9/9` files，`77/77` passed，0 `act(...)` warnings）
8. `desktop: npm run build`：PASS（`3.40s`，主入口 `dist/assets/index-BFN4FpHT.js` `76.50 kB` / gzip `23.35 kB`；`AiCopilotLayer` `38.75 kB` / gzip `11.26 kB`）

### 28.4 下一轮（Sprint 26）候选切片
1. **Code Mode 多行参数表单一键清空按钮与二进制文件扩展名（`.png` / `.zip` / `.exe` / `.pdf`）拖拽拦截提示**：进一步提升多行载荷表单的容错与清理效率。
2. **OPV Bundle 核验面板一键复制诊断报告（Markdown/JSON）**：方便 HPC 排障直接复制核验摘要用于工单或归档。
3. **Code Mode 历史记录关键字过滤与状态筛选（All / OK / Failed）**：提升长会话脚本复用效率。

## 29. Sprint 26 记录（v0.45.0，2026-12-31）

### 29.1 诊断与单一垂直切片选型
- **基线状态**：`master` 分支 `8564b8a`（`v0.45.0`），工作区干净、0 个运行中后台任务；Rust 113/113、Desktop 77/77、架构与版本门禁全绿。
- **本轮切入点**：补齐 Code Mode 多行分子参数载荷加载的最后一块容错与操作闭环——**二进制文件扩展名 fail-closed 拦截（含化学家易混淆的 `.cdx` 以及 `.png`/`.pdf`/`.zip`/`.exe` 等）与一键清空按钮（`Clear`）**，防止误拖入二进制文件导致文本框灌入乱码，同时让大段 SDF/XYZ 载荷一键清空并复位状态提示。

### 29.2 核心实现与改动清单
- `desktop/src/components/common/codeModeCatalog.ts`：
  - 新增 `DISALLOWED_PARAM_BINARY_EXTENSIONS`（覆盖常见图像、压缩包、可执行文件、办公文档、PDF 与 ChemDraw 二进制 `.cdx`），在 `validateMultilineParamFile` 中前置不区分大小写的扩展名校验，命中时直接 fail-closed 返回纯文本格式指引，不触发 `FileReader`。
- `desktop/src/components/common/CodeModeConsole.tsx`：
  - 在多行参数操作条 `Load File` 旁新增 **`Clear`** 按钮（`aria-label="Clear <fn> <param>"`），当参数值为空时自动禁用；点击后清空文本框并清除当前参数对应的 `paramFileStatus` 状态/告警条。
- `desktop/tests/code_mode_console.test.tsx`：
  - 扩展纯函数单测断言 `.png` / `.zip` / `.exe` / `.PDF` / `.cdx` 拦截与无扩展名文本文件放行；扩展拖拽组件测试覆盖 `.cdx` 二进制拖放拦截（`role="alert"` 且不覆盖已有内容）及 `Clear` 按钮清空文本、清除告警并自动禁用的完整状态机。
- `CHANGELOG.md`：在 `v0.45.0` → `### Desktop Code Mode` 补充条目（严格锁定 `v0.45.0`）。

### 29.3 8 项独立门禁实测结果
1. `python scripts/ci/verify_architecture_gates.py`：PASS（0 violations）
2. `python scripts/ci/sync_versions.py --check`：PASS（5 份清单 == `0.45.0`，strict `v0.x`）
3. `cargo test --workspace --jobs 2`：PASS（`113/113` passed）
4. `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：PASS（0 warnings / 0 errors）
5. `desktop: npm run typecheck`：PASS（exit 0）
6. `desktop: npm run lint`：PASS（exit 0）
7. `desktop: npm test`：PASS（`9/9` files，`77/77` passed，0 `act(...)` warnings）
8. `desktop: npm run build`：PASS（`4.31s`，主入口 `dist/assets/index-3WlP9Dui.js` `76.50 kB` / gzip `23.35 kB`；`AiCopilotLayer` `39.53 kB` / gzip `11.52 kB`）

### 29.4 下一轮（Sprint 27）候选切片
1. **OPV Bundle 核验面板一键复制诊断报告（Markdown/JSON）**：方便 HPC 排障直接附带核验摘要归档或提交工单。
2. **Code Mode 历史记录关键字过滤与状态筛选（All / OK / Failed）**：提升长会话脚本检索与复用效率。
3. **Desktop `CodeModeConsole` 内置模板参数预览与快速重置按钮**：一键恢复当前选中模板的初始脚本。

## 30. Sprint 27 记录（v0.45.0，2026-12-31）

- **诊断目标**：Sprint 23 为 `OpvPipelineModal` 补齐了 fail-closed 失败摘要栏与分类标签，但科研用户在复现排查或提 Issue/PR 时，仍无法将结构化的 OPV Bundle 核验报告一键导出/复制到剪贴板。
- **核心改动**：
  1. `desktop/src/components/editor/OpvPipelineModal.tsx`：抽离模块级 `classifyBundleErrorTag(msg)` 并导出纯函数 `formatBundleVerificationMarkdown(report: BundleVerificationReport): string`（生成包含状态、目录、计数、Schema 列表、失败产物校验与清单协议错误的标准 Markdown 报告）；新增 `复制 Markdown` / `复制 JSON` 按钮与 `role="status"` 剪贴板状态反馈（含不可用/写入失败降级提示）。
  2. `desktop/tests/opv_bundle_verify.test.tsx`：新增 2 条 Vitest 测试（纯函数 PASS/FAIL Markdown 格式化断言 + 面板按钮剪贴板写入 Markdown/JSON 交互测试），本文件测试数 `5 -> 7`，Desktop 总测试数 `77 -> 79`。
  3. `CHANGELOG.md`：在 `v0.45.0` 的 `Security & Provenance Verification` 下补充 Sprint 27 变更记录。
- **八项外层门禁结果**：
  - `python scripts/ci/verify_architecture_gates.py`：PASS（`0 violations`）
  - `python scripts/ci/sync_versions.py --check`：PASS（5 份清单全部锁定 `0.45.0`）
  - `desktop: npm run typecheck` / `npm run lint` / `npm test` / `npm run build`：全部 PASS（`9/9` 文件、`79/79` 用例、0 `act(...)` 警告；主入口 `index-8gYPciEo.js` `76.50 kB` / gzip `23.35 kB`，`OpvPipelineModal-Vc8WZgKK.js` `62.22 kB` / gzip `16.08 kB`）
  - `molforge-core: cargo test --workspace --jobs 2` & `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：PASS（`113/113` 用例通过，0 warnings）
- **下一轮候选（Sprint 28）**：
  1. **Desktop `CodeModeConsole` 运行历史搜索与状态筛选（All / OK / Error）**：方便高频脚本调试时快速定位失败运行记录。
  2. **Desktop `CodeModeConsole` 内置模板参数预览与一键重置按钮**：快速恢复当前选中模板的初始脚本。
  3. **Desktop `OpvPipelineModal` 最近核验目录历史记录**：支持一键重新核验最近检查过的 Bundle 目录。

## 31. Sprint 28 记录（v0.45.0，2026-12-31）

- **诊断目标**：`CodeModeConsole` 的运行历史面板仅支持全量滚动浏览，高频调试 Rhai 脚本时难以按状态快速筛出失败记录或按关键字检索历史脚本/摘要。
- **核心改动**：
  1. `desktop/src/components/common/codeModeCatalog.ts`：导出 `CodeModeHistoryStatusFilter` 类型与纯函数 `filterHistoryEntries(entries, statusFilter, query)`，支持 `all` / `ok` / `error` 状态筛选及大小写不敏感的脚本与摘要子串匹配。
  2. `desktop/src/components/common/CodeModeConsole.tsx`：在 Run History 面板新增搜索输入框（`Filter run history`）与带计数的 `All` / `OK` / `Error` 状态筛选按钮（含 `aria-pressed` 语义与无匹配空状态提示），并在 `clearHistory` 时同步重置筛选条件。
  3. `desktop/tests/code_mode_console.test.tsx`：新增 2 条 Vitest 测试（`filterHistoryEntries` 纯函数边界测试 + 面板搜索与状态切换交互测试），本文件 `33 -> 35`，Desktop 总测试数 `79 -> 81`。
  4. `CHANGELOG.md`：在 `v0.45.0` 的 `Desktop Code Mode` 下补充 Sprint 28 记录。
- **八项外层门禁结果**：
  - `python scripts/ci/verify_architecture_gates.py`：PASS（`0 violations`）
  - `python scripts/ci/sync_versions.py --check`：PASS（5 份清单全部锁定 `0.45.0`）
  - `desktop: npm run typecheck` / `npm run lint` / `npm test` / `npm run build`：全部 PASS（`9/9` 文件、`81/81` 用例、0 `act(...)` 警告；主入口 `index-B3cEFjTW.js` `76.50 kB` / gzip `23.35 kB`，`AiCopilotLayer-DXb_QOuX.js` `40.97 kB` / gzip `11.86 kB`）
  - `molforge-core: cargo test --workspace --jobs 2` & `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：PASS（`113/113` 用例通过，0 warnings）
- **下一轮候选（Sprint 29）**：
  1. **Desktop `CodeModeConsole` 内置模板参数预览与一键重置按钮**：快速恢复当前选中模板的初始脚本。
  2. **Desktop `OpvPipelineModal` 最近核验目录历史记录**：支持一键重新核验最近检查过的 Bundle 目录。
  3. **Desktop `CodeModeConsole` 运行输出一键复制（Copy Output）**：便于科研人员直接复制 Rhai 脚本执行结果或错误诊断。

## 32. Sprint 29 记录（v0.45.0，2026-12-31）

- **诊断目标**：`CodeModeConsole` 运行输出区仅提供文件下载（Export JSON/CSV/JSONL），结构化诊断提示框也没有剪贴板复制入口，科研人员调试脚本或反馈报错时需手动全选复制。
- **核心改动**：
  1. `desktop/src/components/common/CodeModeConsole.tsx`：新增 `copyFeedback` 状态与 `handleCopyText(target, text)`（支持剪贴板不可用/写入失败降级提示，且在每次 `runScript` 时自动清空）；在输出工具栏新增 **`Copy Output`**（`aria-label="Copy Output JSON"`），在结构化错误诊断框新增 **`Copy Diagnostic`**（`aria-label="Copy diagnostic"`，复制 `code (line N) / message / Fix`）并配 `role="status"` 状态反馈。
  2. `desktop/tests/code_mode_console.test.tsx`：新增 2 条 Vitest 测试，覆盖成功 JSON 输出一键复制、错误诊断一键复制及剪贴板不可用降级分支（本文件 `35 -> 37`，Desktop 总测试数 `81 -> 83`）。
  3. `CHANGELOG.md`：在 `v0.45.0` 的 `Desktop Code Mode` 下补充 Sprint 29 记录。
- **八项外层门禁结果**：
  - `python scripts/ci/verify_architecture_gates.py`：PASS（`0 violations`）
  - `python scripts/ci/sync_versions.py --check`：PASS（5 份清单全部锁定 `0.45.0`）
  - `desktop: npm run typecheck` / `npm run lint` / `npm test` / `npm run build`：全部 PASS（`9/9` 文件、`83/83` 用例、0 `act(...)` 警告；主入口 `index-D2VKI66R.js` `76.50 kB` / gzip `23.35 kB`，`AiCopilotLayer-BFuSU1j2.js` `42.26 kB` / gzip `12.11 kB`）
  - `molforge-core: cargo test --workspace --jobs 2` & `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：PASS（`113/113` 用例通过，0 warnings）
- **下一轮候选（Sprint 30）**：
  1. **Desktop `OpvPipelineModal` 最近核验目录历史记录**：持久化并一键重新核验最近检查过的 Bundle 目录。
  2. **Desktop `CodeModeConsole` 内置模板一键重置按钮**：编辑脚本后可一键恢复当前选中模板的初始代码。
  3. **Desktop `CodeModeConsole` 运行日志（Logs）一键复制与清空**：便于导出多步 Rhai `print(...)` 调试日志。

## 33. Sprint 30 记录（v0.45.0，2026-12-31）

- **诊断目标**：`OpvPipelineModal` 核验已有 `dynamol.run_bundle.v1` 目录时每次需重新输入绝对路径，复核多个分子/体系的溯源包效率低。
- **核心改动**：
  1. `desktop/src/components/editor/OpvPipelineModal.tsx`：导出 fail-safe 持久化工具（`OPV_RECENT_BUNDLE_DIRS_KEY`、`OPV_RECENT_BUNDLE_DIRS_LIMIT = 5`、`loadRecentBundleDirs`、`recordRecentBundleDir`、`clearRecentBundleDirs`，支持去重、按最近核验置顶、损坏 JSON 自动回退空数组）；在核验成功后自动记录目录，并在 Tab 3 操作栏下方渲染「最近核验目录」一键复核标签栏与「清空」按钮。
  2. `desktop/tests/opv_bundle_verify.test.tsx`：新增 2 条 Vitest 测试，覆盖持久化去重/上限/损坏 JSON fail-safe 及面板一键复核与清空交互（本文件 `7 -> 9`，Desktop 总测试数 `83 -> 85`）。
  3. `CHANGELOG.md`：在 `v0.45.0` 的 `Security & Provenance Verification` 下补充 Sprint 30 记录。
- **八项外层门禁结果**：
  - `python scripts/ci/verify_architecture_gates.py`：PASS（`0 violations`）
  - `python scripts/ci/sync_versions.py --check`：PASS（5 份清单全部锁定 `0.45.0`）
  - `desktop: npm run typecheck` / `npm run lint` / `npm test` / `npm run build`：全部 PASS（`9/9` 文件、`85/85` 用例、0 `act(...)` 警告；主入口 `index-BXFBzkWR.js` `76.50 kB` / gzip `23.34 kB`，`OpvPipelineModal-Aup1f-WD.js` `63.92 kB` / gzip `16.67 kB`）
  - `molforge-core: cargo test --workspace --jobs 2` & `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：PASS（`113/113` 用例通过，0 warnings）
- **下一轮候选（Sprint 31）**：
  1. **Desktop `CodeModeConsole` 内置模板一键重置按钮**：编辑脚本后可一键恢复当前选中模板的初始代码。
  2. **Desktop `CodeModeConsole` 运行日志（Logs）一键复制与清空**：便于导出多步 Rhai `print(...)` 调试日志。
  3. **Rust `molforge-server` HTTP `/api/opv/verify-bundle` 畸形请求与空路径 fail-closed 回归测试**：补充 HTTP 边界单测覆盖。

## 34. Sprint 31 记录（v0.45.0，2026-12-31）

- **诊断短板**：在 Sprint 21 与 Sprint 25 已覆盖核心函数与 CLI `--verify-bundle` 的 fail-closed 边界后，Rust `molforge-server` 真实 HTTP 端点 `POST /api/opv/verify-bundle` 尚未对畸形 JSON 请求体、空/纯空白/NUL 字节/系统受保护目录路径、不存在的绝对目录，以及经 HTTP 返回的零制品剥离清单、非法 SHA-256 摘要与不兼容 `v2` Schema 协议建立端到端回归测试。
- **执行分工**：编排总管直接完成最小高收益垂直切片实现、全量 8 项外部门禁独立复验与本地原子提交。
- **核心改动**：
  - `molforge-core/crates/molforge-server/tests/eval_mcp_security_v026.rs`：从 `http_post_json` 抽离复用 `http_post_raw` 辅助函数，新增 `http_opv_verify_bundle_fail_closed_on_malformed_requests_and_corrupt_manifests` 集成测试，拉起真实 `molforge-server` 进程验证：(1) 畸形 JSON 载荷返回 `400`；(2) 空字符串、纯空白、含 `\0` 字节及 `C:\Windows\System32` / `/etc` 受保护系统路径返回 `400`；(3) 不存在的绝对目录返回 `200` 且 `report.ok == false` 与非空 `errors`；(4) 剥离 `sha256_chain` 与 `artifacts: []` 的零制品包返回 `report.ok == false`、`checked_files == 0` 及 `"no verifiable artifact"`；(5) 畸形 SHA-256 返回 `"invalid sha256"`；(6) `dynamol.run_bundle.v2` 返回 `"unexpected bundle.json schema"`（`eval_mcp_security_v026` `18 -> 19`，Rust 全量 `113 -> 114`）。
  - `CHANGELOG.md` 与 `docs/EVOLUTION_PLAYBOOK.md`：记录本轮变更与 Sprint 31 演进台账，严格维持 `v0.45.0` 版本锁。
- **外部门禁独立复验（8/8 全绿）**：
  - `verify_architecture_gates.py`：PASSED（0 violations）
  - `sync_versions.py --check`：VERSION SYNC OK（all 5 manifests == `0.45.0`）
  - `cargo test --workspace --jobs 2`：`114/114` passed（`eval_mcp_security_v026` `19/19`）
  - `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：0 warnings / 0 errors
  - Desktop `typecheck` / `lint`：0 errors
  - Desktop `vitest`：`9/9` files，`85/85` passed（0 `act(...)` warnings）
  - Desktop `build`：主入口 `index-BXFBzkWR.js` `76.50 kB`（gzip `23.34 kB`）
- **下一轮候选（Sprint 32）**：
  1. **Desktop `CodeModeConsole` 运行日志（Logs）一键复制与清空**：为 Rhai `print(...)` 日志区补充复制与清空操作及 Vitest 回归测试。
  2. **Desktop `CodeModeConsole` 内置脚本模板一键重置（Reset）按钮**：当用户修改内置模板后支持一键恢复默认脚本并补充单测。
  3. **Rust `molforge-server` HTTP `/api/opv/export-bundle` 路径穿越与受保护目录 fail-closed 回归测试**：补齐 OPV 导出端点的 HTTP 安全边界单测。

## 35. Sprint 32 记录（v0.45.0，2026-12-31）

- **诊断短板**：Desktop `CodeModeConsole` 的 Output JSON 与 Diagnostic 面板已支持一键复制与无障碍状态反馈，但 Rhai `print(...)` 运行日志区仅以裸 `<pre>` 展示，缺少条目计数、一键复制与独立清空能力，调试长脚本时不便单独提取或清理日志。
- **执行分工**：编排总管直接完成最小高收益垂直切片实现、全量 8 项外部门禁独立复验与本地原子提交。
- **核心改动**：
  - `desktop/src/components/common/CodeModeConsole.tsx`：将 `copyFeedback` 与 `handleCopyText` 的目标类型扩展至 `"output" | "diagnostic" | "logs"`；在 `<pre aria-label="Code Mode Logs">` 上方新增 `Logs (N)` 标题条、`role="status"` 剪贴板反馈（`Copied logs` / `Clipboard unavailable` / `Clipboard write failed`）、**`Copy Logs`** 与 **`Clear Logs`**（独立清空日志及日志复制提示，保留 Output JSON 不丢失）。
  - `desktop/tests/code_mode_console.test.tsx`：新增 2 条 Vitest 回归测试，覆盖 `Logs (2)` 展示、`Copy Logs` 剪贴板写入与 `Clear Logs` 保留 Output JSON，以及缺少 `navigator.clipboard` 时的 `Clipboard unavailable` 优雅降级（`code_mode_console.test.tsx` `37 -> 39`，Desktop 全量 `85 -> 87`）。
  - `CHANGELOG.md` 与 `docs/EVOLUTION_PLAYBOOK.md`：记录本轮变更与 Sprint 32 演进台账，严格维持 `v0.45.0` 版本锁。
- **外部门禁独立复验（8/8 全绿）**：
  - `verify_architecture_gates.py`：PASSED（0 violations）
  - `sync_versions.py --check`：VERSION SYNC OK（all 5 manifests == `0.45.0`）
  - `cargo test --workspace --jobs 2`：`114/114` passed
  - `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：0 warnings / 0 errors
  - Desktop `typecheck` / `lint`：0 errors
  - Desktop `vitest`：`9/9` files，`87/87` passed（0 `act(...)` warnings）
  - Desktop `build`：主入口 `index-DtVnyUVw.js` `76.50 kB`（gzip `23.34 kB`），`AiCopilotLayer-BYMnM97i.js` `43.16 kB`（gzip `12.23 kB`）
- **下一轮候选（Sprint 33）**：
  1. **Rust `molforge-server` HTTP `/api/opv/export-bundle` 路径穿越与受保护目录 fail-closed 回归测试**：补齐 OPV 导出端点的 HTTP 安全边界单测。
  2. **Desktop `CodeModeConsole` 内置模板一键重置（Reset）按钮**：支持在编辑内置模板后一键恢复默认脚本并补齐单测。
  3. **Desktop `OpvPipelineModal` 核验失败路径快捷复制**：在单条失败诊断旁提供一键复制单条错误详情，便于直接粘贴定位。

## 36. Sprint 33 记录（v0.45.0，2027-01-01）

- **诊断短板**：在 `POST /api/opv/verify-bundle` 的 HTTP fail-closed 边界测试补齐后，负责实际落盘导出与跨生态交接的 `POST /api/opv/export_md_bundle` 和 `POST /api/opv/handoff` 两个高风险写盘 HTTP 端点尚缺真实进程级鉴权、路径安全、波函数扩展名白名单与导出-验签闭环回归测试。
- **执行分工**：由本机 **`codex-cli`（`gpt-5.6-luna`）** 独立完成聚焦垂直切片实现与定向 Rust/Clippy 自检；编排总管亲自复核 diff、独立跑通全部 8 项外部门禁、同步 `CHANGELOG.md` / `docs/EVOLUTION_PLAYBOOK.md` 并执行本地原子提交。
- **核心改动**：
  - `molforge-core/crates/molforge-server/tests/eval_mcp_security_v026.rs`（`+214` 行）：新增 `http_opv_export_md_bundle_enforces_auth_path_safety_and_roundtrips_with_verify` 与 `http_opv_handoff_enforces_auth_path_and_wavefunction_extension_safety` 两条集成测试，完整覆盖两处端点的 Bearer 鉴权（`401`）、畸形 JSON（`400`）、缺失/空白/相对路径/路径穿越/NUL 字节/系统受保护目录（`400`）、非法 `wavefunction_path` 扩展名与穿越（`400`）、`launch: false` 合法交接（`200`）以及 `export_md_bundle` 导出后直连 `verify-bundle` 验签闭环（`200`、`report.ok == true`、`checked_files > 0`），全程清理临时目录（`eval_mcp_security_v026` `19 -> 21`，Rust 全量 `114 -> 116`）。
  - `CHANGELOG.md` 与 `docs/EVOLUTION_PLAYBOOK.md`：记录本轮变更与 Sprint 33 演进台账，严格维持 `v0.45.0` 版本锁。
- **外部门禁独立复验（8/8 全绿）**：
  - `verify_architecture_gates.py`：PASSED（0 violations）
  - `sync_versions.py --check`：VERSION SYNC OK（all 5 manifests == `0.45.0`）
  - `cargo test --workspace --jobs 2`：`116/116` passed（`eval_mcp_security_v026` `21/21`）
  - `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：0 warnings / 0 errors
  - Desktop `typecheck` / `lint`：0 errors
  - Desktop `vitest`：`9/9` files，`87/87` passed（0 `act(...)` warnings）
  - Desktop `build`：主入口 `index-DtVnyUVw.js` `76.50 kB`（gzip `23.34 kB`）
- **下一轮候选（Sprint 34）**：
  1. **Desktop `CodeModeConsole` 内置模板一键重置（Reset）按钮**（可派发 `codex-cli`）：当用户修改内置脚本模板后支持一键恢复默认脚本并补齐 Vitest 回归测试。
  2. **Desktop `OpvPipelineModal` 核验失败路径单条快捷复制**（可派发 `codex-cli`）：在每条失败诊断旁增加一键复制单条详情按钮及单测。
  3. **前端超大组件渐进式模块化拆分（`CodeModeConsole.tsx` / `OpvPipelineModal.tsx`）**（可派发 `codex-cli` 或豆包 CLI）：抽离纯视图子组件降低单文件复杂度并保持 0 行为回归。

---

## 37. Sprint 34 记录（v0.45.0，2027-01-01）

### 1. 本轮闭环目标与执行角色
- **问题定位**：桌面端 `CodeModeConsole.tsx` 顶部的 5 个内置 Rhai 脚本模板按钮仅做单向写入 `setScript(r.script)`，既没有高亮当前选中的内置模板，也没有在用户修改模板脚本后提供“一键还原当前模板默认脚本”的能力，调试完自定义修改后需要手动重新定位并点击原模板按钮。
- **执行调度**：上一轮派发给 `codex-cli` 时命中账户额度上限（需 5:06 AM 后恢复），按照编排总管回退策略由编排总管直接完成最小原子切片实现并独立执行全部外层八重门禁。

### 2. 核心改动
- **`desktop/src/components/common/CodeModeConsole.tsx`**：
  - 新增 `activeRecipeId` 状态与派生 `activeRecipe`、`isRecipeDirty`（`script !== activeRecipe.script`），为内置模板按钮补齐 `aria-pressed` 选中态高亮。
  - 新增 **`Reset Recipe`** 按钮（`aria-label="Reset Recipe"`）：当前脚本与所选模板默认脚本一致时置灰禁用；编辑后启用，点击后一键恢复当前模板默认脚本并展示 `role="status"` 状态反馈（`Reset to <Recipe Label>`），后续再次编辑或切换模板时自动清理陈旧状态反馈。
- **`desktop/tests/code_mode_console.test.tsx`**：
  - 新增 2 项 Vitest 测试（`39 -> 41`，Desktop 总计 `87 -> 89`，0 `act(...)` 警告）：覆盖默认模板编辑 -> `Reset Recipe` 启用/还原/状态反馈/再次编辑清除，以及多模板切换时 `aria-pressed` 与 `Reset Recipe` 始终追踪当前激活模板。
- **`CHANGELOG.md` & `docs/EVOLUTION_PLAYBOOK.md`**：记录 Sprint 34 变更并追加本轮演进台账。

### 3. 外层八重门禁实测结果（全绿）
1. **架构零 panic 门禁**（`python scripts/ci/verify_architecture_gates.py`）：`PASSED (0 violations)`
2. **五处版本清单一致性门禁**（`python scripts/ci/sync_versions.py --check`）：`VERSION SYNC OK: all 5 manifests == 0.45.0 (strict v0.x verified)`
3. **Rust workspace 测试**（`cargo test --workspace --jobs 2`）：`116/116` 全部通过（`molforge-core` + `molforge-server`，0 failed）
4. **Rust Clippy 零警告门禁**（`cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`）：0 warnings / 0 errors
5. **Desktop TypeScript 类型检查**（`npm.cmd run typecheck`）：通过（0 errors）
6. **Desktop ESLint 检查**（`npm.cmd run lint`）：通过（0 errors / 0 warnings）
7. **Desktop Vitest 回归测试**（`npm.cmd test`）：`9/9` 测试文件、`89/89` 测试通过（`code_mode_console.test.tsx` `39 -> 41`，0 `act(...)` 警告）
8. **Desktop 生产构建**（`npm.cmd run build`）：通过；主入口 `index-DIiKLFiV.js` 保持 `76.50 kB`（gzip `23.34 kB`），`AiCopilotLayer-9rToqKGu.js` 为 `43.90 kB`（gzip `12.45 kB`）

### 4. 下一轮候选里程碑（Sprint 35）
1. **前端超大组件渐进式模块化拆分（`CodeModeConsole.tsx` / `OpvPipelineModal.tsx`）**：将 `CodeModeConsole.tsx`（当前 ~1,460 行）中的独立纯视图面板（如 Run History 面板或 API Catalog 面板）抽离为独立子组件，降低单文件复杂度并保持 0 行为回归与 89/89 测试全绿。
2. **OPV Bundle 校验历史一键清空与去重边界增强（`OpvPipelineModal.tsx`）**：在最近校验目录快捷芯片栏中补齐路径规范化去重与一键清空历史按钮，并补齐 Vitest 边界回归测试。
3. **Rust HTTP 路由边界与安全回归扩展（`eval_mcp_security_v026.rs`）**：覆盖剩余受鉴权写接口的非法 JSON / 超大载荷 / 缺失鉴权 fail-closed 契约。

---

## 38. Sprint 35 记录（v0.45.0，2027-01-01）

### 1. 本轮闭环目标与执行角色
- **问题定位**：`desktop/src/components/common/CodeModeConsole.tsx` 单文件体积已增长至 `1,463` 行，同时内联了 API Catalog、脚本编辑器、Run History 面板、结构化表格/JSON 输出与日志视图，维护与变更评审复杂度偏高。
- **执行调度**：`codex-cli` 额度窗口尚在冷却期（至 5:06 AM），且本地队列空闲，由编排总管直接完成最小原子模块化拆分并独立跑通全部 8 项外层门禁。

### 2. 核心改动
- **`desktop/src/components/common/CodeModeHistoryPanel.tsx`（新增）**：
  - 抽离独立纯视图子组件 `CodeModeHistoryPanel`（含完整 `CodeModeHistoryPanelProps` 类型契约与内部 `historyFileInputRef`），完整承接 `History (N)` 折叠开关、Export/Import JSON、关键字搜索与 `All`/`OK`/`Error` 状态筛选、Load/Re-run 列表以及 `Clear History` 操作。
- **`desktop/src/components/common/CodeModeConsole.tsx`**：
  - 移除原内联 Run History JSX 与已不再需要的 `useRef`/`historyFileInputRef`，改为挂载 `<CodeModeHistoryPanel ... />`，单文件减少约 130 行（`58.9 kB -> 52.6 kB`），并在从历史记录 `Load` 脚本时同步清理陈旧的 `recipeResetFeedback` 状态反馈。
- **`CHANGELOG.md` & `docs/EVOLUTION_PLAYBOOK.md`**：记录 Sprint 35 模块化拆分变更并追加本轮演进台账。

### 3. 外层八重门禁实测结果（全绿）
1. **架构零 panic 门禁**（`python scripts/ci/verify_architecture_gates.py`）：`PASSED (0 violations)`
2. **五处版本清单一致性门禁**（`python scripts/ci/sync_versions.py --check`）：`VERSION SYNC OK: all 5 manifests == 0.45.0 (strict v0.x verified)`
3. **Rust workspace 测试**（`cargo test --workspace --jobs 2`）：`116/116` 全部通过（0 failed）
4. **Rust Clippy 零警告门禁**（`cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`）：0 warnings / 0 errors
5. **Desktop TypeScript 类型检查**（`npm.cmd run typecheck`）：通过（0 errors）
6. **Desktop ESLint 检查**（`npm.cmd run lint`）：通过（0 errors / 0 warnings）
7. **Desktop Vitest 回归测试**（`npm.cmd test`）：`9/9` 测试文件、`89/89` 测试通过（`code_mode_console.test.tsx` `41/41`，0 `act(...)` 警告，0 行为回归）
8. **Desktop 生产构建**（`npm.cmd run build`）：通过；主入口 `index-BYbb1cxe.js` 保持 `76.50 kB`（gzip `23.34 kB`），`AiCopilotLayer-CURMPV7O.js` 为 `44.53 kB`（gzip `12.74 kB`）

### 4. 下一轮候选里程碑（Sprint 36）
1. **继续推进 `CodeModeConsole.tsx` 模块化拆分**：抽离 `CodeModeLogsViewer.tsx` 或 `CodeModeOutputTable.tsx` 纯视图子组件，持续压降单文件行数并保持 `89/89` 测试零回归。
2. **Rust HTTP 受鉴权写接口安全回归扩展（`eval_mcp_security_v026.rs`）**：补齐剩余受鉴权端点的非法 JSON、超大载荷与缺失鉴权 fail-closed 契约测试（可在 5:06 AM `codex-cli` 额度恢复后派发 `codex-cli` 执行）。
3. **OPV Pipeline Modal 渐进式模块化拆分（`OpvPipelineModal.tsx`）**：将 Bundle 校验结果面板（含 fail-closed 失败汇总与 Markdown/JSON 复制）抽离为独立子组件，降低 `OpvPipelineModal.tsx`（~1,447 行）复杂度。

## 39. Sprint 36 记录（v0.45.0，2027-01-01）

- **主攻短板（单一垂直切片）**：继续推进 `CodeModeConsole.tsx` 模块化拆分，将结构化结果视图（`Table` / `JSON` 切换、导出工具栏 `Copy Output` / `Export JSON` / `Export CSV` / `Export JSONL` / `Export SDF`、表格关键字筛选 / `Passed Only` / 可排序列头 `aria-sort`、SDF 行 `Load` 操作）及 `Logs` 查看器（`Copy Logs` / `Clear Logs`）抽离为独立强类型纯视图子组件 `desktop/src/components/common/CodeModeOutputPanel.tsx`，进一步消除巨型组件维护瓶颈。
- **执行分工**：`codex-cli` 仍处于 5:06 AM 前的配额冷却窗口，由总管直接完成最小 diff 抽离与全套 8 项独立门禁验收。
- **核心改动**：
  - 新增 `desktop/src/components/common/CodeModeOutputPanel.tsx`（14,805 bytes）：导出 `CodeModeCopyFeedback`、`CodeModeOutputPanelProps` 与 `CodeModeOutputPanel`，承接全部输出展示、导出、筛选排序与日志渲染逻辑。
  - 重构 `desktop/src/components/common/CodeModeConsole.tsx`（52.6 kB -> 41.0 kB，缩减约 260 行）：移除冗余 `formatTableCell` 导入，将原内联输出/日志 JSX 替换为 `<CodeModeOutputPanel ... />`，保持 100% 行为与无障碍属性零回归。
  - 更新 `CHANGELOG.md` 并追加本 Playbook 记录。
- **全套 8 项外层独立门禁结果（全部 PASS）**：
  1. `python scripts/ci/verify_architecture_gates.py`：`ARCHITECTURE GATE (P2) PASSED (0 violations)`（核心生产代码 0 panic / unwrap / expect）。
  2. `python scripts/ci/sync_versions.py --check`：`VERSION SYNC OK: all 5 manifests == 0.45.0 (strict v0.x verified)`。
  3. `cargo test --workspace --jobs 2`（`molforge-core`）：`116/116` 全通过（0 failed）。
  4. `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`（`molforge-core`）：0 warnings / 0 errors。
  5. `npm.cmd run typecheck`（`desktop`）：exit 0。
  6. `npm.cmd run lint`（`desktop`）：0 errors / 0 warnings。
  7. `npm.cmd test`（`desktop`）：`9/9` 测试文件、`89/89` 用例通过（`code_mode_console.test.tsx` `41/41`），0 `act(...)` 警告。
  8. `npm.cmd run build`（`desktop`）：生产构建成功（`index-DIVpOz7d.js` 76.50 kB / gzip 23.34 kB；`AiCopilotLayer-5GS4JYZZ.js` 45.56 kB / gzip 13.19 kB；`OpvPipelineModal-GqyE9y9z.js` 63.92 kB / gzip 16.66 kB）。
- **Sprint 37 候选方向**：
  1. **OPV Pipeline Modal 渐进式模块化拆分（`OpvPipelineModal.tsx`）**：将 Bundle 校验结果面板（含 fail-closed 失败汇总与 Markdown/JSON 复制）抽离为独立子组件，降低 `OpvPipelineModal.tsx`（~1,447 行）复杂度。
  2. **HTTP 鉴权写接口安全回归补强（`eval_mcp_security_v026.rs`）**：5:06 AM `codex-cli` 配额恢复后，委派补充其余 OPV/文件写接口的 fail-closed 鉴权与路径安全回归测试。
  3. **Code Mode API 目录面板抽离（`CodeModeApiCatalogPanel.tsx`）**：继续从 `CodeModeConsole.tsx` 抽离可搜索 API 目录与签名插入面板，将主控组件进一步收口至状态编排层。

## 40. Sprint 37 记录（v0.45.0，2027-01-01）

- **主攻短板（单一垂直切片）**：推进 `OpvPipelineModal.tsx`（~1,447 行）渐进式模块化拆分，将 SHA-256 溯源包核验结果面板（状态横幅、Schema 标签、fail-closed 失败汇总卡片、错误标签分类及 Markdown/JSON 一键复制）与 `classifyBundleErrorTag` / `formatBundleVerificationMarkdown` 抽离至既有 `desktop/src/components/editor/opv/` 子目录中的独立强类型子组件 `OpvBundleVerifyPanel.tsx`。
- **执行分工**：检测到本机另一工作区（`molnova`）正在运行 `codex-cli` 后台任务，为严格遵守本地串行避让与零争用原则，本轮由总管直接完成最小原子抽离与全套 8 项独立门禁验收。
- **核心改动**：
  - 新增 `desktop/src/components/editor/opv/OpvBundleVerifyPanel.tsx`（6,547 bytes）：导出 `classifyBundleErrorTag`、`formatBundleVerificationMarkdown`、`OpvBundleVerifyPanelProps` 与 `OpvBundleVerifyPanel`。
  - 重构 `desktop/src/components/editor/OpvPipelineModal.tsx`（63.5 kB -> 55.8 kB，缩减约 150 行）：保留 `export { formatBundleVerificationMarkdown }` 向下兼容导出，并将原内联核验结果卡片替换为 `<OpvBundleVerifyPanel ... />`。
  - 更新 `CHANGELOG.md` 并追加本 Playbook 记录。
- **全套 8 项外层独立门禁结果（全部 PASS）**：
  1. `python scripts/ci/verify_architecture_gates.py`：`ARCHITECTURE GATE (P2) PASSED (0 violations)`。
  2. `python scripts/ci/sync_versions.py --check`：`VERSION SYNC OK: all 5 manifests == 0.45.0 (strict v0.x verified)`。
  3. `cargo test --workspace --jobs 2`（`molforge-core`）：`116/116` 全通过（0 failed）。
  4. `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`（`molforge-core`）：0 warnings / 0 errors。
  5. `npm.cmd run typecheck`（`desktop`）：exit 0。
  6. `npm.cmd run lint`（`desktop`）：0 errors / 0 warnings。
  7. `npm.cmd test`（`desktop`）：`9/9` 测试文件、`89/89` 用例通过（`opv_bundle_verify.test.tsx` `9/9`），0 `act(...)` 警告。
  8. `npm.cmd run build`（`desktop`）：生产构建成功（`index-Bokdhbrj.js` 76.50 kB / gzip 23.34 kB；`OpvPipelineModal-Dfh78_qO.js` 64.01 kB / gzip 16.81 kB；`AiCopilotLayer-DYCzQCeL.js` 45.56 kB / gzip 13.19 kB）。
- **Sprint 38 候选方向**：
  1. **HTTP 鉴权写接口安全回归补强（`eval_mcp_security_v026.rs`）**：在 `codex-cli` 空闲窗口委派补充其余 OPV / 文件写接口的 fail-closed 鉴权与路径安全回归测试。
  2. **Code Mode API 目录面板抽离（`CodeModeApiCatalogPanel.tsx`）**：继续从 `CodeModeConsole.tsx` 抽离可搜索 API 目录与签名插入面板，使主控组件进一步收口至状态编排层。
  3. **OPV 文献识图 & 视觉 Diff 面板抽离（`OpvVisualVerifyPanel.tsx`）**：延续 `desktop/src/components/editor/opv/` 子组件规范，将 `OpvPipelineModal.tsx` Tab 1 抽离独立。

## 41. Sprint 38 记录（v0.45.0，2027-01-01）

- **主攻短板（单一垂直切片）**：补强 OPV HTTP 写接口（`/api/opv/import_itp`、`/api/opv/refine_itp`、`/api/opv/batch_ingest`）的端到端安全回归覆盖，并在实测中发现并修复了生产代码 `parse_external_itp` 对 Unix 绝对路径与 UNC/反斜杠根路径 `#include` 漏防的真实安全缺陷。
- **执行分工**：由 `codex-cli`（`gpt-5.6-luna`）于本地空闲窗口独立实现并自检通过，总管逐行审查生产 diff 并独立补跑全套 8 项外层门禁验收。
- **核心改动**：
  - 加固 `molforge-core/crates/molforge-core/src/opv_forcefield.rs`（`parse_external_itp`）：剥离 `#include` 前缀与引号/尖括号后，统一拦截 Unix 绝对路径（`/...`）、UNC/反斜杠根路径（`\...`）、Windows 盘符路径（`C:...`）及目录遍历（`..`），保持生产代码零 `unwrap`/`expect`/`panic!`。
  - 扩充 `molforge-core/crates/molforge-server/tests/eval_mcp_security_v026.rs`（+2 项集成测试，`21 -> 23`，Rust 工作区 `116 -> 118`）：新增 `http_opv_import_and_refine_itp_enforce_auth_and_reject_unsafe_includes` 与 `http_opv_batch_ingest_enforces_auth_and_fail_closed_validation`，覆盖 401 鉴权、400 畸形载荷 fail-closed、危险 `#include` 拦截与合法载荷鉴权往返。
  - 更新 `CHANGELOG.md` 并追加本 Playbook 记录。
- **全套 8 项外层独立门禁结果（全部 PASS）**：
  1. `python scripts/ci/verify_architecture_gates.py`：`ARCHITECTURE GATE (P2) PASSED (0 violations)`。
  2. `python scripts/ci/sync_versions.py --check`：`VERSION SYNC OK: all 5 manifests == 0.45.0 (strict v0.x verified)`。
  3. `cargo test --workspace --jobs 2`（`molforge-core`）：`118/118` 全通过（0 failed；`eval_mcp_security_v026` `23/23`）。
  4. `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`（`molforge-core`）：0 warnings / 0 errors。
  5. `npm.cmd run typecheck`（`desktop`）：exit 0。
  6. `npm.cmd run lint`（`desktop`）：0 errors / 0 warnings。
  7. `npm.cmd test`（`desktop`）：`9/9` 测试文件、`89/89` 用例通过，0 `act(...)` 警告。
  8. `npm.cmd run build`（`desktop`）：生产构建成功（`index-Bokdhbrj.js` 76.50 kB / gzip 23.34 kB；`OpvPipelineModal-Dfh78_qO.js` 64.01 kB / gzip 16.81 kB；`AiCopilotLayer-DYCzQCeL.js` 45.56 kB / gzip 13.19 kB）。
- **Sprint 39 候选方向**：
  1. **Code Mode API 目录面板抽离（`CodeModeApiCatalogPanel.tsx`）**：继续从 `CodeModeConsole.tsx` 抽离可搜索 API 目录与签名插入面板，使主控组件进一步收口至状态编排层。
  2. **OPV 文献识图 & 视觉 Diff 面板抽离（`OpvVisualVerifyPanel.tsx`）**：延续 `desktop/src/components/editor/opv/` 子组件规范，将 `OpvPipelineModal.tsx` Tab 1 抽离独立。
  3. **其余 OPV HTTP 端点安全回归补强（`eval_mcp_security_v026.rs`）**：覆盖 `/api/opv/ocsr_extract`、`/api/opv/build_evap_slab_3d` 与 `/api/opv/lake/*` 的鉴权与畸形载荷 fail-closed 防护。

## 42. Sprint 39 记录（v0.45.0，2027-01-01）
- **目标与范围**：补齐 OPV OCSR 提取（`/api/opv/ocsr_extract`）、气相沉积界面 3D 构建（`/api/opv/build_evap_slab_3d`）及 OPV 数据湖（`/api/opv/lake/{status,search,load,screen}`）端点的 HTTP 鉴权与 fail-closed 安全回归测试。
- **执行分工**：本轮原计划派发 `codex-cli`，但因滚动配额触顶（提示 11:13 AM 恢复），按编排降级策略切换为编排总管直接实现并独立验收全量 8 项外部门禁。
- **核心改动**：
  - `molforge-core/crates/molforge-server/tests/eval_mcp_security_v026.rs`：
    - 新增 `http_get_with_status` 辅助函数；
    - 新增 `http_opv_ocsr_and_evap_slab_enforce_auth_and_fail_closed_validation`：验证 `/api/opv/ocsr_extract` 的未鉴权 `401`、畸形 JSON `400`、危险 `image_path`（目录穿越 `../escape.png`、非图片扩展名 `C:\tmp\evil.exe`/`C:\tmp\secret.env`、不存在的系统路径 `C:\Windows\System32\calc.png`、含 NUL 字节）拒绝及合法 `manual_smiles` 的 `200` 响应；验证 `/api/opv/build_evap_slab_3d` 的未鉴权 `401`、畸形 JSON `400`、非法 `acceptor_xyz`/`guest_xyz` 的 `400` fail-closed 拦截及合法 slab 构建的 `200` 响应；
    - 新增 `http_opv_lake_endpoints_enforce_auth_and_fail_closed_validation`：验证 `GET /api/opv/lake/status`、`POST /api/opv/lake/search`、`POST /api/opv/lake/load`、`POST /api/opv/lake/screen` 的未鉴权 `401`、畸形/非法载荷 `400` 及合法鉴权 `200` 响应。
  - `CHANGELOG.md`：在 `v0.45.0` 的 `Rust Core & Server Security` 节追加 Sprint 39 变更记录（严格锁定 `0.45.0`）。
- **独立门禁验收（8/8 全绿）**：
  1. `python scripts/ci/verify_architecture_gates.py` -> PASS（0 violations，`2.76s`）
  2. `python scripts/ci/sync_versions.py --check` -> PASS（5 处清单均为 `0.45.0`，`0.15s`）
  3. `cargo test --workspace --jobs 2` -> PASS（`120/120`，其中 `eval_mcp_security_v026` `23 -> 25`，`19.67s`）
  4. `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings` -> PASS（0 warnings，`4.03s`）
  5. `desktop`: `npm.cmd run typecheck` -> PASS（`14.53s`）
  6. `desktop`: `npm.cmd run lint` -> PASS（0 warnings，`20.96s`）
  7. `desktop`: `npm.cmd test` -> PASS（`9/9` 文件、`89/89` 用例、0 `act(...)` 警告，`20.92s`）
  8. `desktop`: `npm.cmd run build` -> PASS（Electron + Vite 生产构建完成，`12.31s`）
- **Sprint 40 候选切片**：
  1. **前端组件拆分（`CodeModeConsole.tsx`）**：拆出 `desktop/src/components/common/CodeModeApiCatalogPanel.tsx`，继续降低 `CodeModeConsole.tsx`（当前 `41.0 kB`）的认知复杂度与单文件体积。
  2. **前端组件拆分（`OpvPipelineModal.tsx`）**：拆出 Tab 1 对应的 `desktop/src/components/editor/opv/OpvVisualVerifyPanel.tsx`，将 `OpvPipelineModal.tsx`（当前 `55.8 kB`）进一步瘦身。
  3. **其余 OPV HTTP 端点安全回归补强（待 `codex-cli` 11:13 AM 配额恢复后）**：在 `eval_mcp_security_v026.rs` 补齐 `/api/opv/export_molecule`、`/api/opv/import_molecule`、`/api/opv/build_dimer_3d`、`/api/opv/build_blend_box_3d`、`/api/opv/qc_couplings` 与 `/api/opv/fit_dihedral_rb` 的鉴权与畸形载荷回归覆盖。

## 43. Sprint 40 记录（v0.45.0，2027-01-01）
- **目标与范围**：将 `CodeModeConsole.tsx` 中耦合度最高的 API Catalog 面板（搜索与分类过滤、宿主函数列表、参数化调用配置表单、多行参数拖拽/文件加载与实时调用预览/插入/运行）独立拆分为 `CodeModeApiCatalogPanel.tsx`，并补齐独立单元与组件回归测试。
- **执行分工**：当前时间（10:38 AM）早于 `codex-cli` 配额恢复时间（11:13 AM），为避免配额报错浪费轮次，由编排总管直接完成垂直切片重构、单元测试编写与全量 8 项外部门禁验收。
- **核心改动**：
  - `desktop/src/components/common/CodeModeApiCatalogPanel.tsx`（新增，19.2 kB）：承载 `CODE_MODE_CATALOG_CATEGORIES`、`functionCallTemplate` 及完整自包含的 `CodeModeApiCatalogPanel` 组件（保持卸载前筛选/配置状态持久化与全部 ARIA/无障碍语义一致）。
  - `desktop/src/components/common/CodeModeConsole.tsx`：移除 7 个目录面板内部 state、10 个专属事件处理器与 240+ 行内联 JSX，单文件体积由 `41.0 kB`（1080 行）降至 `22.6 kB`（约减重 45%）。
  - `desktop/tests/code_mode_api_catalog_panel.test.tsx`（新增）：补充 4 组独立测试，覆盖 `functionCallTemplate` 签名解析边界、离线兜底渲染、分类筛选与 `onInsertSnippet`/`onRunCall` 回调，以及运行态 `Run Call` 按钮禁用保护。
  - `CHANGELOG.md`：在 `v0.45.0` 的 `Desktop Code Mode` 节记录本轮模块化拆分与测试增量（严格锁定 `0.45.0`）。
- **独立门禁验收（8/8 全绿）**：
  1. `python scripts/ci/verify_architecture_gates.py` -> PASS（0 violations，`2.18s`）
  2. `python scripts/ci/sync_versions.py --check` -> PASS（5 处清单均为 `0.45.0`，`0.24s`）
  3. `cargo test --workspace --jobs 2` -> PASS（`120/120`，`17.70s`）
  4. `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings` -> PASS（0 warnings，`0.31s`）
  5. `desktop`: `npm.cmd run typecheck` -> PASS（`6.13s`）
  6. `desktop`: `npm.cmd run lint` -> PASS（0 warnings，`11.78s`）
  7. `desktop`: `npm.cmd test` -> PASS（`10/10` 文件、`93/93` 用例、0 `act(...)` 警告，`20.55s`）
  8. `desktop`: `npm.cmd run build` -> PASS（Electron + Vite 生产构建完成，`12.97s`）
- **Sprint 41 候选切片**：
  1. **其余 OPV HTTP 端点安全回归补强（`codex-cli` 11:13 AM 配额恢复后优先派发）**：在 `eval_mcp_security_v026.rs` 补齐 `/api/opv/export_molecule`、`/api/opv/import_molecule`、`/api/opv/build_dimer_3d`、`/api/opv/build_blend_box_3d`、`/api/opv/qc_couplings` 与 `/api/opv/fit_dihedral_rb` 的鉴权与畸形载荷回归测试。
  2. **前端组件拆分（`OpvPipelineModal.tsx`）**：拆出 Tab 1 对应的 `desktop/src/components/editor/opv/OpvVisualVerifyPanel.tsx`，继续压缩 `OpvPipelineModal.tsx`（当前 `55.8 kB`）。
  3. **桌面端 `AnalysisView.tsx` / `EditorView.tsx` 热点模块治理**：排查高体积视图中的独立面板与纯逻辑提取机会。

## 44. Sprint 41 记录（v0.45.0，2027-01-01）
- **目标与范围**：补齐剩余 6 个 OPV HTTP 路由（`/api/opv/export_molecule`、`/api/opv/import_molecule`、`/api/opv/build_dimer_3d`、`/api/opv/build_blend_box_3d`、`/api/opv/qc_couplings`、`/api/opv/fit_dihedral_rb`）的鉴权与 fail-closed 安全回归测试，并审计路由层输入校验漏洞。
- **执行分工**：由 `codex-cli`（`gpt-5.6-luna`）完成路由安全审计、生产边界修复与集成测试编写；编排总管复核 diff 并独立跑通全部 8 项外部门禁后提交。
- **核心改动**：
  - `molforge-core/crates/molforge-server/src/routes/analysis.rs`：修复真实边界缺陷——`POST /api/opv/build_dimer_3d` 增加 `!d_pi.is_finite() || d_pi < 0.0` 防护，对负数或非有限 `d_pi_ang` 直接 fail-closed 返回 HTTP `400`（保持生产零 panic）。
  - `molforge-core/crates/molforge-server/tests/eval_mcp_security_v026.rs`：新增 3 组端到端安全集成测试（`http_opv_molecule_routes_enforce_auth_and_roundtrip_contracts`、`http_opv_3d_build_routes_reject_invalid_xyz_and_extreme_counts`、`http_opv_qc_and_dihedral_routes_fail_closed_and_return_structured_results`，`eval_mcp_security_v026` `25 -> 28`，Rust 工作区测试 `120 -> 123`），验证全部 6 个路由的未鉴权 `401`、畸形/越界输入 `4xx` 拦截及合法鉴权 `200`/结构化响应。
  - `CHANGELOG.md`：在 `v0.45.0` 的 `Rust Core & Server Security` 节记录 Sprint 41 修复与测试覆盖增量（严格锁定 `0.45.0`）。
- **独立门禁验收（8/8 全绿）**：
  1. `python scripts/ci/verify_architecture_gates.py` -> PASS（0 violations，`2.33s`）
  2. `python scripts/ci/sync_versions.py --check` -> PASS（5 处清单均为 `0.45.0`，`0.17s`）
  3. `cargo test --workspace --jobs 2` -> PASS（`123/123`，其中 `eval_mcp_security_v026` `28/28`，`38.57s`）
  4. `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings` -> PASS（0 warnings，`0.42s`）
  5. `desktop`: `npm.cmd run typecheck` -> PASS（`10.82s`）
  6. `desktop`: `npm.cmd run lint` -> PASS（0 warnings，`15.21s`）
  7. `desktop`: `npm.cmd test` -> PASS（`10/10` 文件、`93/93` 用例、0 `act(...)` 警告，`22.37s`）
  8. `desktop`: `npm.cmd run build` -> PASS（Electron + Vite 生产构建完成，`13.72s`）
- **Sprint 42 候选切片**：
  1. **前端组件拆分（`OpvPipelineModal.tsx`）**：拆出 Tab 1 对应的 `desktop/src/components/editor/opv/OpvVisualVerifyPanel.tsx`（及对应隔离单元测试），将 `OpvPipelineModal.tsx`（当前 `55.8 kB`）进一步瘦身。
  2. **非 OPV 核心 HTTP 路由安全回归审计**：对 `routes/molecule.rs`、`routes/io.rs` 或 `routes/workflow.rs` 关键写入/导出端点补齐 HTTP 鉴权与畸形载荷 fail-closed 覆盖。
  3. **桌面端 `AnalysisView.tsx` / `EditorView.tsx` 热点视图治理**：排查独立子面板与纯工具函数拆分机会。

## 45. Sprint 42 记录（v0.45.0，2027-01-01）

- **本轮闭合缺口**：`desktop/src/components/editor/OpvPipelineModal.tsx` 仍达 `55.8 kB`（1,305 行），其中 Tab 1（`verify`：文献 OCSR / 内置 OPV 母核提示、`OSC_AI_Lake` 聚合物 `n=1` 重复单元与三元共聚物表单、2D 视觉核验预览及 `opv.molecule.v1` JSON 导出/导入）耦合了 13 个局部状态与 3 个异步处理器且缺乏独立组件单测。
- **执行角色**：编排总管直接完成垂直切片拆分、受控 `manualSmiles` 跨 Tab 状态同步（保障 Tab 5 MD 导出链路 `source_smiles` 零回退）、独立组件单测补齐与 8 项全量门禁验收。
- **核心改动**：
  1. 新增 `desktop/src/components/editor/opv/OpvVisualVerifyPanel.tsx`（`16.0 kB`），封装 Tab 1 完整左右栏交互与受控 `manualSmiles`/`onManualSmilesChange` 同步接口。
  2. 精简 `desktop/src/components/editor/OpvPipelineModal.tsx`：`55.8 kB`（1,305 行）→ `39.1 kB`（953 行，缩减约 **30%**），移除冗余状态、处理器与未使用图标导入。
  3. 新增 `desktop/tests/opv_visual_verify_panel.test.tsx`（4 项 Vitest 组件测试），覆盖 `polymerClass` 条件渲染、`molApi.opvOcsrExtract` 预览与 `opv.molecule.v1` 载荷回填、非法 JSON 导入 fail-closed 报错回调及 `busy` 状态按钮禁用。
- **全量外层晋级门禁验证（8/8 通过）**：
  - `python scripts/ci/verify_architecture_gates.py`：`0 violations`
  - `python scripts/ci/sync_versions.py --check`：5 份清单严格锁定 `0.45.0`
  - `cargo test --workspace --jobs 2`：`123/123` 通过
  - `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：0 警告
  - `desktop`：`typecheck`、`lint`、`test`（`11/11` 测试文件，`97/97` 用例，0 `act(...)` 警告）、`build` 全部通过
- **Sprint 43 候选方向**：
  1. **非 OPV 核心 HTTP 路由安全与边界审计**（建议派发 `codex-cli`）：覆盖 `/api/document/*`、`/api/export/*`、`/api/eval` 或插件/工作流路由的鉴权与畸形输入 fail-closed 集成测试。
  2. **`OpvPipelineModal.tsx` Tab 3（3D 二聚体与共混盒 `OpvDimerBlendPanel.tsx`）拆分与单测**：继续将 `OpvPipelineModal.tsx` 瘦身至 30 kB 以内。
  3. **桌面端 `AnalysisView.tsx` / `EditorView.tsx` 热点视图治理**：排查独立子面板与纯工具函数拆分机会。

## 46. Sprint 43 记录（v0.45.0，2027-01-01）

- **本轮闭合缺口**：此前多轮安全回归已覆盖全部 `/api/opv/*` 端点，但核心文档与项目 HTTP 路由（`molforge-core/crates/molforge-server/src/routes/document.rs`：`/api/open`、`/api/export`、`/api/project/{export,import}_mforge_bytes`、`/api/project/{save,open}_mforge`、`/api/build/{preset,smiles}`）尚缺端到端 HTTP 鉴权与 fail-closed 边界回归测试；实测发现 `POST /api/open` 在内联 `content` / `content_base64` 模式下绕过了路径与扩展名白名单校验。
- **执行角色**：`codex-cli` 负责聚焦安全回归实现与真实漏洞修复，编排总管独立审阅生产 diff（验证 Desktop 客户端调用路径零破坏）并完成全部 8 项外层晋级门禁验收与本地原子提交。
- **核心改动**：
  1. 修复 `molforge-core/crates/molforge-server/src/routes/document.rs` 真实安全缺口：新增 `validate_inline_document_path`，对 `POST /api/open` 内联 `content`/`content_base64` 载荷强制校验非空、无 NUL 字节、相对路径无 `..` 穿越及 26 种允许扩展名白名单，违规时 fail-closed 返回 HTTP `400`（零 `.unwrap()`/`.expect()`/`panic!`）。
  2. 在 `molforge-core/crates/molforge-server/tests/eval_mcp_security_v026.rs` 新增 3 项 HTTP 安全集成测试（`28 -> 31`，Rust 全工作区 `123 -> 126`）：
     - `http_document_open_and_export_enforce_auth_path_safety_and_roundtrip`
     - `http_project_mforge_routes_enforce_auth_extension_safety_and_roundtrip`
     - `http_build_preset_and_smiles_enforce_auth_and_fail_closed_validation`
- **全量外层晋级门禁验证（8/8 通过）**：
  - `python scripts/ci/verify_architecture_gates.py`：`0 violations`
  - `python scripts/ci/sync_versions.py --check`：5 份清单严格锁定 `0.45.0`
  - `cargo test --workspace --jobs 2`：**`126/126` 通过**（+3）
  - `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：0 警告
  - `desktop`：`typecheck`、`lint`、`test`（`11/11` 测试文件，`97/97` 用例，0 `act(...)` 警告）、`build` 全部通过
- **Sprint 44 候选方向**：
  1. **`OpvPipelineModal.tsx` Tab 3（3D 二聚体与共混盒 `OpvDimerBlendPanel.tsx`）拆分与单测**：继续将 `OpvPipelineModal.tsx` 从 `39.1 kB` 压缩至 `30 kB` 以内。
  2. **`routes/edit.rs` & `routes/workspace.rs` HTTP 安全与边界回归审计**（可派发 `codex-cli`）：覆盖 `/api/eval`、`/api/hub/*`、`/api/workflow/*` 及编辑指令路由的鉴权与畸形输入 fail-closed 边界。
  3. **桌面端 `AnalysisView.tsx` / `EditorView.tsx` 热点视图治理**：排查独立子面板与纯工具函数拆分机会。

## 47. Sprint 44 记录（v0.45.0，2027-01-01）

- **本轮闭合缺口**：`desktop/src/components/editor/OpvPipelineModal.tsx` 在 Sprint 42 拆出 Tab 1 后仍达 `39.1 kB`，其中 Tab 3（`builder3d`：3D Face-on π-π 堆积二聚体与周期性给受体共混盒构建器）内联耦合了 12 个局部状态、2 个异步任务处理器及约 165 行表单/报告 JSX，且缺乏独立组件测试。
- **执行角色**：鉴于本机其他工作区存在活跃后台任务，由编排总管直接完成轻量化垂直切片拆分、独立 Vitest 组件单测补齐与全量 8 项晋级门禁验收，避免本地资源争用。
- **核心改动**：
  1. 新增 `desktop/src/components/editor/opv/OpvDimerBlendPanel.tsx`（`9.4 kB`），完整封装二聚体与周期性共混盒表单、异步调用及视口布局切换回调（`split` / `3d`）。
  2. 精简 `desktop/src/components/editor/OpvPipelineModal.tsx`：`39.1 kB` → **`29.3 kB`**（进一步缩减约 **25%**，较初始 `63.5 kB` 累计瘦身超 **53%**），移除 12 个内联状态与 2 个处理器。
  3. 新增 `desktop/tests/opv_dimer_blend_panel.test.tsx`（4 项 Vitest 组件测试），覆盖二聚体构建 + `split` 视口切换、周期共混盒构建 + `3d` 视口切换、异常上报 + `busy` 复位及 `busy` 状态按钮禁用（Desktop 单测突破百例：**`97 -> 101`**，`12/12` 文件，0 `act(...)` 警告）。
- **全量外层晋级门禁验证（8/8 通过）**：
  - `python scripts/ci/verify_architecture_gates.py`：`0 violations`
  - `python scripts/ci/sync_versions.py --check`：5 份清单严格锁定 `0.45.0`
  - `cargo test --workspace --jobs 2`：`126/126` 通过
  - `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：0 警告
  - `desktop`：`typecheck`、`lint`、`test`（**`12/12` 测试文件，`101/101` 用例，0 `act(...)` 警告**）、`build` 全部通过
- **Sprint 45 候选方向**：
  1. **`routes/edit.rs` & `routes/workspace.rs` HTTP 安全与边界回归审计**（建议待 `codex-cli` 空闲时派发）：覆盖 `/api/eval`、`/api/hub/*`、`/api/workflow/*` 及编辑指令路由的鉴权与畸形输入 fail-closed 边界。
  2. **桌面端 `AnalysisView.tsx` / `EditorView.tsx` 热点视图治理**：排查独立子面板与纯工具函数拆分机会，进一步降低单文件维护复杂度。
  3. **`OpvPipelineModal.tsx` 剩余 Tab 5（多引擎 QC + MD Bundle 编排器）模块化评估**：将剩余 `29.3 kB` 进一步解耦为纯编排壳层。

## 48. Sprint 45 记录（v0.45.0，2027-01-01）

- **本轮闭合缺口**：`molforge-core/crates/molforge-server/src/routes/workspace.rs` 中的高风险工作区 HTTP 路由（AI 偏好设置与对话、引擎配置/核验、技能导入、协作者交付打包、溯源导出与验签）缺乏端到端安全集成测试，且存在多处 fail-closed 与密钥脱敏缺口。
- **执行角色**：`codex-cli`（主实现与安全审计）+ 编排总管（代码逐行复核、全量 8 项外层晋级门禁独立复验、台账追加与本地原子提交）。
- **核心改动**：
  1. `molforge-core/crates/molforge-server/src/routes/workspace.rs` & `src/security.rs`（修复 6 项真实安全隐患，严格保持生产代码零 `.unwrap()`/`.expect()`/`panic!`）：
     - `POST /api/preferences` 与 `POST /api/ai/chat`：校验 `ai_base_url`/`base_url`/`ai_api_key` 类型并在 AI chat 发起前重新校验 `base_url`，封堵 SSRF 配置旁路；`mask_preferences` 将 `ai_api_key` 与兼容字段 `api_key` 均完全脱敏为 `****`（不再泄露首尾字符）。
     - `POST /api/engines/configure`、`POST /api/engines/verify` 与 `POST /api/skills/import`：新增 `validate_skill_source` 拦截路径穿越、绝对路径及 NUL/换行注入，补齐参数类型与空 `engine_id` 的 fail-closed HTTP `400` 校验。
     - `POST /api/delivery/build_package`、`POST /api/provenance/export` 与 `POST /api/provenance/validate`：为输出目录与输入/制品路径接入 `sanitize_disk_dir`/`sanitize_disk_path` 白名单防穿越校验；`provenance/export` 对畸形 JSON 改为返回 HTTP `400`（不再静默回落默认请求）；`provenance/validate` 对无效/篡改溯源包改为 fail-closed HTTP `400`。
  2. `molforge-core/crates/molforge-server/tests/eval_mcp_security_v026.rs`：新增 3 组端到端 HTTP 安全集成测试（`http_workspace_group_a_enforces_auth_ssrf_and_secret_redaction`、`http_workspace_group_b_rejects_unsafe_engine_and_skill_inputs`、`http_workspace_group_c_fails_closed_and_roundtrips_provenance`），安全集成测试 `31 -> 34`，Rust 全量测试 **`126 -> 129`**。
- **全量外层晋级门禁验证（8/8 通过）**：
  - `python scripts/ci/verify_architecture_gates.py`：`0 violations`
  - `python scripts/ci/sync_versions.py --check`：5 份清单严格锁定 `0.45.0`
  - `cargo test --workspace --jobs 2`：**`129/129` 通过**（+3，`eval_mcp_security_v026` `34/34`）
  - `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：0 警告
  - `desktop`：`typecheck`、`lint`、`test`（`12/12` 测试文件，`101/101` 用例，0 `act(...)` 警告）、`build`（主入口 `index-BVk1mbtr.js` `76.50 kB` / gzip `23.34 kB`）全部通过
- **Sprint 46 候选方向**：
  1. **`routes/edit.rs`（28.1 kB）HTTP 安全与编辑指令边界审计**（建议派发 `codex-cli`）：覆盖分子编辑、原子/键变更、构象/几何操作与撤销/重做路由的鉴权、越界索引、NaN/Inf 坐标与畸形输入 fail-closed 边界。
  2. **`routes/workspace.rs` 剩余路由（`/api/jobs/*`、`/api/hub/*`、`/api/workflows/*`、`/api/ai/eval`）HTTP 安全边界补齐**。
  3. **桌面端 `OpvPipelineModal.tsx` 剩余 Tab 5 或 `AnalysisView.tsx` / `EditorView.tsx` 热点视图模块化拆分**。

## 49. Sprint 46 记录（v0.45.0，2027-01-01）

- **本轮闭合缺口**：`desktop/src/components/editor/OpvPipelineModal.tsx` 虽已拆出前 5 个子面板，但最后一个标签页（Tab 6：9 引擎统一量子化学输入卡编排、`dynamol.run_bundle.v1` 导出与 MolNova/WaveCraft/CalChem 生态移交）仍以 300+ 行 JSX 与 12 个局部状态/5 个异步处理器耦合在壳层内（总大小 `29.3 kB`），缺少独立组件单测。
- **执行角色**：鉴于本机其他工作区存在活跃 `codex` 任务，为避免资源争用由编排总管直接完成垂直切片拆分、独立 Vitest 单测补齐与全量 8 项晋级门禁独立验收。
- **核心改动**：
  1. 新增 `desktop/src/components/editor/opv/OpvOrchestratorPanel.tsx`（`20.3 kB`），完整封装 9 引擎量化输入卡预览/下载、MD Bundle 导出、SHA-256 核验与历史目录持久化工具、以及跨生态移交面板，并通过受控 `mdOutDir`/`mdEngine` 保持与 Tab 4（蒸发薄膜）和 Tab 5（QC 力场）的跨标签同步。
  2. 精简 `desktop/src/components/editor/OpvPipelineModal.tsx`：`29.3 kB` → **`8.75 kB`**（缩减 **70%**，较初始 `63.5 kB` 累计瘦身超 **86%**），正式收敛为纯 6 标签编排壳层，并完整保留既有导出符号兼容 `opv_bundle_verify.test.tsx`。
  3. 新增 `desktop/tests/opv_orchestrator_panel.test.tsx`（4 项 Vitest 组件测试），覆盖 9 引擎输入卡预览与 `busy` 复位、带蒸发/力场参数的 `dynamol.run_bundle.v1` 导出与 SHA-256 链展示、空目录 fail-closed 拦截及 MolNova 生态移交命令展示（Desktop 单测 **`101 -> 105`**，`13/13` 文件，0 `act(...)` 警告）。
- **全量外层晋级门禁验证（8/8 通过）**：
  - `python scripts/ci/verify_architecture_gates.py`：`0 violations`
  - `python scripts/ci/sync_versions.py --check`：5 份清单严格锁定 `0.45.0`
  - `cargo test --workspace --jobs 2`：`129/129` 通过
  - `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：0 警告
  - `desktop`：`typecheck`、`lint`、`test`（**`13/13` 测试文件，`105/105` 用例，0 `act(...)` 警告**）、`build`（主入口 `index-DSdcKMTf.js` `76.50 kB` / gzip `23.35 kB`）全部通过
- **Sprint 47 候选方向**：
  1. **`routes/edit.rs`（28.1 kB）HTTP 安全与编辑指令边界审计**（待本机 `codex-cli` 空闲时派发）：覆盖分子编辑、原子/键变更、构象/几何操作与撤销/重做路由的鉴权、越界索引、NaN/Inf 坐标与畸形输入 fail-closed 边界。
  2. **`routes/workspace.rs` 剩余路由（`/api/jobs/*`、`/api/hub/*`、`/api/workflows/*`、`/api/ai/eval`）HTTP 安全边界补齐**。
  3. **桌面端 `AnalysisView.tsx` / `EditorView.tsx` 热点视图模块化拆分与 Vitest 回归覆盖**。

## 50. Sprint 47 记录（v0.45.0，2027-01-01）

- **本轮闭合缺口**：`molforge-core/crates/molforge-server/src/routes/edit.rs`（23 个交互式分子编辑 HTTP 接口）此前完全缺乏端到端安全集成测试，且多处存在无界坐标、整数截断绕过（`as u32`/`as u8`）、未知元素静默回落碳原子、自键/超大环链 DoS 与越界原子 ID 静默处理等边界隐患。
- **执行角色**：`codex-cli`（安全审计、路由边界修复与 3 组集成测试实现）+ 编排总管（代码逐行复核、全量 8 项外层晋级门禁独立复验、台账追加与本地原子提交）。
- **核心改动**：
  1. `molforge-core/crates/molforge-server/src/routes/edit.rs`（严格保持生产代码零 `.unwrap()`/`.expect()`/`panic!`）：
     - **有限坐标与几何边界**：新增 `finite_coordinate`（`|v| <= 1.0e6`）、`parse_vec2` / `parse_object_vec2` / `parse_edit_vec3`，在 `add_atom`、`move_atom`、`move_atoms_2d`、`add_ring`、`add_chain`、`duplicate_selection` 全面拦截 `NaN`/`Infinity`/超界坐标并返回 HTTP `400`。
     - **严格整数与元素校验**：以 `u32::try_from` / `i32::try_from` 替换有损 `as u32`/`as u8` 截断；新增 `parse_element` 校验元素周期表存在性，拒绝非法符号或未知原子序数（不再静默回落 `Z=6`）。
     - **防 DoS 与拓扑完整性**：`add_bond` 禁止自键（`a == b`）并限定键级 `1..=3`；`add_ring` 限定环大小 `3..=8`；`add_chain` 限定链长 `1..=64` 与键长 `0.2..=1.0e4`；`delete_atoms`、`move_atoms_2d`、`duplicate_selection` 拦截越界原子 ID；`set_charge_spin` 限定电荷 `[-100, 100]` 与自旋多重度 `[1, 32]`。
  2. `molforge-core/crates/molforge-server/tests/eval_mcp_security_v026.rs`：新增 3 组端到端 HTTP 安全集成测试（`http_edit_group_a_fails_closed_and_roundtrips_authenticated_geometry`、`http_edit_group_b_rejects_boundary_bonds_and_extreme_growth`、`http_edit_group_c_fails_closed_and_preserves_undo_redo_integrity`），安全集成测试 `34 -> 37`，Rust 全量测试 **`129 -> 132`**。
- **全量外层晋级门禁验证（8/8 通过）**：
  - `python scripts/ci/verify_architecture_gates.py`：`0 violations`
  - `python scripts/ci/sync_versions.py --check`：5 份清单严格锁定 `0.45.0`
  - `cargo test --workspace --jobs 2`：**`132/132` 通过**（+3，`eval_mcp_security_v026` `37/37`）
  - `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：0 警告
  - `desktop`：`typecheck`、`lint`、`test`（`13/13` 测试文件，`105/105` 用例，0 `act(...)` 警告）、`build`（主入口 `index-DSdcKMTf.js` `76.50 kB` / gzip `23.35 kB`）全部通过
- **Sprint 48 候选方向**：
  1. **`routes/workspace.rs` 剩余路由（`/api/jobs/*`、`/api/hub/*`、`/api/workflows/*`、`/api/ai/eval`）HTTP 安全边界审计与集成测试补齐**（实现 `molforge-server` 全量 4 大路由模块 100% HTTP 安全回归覆盖）。
  2. **桌面端 `AnalysisView.tsx`（`41.8 kB`）热点视图模块化拆分与独立 Vitest 单测覆盖**。
  3. **桌面端 `EditorView.tsx` 热点逻辑抽离与回归单测补充**。

## 51. Sprint 48 记录（v0.45.0，2027-01-01）

- **本轮闭合缺口**：完成 `molforge-server` 全部 4 大路由模块（`analysis.rs`、`document.rs`、`edit.rs`、`workspace.rs`）的 **100% HTTP 安全回归覆盖**——审计并加固 `routes/workspace.rs` 剩余未覆盖路由（`/api/jobs/*`、`/api/engines/{status,diagnose}`、`/api/hub/*`、`/api/workflows/*`、`/api/ai/{plan_workflow,eval,doctor}`）以及全局 HTTP 请求体读取边界。
- **执行角色**：`codex-cli`（安全边界审计、生产代码加固与 3 组端到端集成测试实现）+ 编排总管（diff 逐行复核、全量 8 项外层晋级门禁独立复验、台账追加与本地原子提交）。
- **核心改动**：
  1. `molforge-core/crates/molforge-server/src/state.rs`（严格保持生产代码零 `.unwrap()`/`.expect()`/`panic!`）：
     - 新增全局 HTTP JSON 请求体上限 `MAX_HTTP_JSON_BYTES`（`16 MiB`），在 `read_bytes` 中通过 `.take((MAX_HTTP_JSON_BYTES + 1) as u64)` 阻断超大载荷 OOM/DoS，超限 fail-closed 返回 HTTP `400`。
  2. `molforge-core/crates/molforge-server/src/routes/workspace.rs`：
     - 新增 `require_object`、`validated_text`、`validated_identifier` 与 `validate_hub_id`，统一拦截非对象载荷、空值、超长字符串、NUL/控制字符及路径遍历（`/`、`\`、`..`）。
     - `POST /api/jobs/submit` 强制校验白名单 `VALID_JOB_KINDS`、`label`/`params` 结构与 `params.input_file` 路径白名单；`POST /api/jobs/cancel` 严格校验非空 `job_id`。
     - `GET /api/hub/resources` 限制查询参数长度与控制字符；`POST /api/hub/{favorite,pin,install,uninstall_impact}` 先核验资源真实存在，未知资源返回 HTTP `404`、不可安装资源返回 HTTP `400`。
     - `POST /api/workflows/run` 校验 `workflow_id`、`approved` 布尔类型与 `params` 对象结构；`POST /api/ai/plan_workflow` 与 `POST /api/ai/eval` 校验 `query`/`script` 长度边界与 `max_operations` 无符号整数类型。
  3. `molforge-core/crates/molforge-server/tests/eval_mcp_security_v026.rs`：新增 3 组端到端 HTTP 安全集成测试（`http_workspace_group_a_jobs_and_engine_diagnostics_are_fail_closed`、`http_workspace_group_b_hub_and_workflows_reject_unsafe_ids`、`http_workspace_group_c_ai_plan_eval_and_doctor_are_fail_closed`），安全集成测试 `37 -> 40`，Rust 全量测试 **`132 -> 135`**。
- **全量外层晋级门禁验证（8/8 通过）**：
  - `python scripts/ci/verify_architecture_gates.py`：`0 violations`
  - `python scripts/ci/sync_versions.py --check`：5 份清单严格锁定 `0.45.0`
  - `cargo test --workspace --jobs 2`：**`135/135` 通过**（+3，`eval_mcp_security_v026` `40/40`）
  - `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：0 警告
  - `desktop`：`typecheck`、`lint`、`test`（`13/13` 测试文件，`105/105` 用例，0 `act(...)` 警告）、`build`（主入口 `index-DSdcKMTf.js` `76.50 kB` / gzip `23.35 kB`）全部通过
- **Sprint 49 候选方向**：
  1. **桌面端 `AnalysisView.tsx`（`41.8 kB`）热点视图模块化拆分与独立 Vitest 单测覆盖**：抽离核心分析卡片/结果渲染子组件，压降主视图复杂度并补充前端回归覆盖。
  2. **桌面端 `EditorView.tsx`（chunk `163.5 kB`）热点逻辑抽离与回归单测补充**。
  3. **`molforge-server` HTTP 超大载荷（>16 MiB）与路由级边界补充测试 / `molforge-core` 性能热点基准梳理**。

## 52. Sprint 49 记录（v0.45.0，2027-01-02）

- **本轮闭合缺口**：`desktop/src/views/AnalysisView.tsx`（887 行、`41.8 kB`）内联了 5 引擎科学计算控制台（CalChem / GFN2-xTB / ORCA-Gaussian / Multiwfn / GROMACS）的 10 余个局部状态、异步执行处理器与结果面板，单文件耦合度高且缺乏独立组件回归单测。
- **执行角色**：`codex-cli`（5 引擎控制台垂直切片抽离与 4 项 Vitest 组件测试实现）+ 编排总管（清理冗余操作日志、逐行复核 diff、独立复验全量 8 项外层晋级门禁、台账追加与本地原子提交）。
- **核心改动**：
  1. 新增 `desktop/src/components/analysis/EngineWorkbenchPanel.tsx`（250 行、`14.1 kB`）：以强类型回调接口封装 CalChem 从头算、GFN2-xTB 优化、ORCA/Gaussian 后台队列、Multiwfn 波函数分析与 GROMACS MD 脚本生成 5 大标签页，完整保留既有 `data-testid`、可用性指示灯、store 写回与报错通知行为。
  2. 精简 `desktop/src/views/AnalysisView.tsx`：`887 行` → **`594 行`**（缩减 **293 行 / 33.0%**，移除 10 个已下沉局部状态与冗余导入），主视图进一步收敛为分析目录、快捷执行条与结果展示壳层。
  3. 新增 `desktop/tests/engine_workbench_panel.test.tsx`（4 项 Vitest + React Testing Library 组件测试）：覆盖 5 引擎可用性标识与标签切换、CalChem/xTB 实算调用与 `busy` 复位、GROMACS/Multiwfn 结果文件标签切换以及 API 拒绝时的 fail-closed 报错与 `busy` 恢复（Desktop 单测 **`105 -> 109`**，`14/14` 测试文件，0 `act(...)` 警告）。
- **全量外层晋级门禁验证（8/8 通过）**：
  - `python scripts/ci/verify_architecture_gates.py`：`0 violations`
  - `python scripts/ci/sync_versions.py --check`：5 份清单严格锁定 `0.45.0`
  - `cargo test --workspace --jobs 2`：`135/135` 通过（`eval_mcp_security_v026` `40/40`）
  - `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：0 警告
  - `desktop`：`typecheck`、`lint`、`test`（**`14/14` 测试文件，`109/109` 用例，0 `act(...)` 警告**）、`build`（主入口 `index-DUxX1vWP.js` `76.50 kB` / gzip `23.35 kB`）全部通过
- **Sprint 50 候选方向**：
  1. **继续收敛 `AnalysisView.tsx`（594 行）**：抽离 Marcus 重组能四点法计算器（`ReorgEnergyCard.tsx`）或可折叠分析目录侧栏（`AnalysisCatalogSidebar.tsx`）并补齐 Vitest 组件单测。
  2. **桌面端 `EditorView.tsx`（chunk `163.5 kB`）热点逻辑模块化拆分与回归单测补充**。
  3. **`molforge-server` HTTP 超大载荷（`>16 MiB`）与并发边界补充测试 / `molforge-core` 性能热点基准梳理**。

## 53. Sprint 50 记录（v0.45.0，2027-01-02）

- **本轮闭合缺口**：继续收敛 `desktop/src/views/AnalysisView.tsx`（594 行），将其剩余两块独立交互单元——可折叠/拖拽调宽的分析方法目录侧栏与 OSC 四点法载流子重组能计算器——垂直抽离至 `desktop/src/components/analysis/` 并补齐 Vitest 回归单测。
- **执行角色**：`codex-cli`（双子组件抽离与 5 项 Vitest 组件测试实现）+ 编排总管（逐行复核 diff、独立复验全量 8 项外层晋级门禁、台账追加与本地原子提交）。
- **核心改动**：
  1. 新增 `desktop/src/components/analysis/AnalysisCatalogSidebar.tsx`：封装可折叠/拖拽调宽侧栏、`molforge.analysisSidebarWidth` 本地持久化、关键词过滤、专题分类筛选与条目选中回调，完整保留 `data-testid="analysis-sidebar"` 与既有样式。
  2. 新增 `desktop/src/components/analysis/ReorgEnergyCard.tsx`：封装 OSC 四点法载流子重组能计算器（`λ = λ₁ + λ₂`），包含 4 项 Hartree 能量值的有限非零校验（fail-closed 拦截）、空穴/电子模式切换、`molApi.computeReorganizationEnergy` 调用及结果渲染。
  3. 精简 `desktop/src/views/AnalysisView.tsx`：`594 行` → **`352 行`**（单轮再降 **242 行 / 40.7%**，较初始 887 行累计瘦身 **60.3%**）。
  4. 新增 `desktop/tests/analysis_panels.test.tsx`（5 项 Vitest 组件测试）：覆盖侧栏检索/分类/折叠展开、重组能非法输入 fail-closed 拦截、空穴与电子模式实算渲染以及 API 拒绝时防脏状态回归（Desktop 单测 **`109 -> 114`**，`15/15` 测试文件，0 `act(...)` 警告）。
- **全量外层晋级门禁验证（8/8 通过）**：
  - `python scripts/ci/verify_architecture_gates.py`：`0 violations`
  - `python scripts/ci/sync_versions.py --check`：5 份清单严格锁定 `0.45.0`
  - `cargo test --workspace --jobs 2`：`135/135` 通过（`eval_mcp_security_v026` `40/40`）
  - `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`：0 警告
  - `desktop`：`typecheck`、`lint`、`test`（**`15/15` 测试文件，`114/114` 用例，0 `act(...)` 警告**）、`build`（主入口 `index-mIZCT1ZA.js` `76.50 kB` / gzip `23.35 kB`）全部通过
- **Sprint 51 候选方向**：
  1. **桌面端 `EditorView.tsx`（chunk `163.5 kB`）热点逻辑模块化拆分与独立 Vitest 回归单测**。
  2. **`molforge-server` HTTP 超大载荷（`>16 MiB`）与并发边界安全回归补充测试**。
  3. **`molforge-core` 性能热点基准梳理与大体系解析/构象内存边界验证**。







