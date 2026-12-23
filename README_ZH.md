# MolForge Studio（中文说明）

**轻量级 AI 辅助分子结构准备、2D/3D 检查、出版级出图与本地计算引擎调度工作台（Electron 35 + React 19 + WebGPU + 纯 Rust 内核）。**

[![License](https://img.shields.io/badge/License-Apache--2.0-blue.svg)](./LICENSE)
[![Release](https://img.shields.io/github/v/release/yangdw2024/MolForge)](https://github.com/yangdw2024/MolForge/releases)
[![PyPI](https://img.shields.io/pypi/v/molforge-studio)](https://pypi.org/project/molforge-studio/)
[![npm](https://img.shields.io/npm/v/@yangdw2024/molforge)](https://www.npmjs.com/package/@yangdw2024/molforge)
[![CI](https://github.com/yangdw2024/MolForge/actions/workflows/ci.yml/badge.svg)](https://github.com/yangdw2024/MolForge/actions/workflows/ci.yml)

[English README](./README.md) · [**完整使用说明书 (`TUTORIAL.md`)**](./docs/TUTORIAL.md) · [**验证与安全报告 (`VALIDATION.md`)**](./docs/VALIDATION.md) · [第三方声明](./docs/THIRD_PARTY_ATTRIBUTION.md)

---

## 全功能实测演示（`v0.10.2`）

![MolForge Studio v0.10.2 全功能演示](./docs/assets/molforge_demo_workflow.gif)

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

- **Windows 桌面端（`v0.10.2`，零 Python 依赖）**：前往 [GitHub Releases](https://github.com/yangdw2024/MolForge/releases/tag/v0.10.2) 下载 `MolForge-Studio-0.10.2-win-x64-portable.exe` 或 `setup.exe`（附 `SHA256SUMS.txt`）。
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
| [**CalChem**](https://github.com/yangdw2024/CalChem) | 纯 Rust/CUDA 独立量化求解引擎（`HF/DFT`） |
| [**WaveCraft**](https://github.com/yangdw2024/WaveCraft) | 高性能 3D 波函数/等值面渲染与 Multiwfn 工作台 |
| [**MolNova**](https://github.com/yangdw2024/MolNova) | 原生 Rust GPU 大体系分子与轨迹可视化平台 |
| [**GROMACS-GUI**](https://github.com/yangdw2024/GROMACS-GUI) | GROMACS 分子动力学全生命周期控制台 |
