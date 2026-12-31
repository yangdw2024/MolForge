# MolForge Studio（中文说明）

**轻量级 AI 辅助分子结构准备、2D/3D 检查、出版级出图与本地计算引擎调度工作台（Electron 35 + React 19 + WebGPU + 纯 Rust 内核）。**

- **本期亮点（`v0.45.0`）**：加固 OPV / DynaMol 离线溯源包校验器 `verify_dynamol_run_bundle` 的 fail-closed 完整性与跨版本 schema 兼容性：新增 64 位十六进制 SHA-256 摘要格式校验（`is_valid_sha256_hex`）、拦截 `provenance.json` 中非数组 `artifacts` / 缺失或空 `sha256` / 零可校验制品绕过（`checked_files == 0` 时强制 `ok: false`），并在 `opv_ecosystem_e2e.rs` 补齐 7 类跨版本兼容与恶意篡改矩阵回归测试（历史极简包、前向扩展字段、空制品绕过、非法/空摘要、未来不兼容 schema、损坏 JSON、跨清单摘要冲突；Rust 111 → 112，前端测试 72/72，主入口稳定保持 `76.50 kB`）。

[![License](https://img.shields.io/badge/License-Apache--2.0-blue.svg)](./LICENSE)
[![Release](https://img.shields.io/github/v/release/yangdw2024/MolForge)](https://github.com/yangdw2024/MolForge/releases)
[![PyPI](https://img.shields.io/pypi/v/molforge-studio)](https://pypi.org/project/molforge-studio/)
[![npm](https://img.shields.io/npm/v/@yangdw2024/molforge)](https://www.npmjs.com/package/@yangdw2024/molforge)
[![CI](https://github.com/yangdw2024/MolForge/actions/workflows/ci.yml/badge.svg)](https://github.com/yangdw2024/MolForge/actions/workflows/ci.yml)

[English README](./README.md) · [**完整使用说明书 (`TUTORIAL.md`)**](./docs/TUTORIAL.md) · [**验证与安全报告 (`VALIDATION.md`)**](./docs/VALIDATION.md) · [第三方声明](./docs/THIRD_PARTY_ATTRIBUTION.md)

---

## 全功能实测演示（`v0.45.0`）

![MolForge Studio v0.45.0 全功能演示](./docs/assets/molforge_demo_workflow.gif)

| 2D/3D 分屏编辑器（纯正冷炭灰 + 钴蓝默认） | 50:50 分栏 + 甘草棒 (`Licorice 0.16 Å`) |
| :---: | :---: |
| ![2D/3D 编辑器](./docs/assets/screenshot_editor_2d_3d.png) | ![甘草棒模式](./docs/assets/screenshot_editor_licorice.png) |

| 分析中心（ACS 白底解耦出版图表） | 偏好设置（3×3 九套主题 + ClearType + 12–26px 缩放） |
| :---: | :---: |
| ![分析中心](./docs/assets/screenshot_analysis_workbench.png) | ![九套主题设置](./docs/assets/screenshot_settings_themes.png) |

| 科研纯白（Arctic Light）主题 | 后台任务中心（实时耗时与日志） |
| :---: | :---: |
| ![科研纯白](./docs/assets/screenshot_arctic_light.png) | ![后台任务中心](./docs/assets/screenshot_jobs.png) |

---

## 快速开始

### 一句话丢给 AI 自动配置 MCP（支持 Claude Code / Cursor / Codex / Antigravity / DeepSeek）

```text
https://github.com/yangdw2024/MolForge 帮我下载或安装 MolForge Studio，把 molforge-server --mcp 配置成当前 AI 工具的 MCP Server；配置好后先运行 molforge-server --doctor 和 molforge_eval 自检一遍，确认可用后教我怎么用。
```

- **跨平台 Releases（`v0.45.0`，零 Python 依赖）**：前往 [GitHub Releases](https://github.com/yangdw2024/MolForge/releases) 下载 Windows / Linux / macOS `molforge-server` 归档与 `SHA256SUMS.txt`；支持 `molforge-server --doctor` 一键输出构建指纹与本地引擎自检，以及内置 `molforge_eval`（纯 Rust Rhai Code Mode 沙箱）的 18 个原生 MCP 工具；运行 `python examples/opv_pm6_y6_demo/run_demo.py` 可 3 分钟复现完整 OPV 闭环（`opv.molecule.v1 → opv.qc_couplings.v1 → dynamol.run_bundle.v1 → verify_provenance.py`）。
- **PyPI CLI 启动器**：
  ```powershell
  pip install -U molforge-studio
  molforge --status
  ```
- **npm CLI 包装器**：
  ```powershell
  npx @yangdw2024/molforge --status
  npx @yangdw2024/molforge --server
  ```

详细使用教程、支持格式、外部引擎配置与排错指南请阅读 [**`docs/TUTORIAL.md`**](./docs/TUTORIAL.md)。

---

## 与同生态科研项目的边界定位

| 项目 | 定位 |
| --- | --- |
| **MolForge（本仓库）** | 轻量级分子结构准备、2D/3D 建模检查、输入生成与本地工具编排 |
| [**CalChem**](https://github.com/yangdw2024/CalChem) | 纯 Rust/CUDA 独立量化求解引擎（`HF/DFT`、电子耦合、`.fchk`），MolForge v0.18.0 通过 `CALCHEM_BIN`/`PATH` 实时对接 |
| [**DynaMol**](https://github.com/yangdw2024/DynaMol) | Rust/CUDA GPU 分子动力学引擎，原生直连 `dynamol.run_bundle.v1` 与 OPV `thin_film_3dc` 薄膜静电修正 |
| [**GROMACS-Studio**](https://github.com/yangdw2024/GROMACS-Studio) | GROMACS 分子动力学全生命周期控制台与后台守护进程（`v0.4.1`，原生接入 `dynamol.run_bundle.v1`） |
| [**WaveCraft**](https://github.com/yangdw2024/WaveCraft) | 高性能 3D 波函数/等值面渲染与 Multiwfn 工作台 |
| [**MolNova**](https://github.com/yangdw2024/MolNova) | 原生 Rust GPU 大体系分子与轨迹可视化平台 |
| [**GROMACS-GUI**](https://github.com/yangdw2024/GROMACS-GUI) | GROMACS 分子动力学全生命周期控制台 |
