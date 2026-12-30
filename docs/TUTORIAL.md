# MolForge Studio 完整使用说明书（v0.10.3）

> **MolForge Studio** 是一款面向计算化学与有机光电材料科研的轻量级分子建模、三维检查、出版级出图与本地引擎编排工作台（**Electron 35 + React 19 + WebGPU + 纯 Rust 内核**）。  
> 本说明书结构与工程规范对齐 [WaveCraft](https://github.com/yangdw2024/WaveCraft)。

---

## 目录

1. [安装与启动方式](#1-安装与启动方式)
2. [界面布局、9 套主题与字体缩放](#2-界面布局9-套主题与字体缩放)
3. [八大核心工作区详解](#3-八大核心工作区详解)
   - [3.1 工作台首页（Overview）](#31-工作台首页overview)
   - [3.2 分子库（Library）](#32-分子库library)
   - [3.3 2D/3D 分屏分子编辑器（Editor）](#33-2d3d-分屏分子编辑器editor)
   - [3.4 分析中心与出版级图表（Analysis）](#34-分析中心与出版级图表analysis)
   - [3.5 MolForge Hub 工作流中心（Hub）](#35-molforge-hub-工作流中心hub)
   - [3.6 后台任务中心（Jobs）](#36-后台任务中心jobs)
   - [3.7 结果与交付导出（Reports）](#37-结果与交付导出reports)
   - [3.8 偏好设置与外部引擎探测（Settings）](#38-偏好设置与外部引擎探测settings)
4. [支持的文件格式与编码兼容性](#4-支持的文件格式与编码兼容性)
5. [外部科学软件集成与版本门禁](#5-外部科学软件集成与版本门禁)
6. [离线单文件 3D HTML 分享导出（审稿人/合作者）](#6-离线单文件-3d-html-分享导出审稿人合作者)
7. [命令行（CLI）与本地安全 HTTP API](#7-命令行cli与本地安全-http-api)
8. [安全边界、故障排查与 FAQ](#8-安全边界故障排查与-faq)

---

## 1. 安装与启动方式

### 1.1 推荐：GitHub Releases 桌面端（开箱即用，零 Python 依赖）
从 [Releases `v0.10.3`](https://github.com/yangdw2024/MolForge/releases/tag/v0.10.3) 下载并校验 `SHA256SUMS.txt`：
- **Windows 便携版**：`MolForge-Studio-0.10.3-win-x64-portable.exe`（双击即用，自动在后台启动内置纯 Rust 内核 `molforge-server.exe`）。
- **Windows 安装版**：`MolForge-Studio-0.10.3-win-x64-setup.exe`。

### 1.2 CLI 启动器（PyPI / npm）
```powershell
# Python CLI（基础安装零依赖；如需提取 CDXML 请加 [cdxml]）
pip install -U molforge-studio
molforge --status                 # 探测本地桌面端、服务端与引擎状态
molforge                          # 启动桌面端
molforge --server --port 18765    # 仅启动原生 Rust HTTP 服务端
molforge --download               # 自动下载对应版本 Windows 便携版
molforge --cdxml demo.cdxml       # 提取 CDXML 中 SMILES（需 pip install "molforge-studio[cdxml]"）

# 或使用 npm 启动器
npx @yangdw2024/molforge --status
npx @yangdw2024/molforge --server
```

### 1.3 源码开发模式
```powershell
# 1. 编译/启动 Rust 原生服务端
cd molforge-core
cargo run --release -p molforge-server

# 2. 另开终端启动 Electron 桌面端
cd desktop
npm ci
npm start
```
Windows 下也可运行已打包的 `MolForge Studio` 桌面安装包/便携版（无黑框、零 Python 依赖）；源码开发模式用上面的 `npm start` 即可。

---

## 2. 界面布局、9 套主题与字体缩放

进入 **偏好设置（Settings）** 可即时切换 **9 套运行时 CSS 变量主题**（3×3 均衡网格，无偏色纯正冷炭灰底板 + 高对比单色强调）：

| 类型 | 主题名称 | 底色 / 强调色 | 适用场景 |
| --- | --- | --- | --- |
| 暗色（默认） | **曜石深空 (Obsidian)** | 纯正炭灰 `#0F1115` / 钴蓝 `#3B82F6` | 长时间 3D 建模与谱图观察 |
| 暗色 | **深空蓝 (Deep Space)** | 冷调深蓝 `#06090F` / 天蓝 `#38BDF8` | 高对比度科技感工作台 |
| 暗色 | **翡翠极光 (Emerald)** | 纯正炭灰 `#0F1115` / 翠绿 `#10B981` | 护眼中性暗底 + 翠绿点缀 |
| 暗色 | **午夜紫 (Midnight)** | 纯正炭灰 `#0F1115` / 紫罗兰 `#8B5CF6` | 柔和冷紫强调 |
| 暗色 | **日暮琥珀 (Amber)** | 纯正炭灰 `#0F1115` / 暖橙 `#F59E0B` | 夜间低蓝光暖调点缀 |
| 暗色 | **北欧冰川 (Nord)** | 岩蓝灰 `#2E3440` / 冰青 `#88C0D0` | 经典低饱和度配色 |
| 浅色 | **科研纯白 (Arctic)** | 科研白 `#F4F6F9` / 钴蓝 `#2563EB` | 投影演示与日间办公首选 |
| 浅色 | **暖纸护眼 (Paper)** | 米白 `#F7F3EB` / 琥珀 `#B45309` | 长时间阅读文档/报表 |
| 浅色 | **清朗青白 (Aqua)** | 淡青白 `#F0F7F9` / 天青 `#0284C7` | 清晰清爽浅色工作台 |

- **ClearType 保真**：Windows 上保持 `-webkit-font-smoothing: auto`，杜绝中文小字发虚模糊。
- **8 套字体预设 + `12–26px` 全局字号缩放**：支持 `Arial + 微软雅黑`、系统默认、楷体、宋体、`Times New Roman`、`Georgia`、等宽编程字体等，自动持久化到 `localStorage`。
- **可调节无死面板**：
  - **2D/3D 水平分栏**：支持拖拽中缝、双击复位，以及快捷比例预设 **`65:35` / `50:50` / `35:65`**。
  - **浮窗层（`FloatingWindow`）**：支持标题栏拖拽、右/下/右下三向边缘拉伸、视口边界自动钳制、双击标题栏复位，并按窗口 ID 自动记忆位置与尺寸。

---

## 3. 八大核心工作区详解

### 3.1 工作台首页（Overview）
![工作台首页](./assets/screenshot_overview.png)
展示当前活动分子的关键化学态（化学式、原子/键数、自旋态、版本修订号），并提供快速 SMILES 构建、打开 `.mforge` 工程、导入本地结构文件（`.pdb/.xyz/.mol/.cif`）与大体系 WebGPU 性能实测入口。

### 3.2 分子库（Library）
![分子库](./assets/screenshot_library.png)
内置经典有机与光电预设体系（如 `Caffeine`、`Benzene`、`Aspirin`、`Water`、`Methane`、`Ethanol` 等），支持搜索分类并一键载入 2D/3D 编辑器；当配置了可选 Python/RDKit 环境时支持批量 SMILES 结构预览与导入。

### 3.3 2D/3D 分屏分子编辑器（Editor）
![2D/3D 分子编辑器（默认钴蓝炭灰主题）](./assets/screenshot_editor_2d_3d.png)

- **左侧 2D 草绘**：支持添加原子/键、右键切换元素/电荷/键级、118 元素周期表弹窗、环系模板（苯环/环己烷/五元环/噻吩）与 3D 片段接枝。
- **右侧 WebGPU 3D 实时视口**：
  - **5 种渲染风格**：`球棍 (Ball & Stick)`、`CPK`、`棍状 (Stick)`、**`甘草棒 (Licorice, 0.16 Å 等半径)`**、`线框 (Wireframe)`。
  - **2-Pass 半透明等值面深度预写**：等值面先以 `writeMask: 0` 锁最近外表面深度，再以 `less-equal` 进行半透明着色，彻底杜绝双层条纹与背面穿模。
  - **测量与科学相机**：选中 2/3/4 个原子实时计算 3D 键长（Å）、键角（°）、二面角（°）；内置 `正视 / 俯视 / 侧视 / 竖正 / 横正 / 侧缘 / 论文斜` 视角预设。
  - **顶部 HUD 悬浮层**：一键呼出 `砌块库`、`坐标表`、`计算设置`、`能级阶梯` 与 `AI 副驾驶` 浮窗（全部可拖拽、可拉伸、可记忆位置）。

![50:50 分栏与甘草棒 (Licorice 0.16 Å) 模式](./assets/screenshot_editor_licorice.png)

### 3.4 分析中心与出版级图表（Analysis）
![分析中心与 ACS 白底解耦出版图表](./assets/screenshot_analysis_workbench.png)

- **单行可折叠引擎状态条**：顶部默认折叠显示「引擎能力状态：`X / Y` 就绪」，点击展开查看每个外部工具的探测详情，避免侵占首屏。
- **内置纯 Rust 零依赖实算（无需安装外部软件）**：
  - `CORE-01`：紧束缚 π-MO 前线轨道能级与能隙估算（HOMO / LUMO / Eg）。
  - `PROP-MPP`：重原子最小二乘平面性（MPP / SDP 与离面偏离）。
  - `PROP-TORSION`：最大稠环主核、四路径锐角二面角（`|D| <= 90°`）与弱锁识别。
  - `MD-RDF`：成对距离径向分布函数 `g(r)` 与配位数积分。
- **出版级 2D 出图（与暗色 UI 彻底解耦）**：
  - 即使界面处于暗色主题，图表默认仍以 **ACS 白底粗体（`#ffffff`）** 渲染。
  - **右键图表或点击「风格」按钮**可切换：4 套出版预设（`ACS 粗体` / `Nature 极简` / `透明黑字` / `暗色汇报`）、6 套色盲友好配色（含 **Okabe-Ito**）、网格开关、以及 **X/Y 成对反轴**。
  - 一键导出 **SVG**（内联颜色与字体，脱机直接拖入 Illustrator/PPT）、**2× PNG**、**CSV** 与 **LaTeX 三线表**。

### 3.5 MolForge Hub 工作流中心（Hub）
集中管理可复用的插件、科研技能（带 frontmatter 校验与提示词注入检测）与 DAG 工作流（含环依赖检测）。

### 3.6 后台任务中心（Jobs）
![后台任务中心](./assets/screenshot_jobs.png)
基于线程安全的 Rust `JobQueue`，支持提交 `Tight-Binding`、3D 优化与分析任务，实时展示**运行状态、精确已运行秒数（`运行中 X.X s`）**、完整执行日志与结构化 JSON 输出，并支持取消与同参数重跑。

### 3.7 结果与交付导出（Reports）
汇总分子结构态、紧束缚前线轨道与最新分析结果生成 Markdown 报告；支持导出 `XYZ`、`PDB`、`MOL/SDF`、`GJF`（Gaussian）、`INP`（ORCA）、`CTRL`（REST）以及 GROMACS 初始 `minim.mdp / nvt.mdp / npt.mdp / md.mdp / run_gmx.sh` 模板，并可打包带 `SHA-256` 清单的合作者交付压缩包。

### 3.8 偏好设置与外部引擎探测（Settings）
![偏好设置与 3×3 九套主题网格](./assets/screenshot_settings_themes.png)
![科研纯白 (Arctic) 浅色主题实测](./assets/screenshot_arctic_light.png)

- 管理 9 套主题、8 套字体预设、`12–26px` 全局字号缩放、动效减弱、45s `.mforge` 自动备份与崩溃恢复。
- 配置外部引擎可执行路径（服务端强校验文件名白名单并禁止指向数据/上传目录）。
- 配置 OpenAI 兼容 AI 副驾驶（默认零硬编码留空，仅接受 `https://` 且拦截私网/回环/链路本地 IP，响应中自动脱敏 `ai_api_key`）。

---

## 4. 支持的文件格式与编码兼容性

| 方向 | 支持格式 | 说明 |
| --- | --- | --- |
| 导入 | `.mforge`、`.xyz`、`.pdb`/`.ent`、`.mol`/`.sdf`、`.mol2`、`.cif`、`.gjf`/`.com`、`.fchk`/`.fch`、`.poscar`/`.vasp` | 后端 `decode_text_bytes` 依次识别 **`UTF-16LE BOM → UTF-16BE BOM → UTF-8 BOM → UTF-8 → GB18030/GBK`**，兼容 PowerShell 重定向与中文日志 |
| 大文件保护 | `.fchk` 128 KiB 头部早停探测（`probe_fchk_header`） | 无需把多 GB 文件全量读入内存即可读取原子数、基函数数、电荷、多重度与标题 |
| 导出 | `.mforge`（含修订与操作）、`.xyz`、`.pdb`、`.mol`/`.sdf`、`.gjf`、`.inp`、`.ctrl`、离线 `.html` | 桌面端由 Electron 原生对话框授权路径并原子写入 |

---

## 5. 外部科学软件集成与版本门禁

| 引擎 | 环境变量 / 探测方式 | 能力与护栏 |
| --- | --- | --- |
| **Multiwfn** | `Multiwfnpath` / `MOLFORGE_MULTIWFN_PATH` / `PATH` | 支持 `WFN-01` ESP、`WFN-06` Mayer、`WFN-08` ADCH、`WFN-12` NCI/RDG。**版本门禁**：自动区分 `3.8` 与 `2026.x`，在 `3.8` 下显式拦截 `7->27 HLY` 防止静默误执行 `7->1`；独立 `run_dir` + 拷贝 `settings.ini` + 600s 超时 + `ChildGuard` `Drop` 回收 |
| **ORCA / Gaussian / GFN2-xTB** | `MOLFORGE_ORCA_PATH` / `MOLFORGE_G16_PATH` / `MOLFORGE_XTB_PATH` / `PATH` | 独立工作目录执行、后台线程排空双管道防 64KB 死锁、`ChildGuard` 防孤儿进程 |
| **CalChem** | 编译特性 `--features calchem` | 进程内纯 Rust `HF/RHF/UHF/RKS/UKS/B3LYP/PBE/PBE0` 计算 |
| **GROMACS / VMD / OpenBabel** | `MOLFORGE_GROMACS_PATH` / `MOLFORGE_VMD_PATH` / `MOLFORGE_OBABEL_PATH` / `PATH` | 自动探测与初始模板生成 |

---

## 6. 离线单文件 3D HTML 分享导出（审稿人/合作者）

在 3D 视口底部工具栏点击 **`HTML`**，即可导出单个 `.html` 文件：
- **零外链**：0 条 `http(s)://` 外部依赖，完全离线可打开。
- **严格 CSP**：携带 `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'">`。
- **防 DOM XSS**：所有分子名称与元信息均通过 `textContent` 写入。
- 内置拖拽旋转、滚轮缩放、`Ball & Stick` / `CPK` / `Licorice` 切换及深浅背景切换。

---

## 7. 命令行（CLI）与本地安全 HTTP API

- 服务端默认监听 `127.0.0.1:18765`（可通过 `MOLFORGE_PORT` 修改）。
- 桌面端启动时由 Electron 主进程注入随机 256 位 `MOLFORGE_AUTH_TOKEN` 并通过 IPC 代理请求，渲染层不接触 Token。
- 独立运行 `molforge-server` 时会在控制台打印随机 `auth token`；除 `GET /api/health` 探针外，所有 `/api/*` 请求均须携带 `Authorization: Bearer <token>`。
- 模块化路由位于 `molforge-core/crates/molforge-server/src/routes/{document,edit,analysis,workspace}.rs`（单文件均 ≤614 行）。

---

## 8. 安全边界、故障排查与 FAQ

1. **为什么调用 `/api/*` 返回 `401` 或 `403`？**
   - `403`：`Host` 头必须精确匹配 `127.0.0.1:<port>` / `localhost:<port>` / `[::1]:<port>`；`Origin` 禁止 `null`（`file://`）及跨站域名。
   - `401`：请携带启动时输出的 `Authorization: Bearer <token>`（或通过 `MOLFORGE_AUTH_TOKEN` 指定）。
2. **为什么配置 `Multiwfn` 或 `orca` 路径提示被拦截？**
   - 为防止「上传同名可执行文件 → 修改配置执行」RCE 链，服务端强制校验可执行文件名白名单，并禁止路径落在 `MOLFORGE_DATA_DIR` 或 `/uploads/` 内。
3. **为什么 `molforge --cdxml` 提示缺少 `rdkit`？**
   - 基础包保持零依赖轻量化，如需提取 `.cdxml` 请运行 `pip install "molforge-studio[cdxml]"`。
4. **未配置 AI API Key 时能正常使用吗？**
   - 可以。所有分子编辑、3D 渲染、紧束缚/MPP/二面角/RDF 与外部引擎调度完全离线可用；AI 副驾驶在未配置时诚实降级为离线提示，不伪造 AI 回复。
