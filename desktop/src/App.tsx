import { lazy, Suspense, useEffect } from "react";
import { molApi } from "./services/api";
import { useStudioStore } from "./store/useStudioStore";
import { StudioHeader } from "./components/shell/StudioHeader";
import { NavigationRail } from "./components/shell/NavigationRail";
import { InspectorPanel } from "./components/shell/InspectorPanel";
import { StatusBar } from "./components/shell/StatusBar";
import { CommandPalette } from "./components/shell/CommandPalette";
import { NotificationsDrawer } from "./components/shell/NotificationsDrawer";
const OverviewView = lazy(() => import("./views/OverviewView").then((m) => ({ default: m.OverviewView })));
const LibraryView = lazy(() => import("./views/LibraryView").then((m) => ({ default: m.LibraryView })));
const EditorView = lazy(() => import("./views/EditorView").then((m) => ({ default: m.EditorView })));
const AnalysisView = lazy(() => import("./views/AnalysisView").then((m) => ({ default: m.AnalysisView })));
const HubView = lazy(() => import("./views/HubView").then((m) => ({ default: m.HubView })));
const JobsView = lazy(() => import("./views/JobsView").then((m) => ({ default: m.JobsView })));
const ReportsView = lazy(() => import("./views/ReportsView").then((m) => ({ default: m.ReportsView })));
const SettingsView = lazy(() => import("./views/SettingsView").then((m) => ({ default: m.SettingsView })));

function RouteLoading() {
  return (
    <div
      className="h-full w-full flex items-center justify-center text-xs"
      style={{ backgroundColor: "var(--bg-primary)", color: "var(--text-muted)" }}
      role="status"
      aria-live="polite"
    >
      Loading workspace…
    </div>
  );
}

export function App() {
  const activeRoute = useStudioStore((s) => s.activeRoute);
  const initWorkspace = useStudioStore((s) => s.initWorkspace);
  const refreshTelemetry = useStudioStore((s) => s.refreshTelemetry);
  const runAutosaveSnapshot = useStudioStore((s) => s.runAutosaveSnapshot);
  const setCommandPaletteOpen = useStudioStore((s) => s.setCommandPaletteOpen);
  const saveProject = useStudioStore((s) => s.saveProject);
  const openStructureDialog = useStudioStore((s) => s.openStructureDialog);
  const runTask = useStudioStore((s) => s.runTask);
  const setActiveTool = useStudioStore((s) => s.setActiveTool);
  const activeTool = useStudioStore((s) => s.activeTool);
  const triggerFitCamera = useStudioStore((s) => s.triggerFitCamera);
  const showHydrogens = useStudioStore((s) => s.showHydrogens);
  const setShowHydrogens = useStudioStore((s) => s.setShowHydrogens);
  const showNavRail = useStudioStore((s) => s.showNavRail);
  const setShowNavRail = useStudioStore((s) => s.setShowNavRail);
  const syncExternalChanges = useStudioStore((s) => s.syncExternalChanges);
  const setBridgeStatus = useStudioStore((s) => s.setBridgeStatus);

  useEffect(() => {
    void initWorkspace();
    const unsubBridge = window.molforgeDesktop?.onEvent("engine:status-changed", (payload) => {
      const info = payload as { connected?: boolean; port?: number } | null;
      if (info && typeof info.connected === "boolean") {
        setBridgeStatus(
          info.connected,
          typeof info.port === "number" && info.port > 0 ? info.port : undefined
        );
      }
    });
    const teleTimer = setInterval(() => void refreshTelemetry(), 10000);
    const autoTimer = setInterval(() => void runAutosaveSnapshot(), 45000);
    // 500ms 轮询文档 revision：外部 API/其他客户端改文档后 UI 自动同步（只在 revision 变化时真刷新）
    const syncTimer = setInterval(() => void syncExternalChanges(), 500);
    return () => {
      unsubBridge?.();
      clearInterval(teleTimer);
      clearInterval(autoTimer);
      clearInterval(syncTimer);
    };
  }, [initWorkspace, refreshTelemetry, runAutosaveSnapshot, syncExternalChanges, setBridgeStatus]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const inInput =
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable);

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setCommandPaletteOpen(true);
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
        e.preventDefault();
        void saveProject(e.shiftKey);
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "o") {
        e.preventDefault();
        void openStructureDialog();
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "b") {
        e.preventDefault();
        setShowNavRail(!showNavRail);
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z" && !inInput) {
        e.preventDefault();
        void runTask("撤销", () => (e.shiftKey ? molApi.redo() : molApi.undo()));
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "y" && !inInput) {
        e.preventDefault();
        void runTask("重做", () => molApi.redo());
        return;
      }
      if (inInput || e.ctrlKey || e.metaKey || e.altKey) return;

      const k = e.key.toLowerCase();
      // Shift+F 重置视角（菜单标注的真实快捷键）；裸 F 保留为片段工具
      if (k === "f" && e.shiftKey) {
        e.preventDefault();
        triggerFitCamera();
        return;
      }
      // H 切换显式氢（原子工具下悬停换元素优先，避免双重映射）
      if (k === "h" && activeTool !== "atom") {
        e.preventDefault();
        setShowHydrogens(!showHydrogens);
        return;
      }
      if (k === "v") setActiveTool("select");
      else if (k === "a") setActiveTool("atom");
      else if (k === "b") setActiveTool("bond");
      else if (k === "r") setActiveTool("ring");
      else if (k === "f") setActiveTool("fragment");
      else if (k === "e") setActiveTool("erase");
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [setCommandPaletteOpen, saveProject, openStructureDialog, runTask, setActiveTool, activeTool, triggerFitCamera, showHydrogens, setShowHydrogens, showNavRail, setShowNavRail]);

  return (
    <div
      className="h-screen w-screen flex flex-col overflow-hidden"
      style={{ backgroundColor: "var(--bg-primary)", color: "var(--text-primary)" }}
    >
      <StudioHeader />

      <div className="relative flex-1 flex min-h-0 overflow-hidden">
        <NavigationRail />

        <main className="flex-1 min-w-0 min-h-0 overflow-hidden">
          <Suspense fallback={<RouteLoading />}>
            {activeRoute === "overview" && <OverviewView />}
            {activeRoute === "library" && <LibraryView />}
            {activeRoute === "editor" && <EditorView />}
            {activeRoute === "analysis" && <AnalysisView />}
            {activeRoute === "hub" && <HubView />}
            {activeRoute === "jobs" && <JobsView />}
            {activeRoute === "reports" && <ReportsView />}
            {activeRoute === "settings" && <SettingsView />}
          </Suspense>
        </main>

        <InspectorPanel />
      </div>

      <StatusBar />
      <CommandPalette />
      <NotificationsDrawer />
    </div>
  );
}

export default App;
