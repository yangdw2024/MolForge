# MolForge Studio (Electron + WebGPU Desktop Workstation)

面向 `yangdw2024/MolForge`（Apache-2.0）的桌面工作站，基于 **Electron 35 + React 19 + TypeScript + Tailwind CSS + Zustand + WGSL WebGPU + Pure-Rust `molforge-core` 后端**。

## 开发与启动命令

```bash
# 1. 构建纯 Rust 科学核心（可选 --features calchem）
cd molforge-core
cargo build --release

# 2. 安装前端依赖（首次）
cd ../desktop
npm install

# 3. 生产构建并启动 Electron 桌面版
npm start

# 4. 仅启动 Vite 渲染层开发服务
npm run dev:renderer
```

## 测试与验收命令

```bash
npm run typecheck    # TypeScript 严格类型检查（Renderer + Electron Main）
npm run lint         # ESLint 静态检查
npm test             # Vitest 单元测试（IPC 安全防线 / MOLF 二进制协议 / API 契约 / 视觉定向）
npm run test:e2e     # Playwright 启动真实 Electron 窗口并执行端到端测试
node scripts/run-electron-e2e.mjs --packaged  # 针对打包后可执行文件执行端到端验证
```

## Windows x64 独立打包

```bash
# 将 molforge-server.exe 同步到 desktop/resources/core/ 后执行：
cd desktop
npm run pack:win
```

产物输出目录：`desktop/release/`：
- `MolForge-Studio-<version>-win-x64-setup.exe`（NSIS 安装包）
- `MolForge-Studio-<version>-win-x64-portable.exe`（免安装便携单文件）
- `win-unpacked/MolForge Studio.exe`（绿色免安装目录）

## 说明与许可

- 本前端代码遵守仓库根目录 [LICENSE](../LICENSE)（Apache License 2.0）。
