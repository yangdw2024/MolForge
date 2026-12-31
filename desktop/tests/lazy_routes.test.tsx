import { act, cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

const routeState = {
  activeRoute: "overview" as "overview" | "analysis" | "settings",
  activeTool: "select",
  showHydrogens: true,
  showNavRail: true,
  initWorkspace: vi.fn(() => Promise.resolve()),
  refreshTelemetry: vi.fn(() => Promise.resolve()),
  runAutosaveSnapshot: vi.fn(() => Promise.resolve()),
  setCommandPaletteOpen: vi.fn(),
  saveProject: vi.fn(() => Promise.resolve()),
  openStructureDialog: vi.fn(() => Promise.resolve()),
  runTask: vi.fn(() => Promise.resolve()),
  setActiveTool: vi.fn(),
  triggerFitCamera: vi.fn(),
  setShowHydrogens: vi.fn(),
  setShowNavRail: vi.fn(),
  syncExternalChanges: vi.fn(() => Promise.resolve()),
  setBridgeStatus: vi.fn(),
};

vi.mock("../src/store/useStudioStore", () => ({
  useStudioStore: (selector: (state: typeof routeState) => unknown) => selector(routeState),
}));

vi.mock("../src/services/api", () => ({
  molApi: { undo: vi.fn(), redo: vi.fn() },
}));

vi.mock("../src/components/shell/StudioHeader", () => ({
  StudioHeader: () => <header>Studio Header</header>,
}));
vi.mock("../src/components/shell/NavigationRail", () => ({
  NavigationRail: () => <nav>Navigation Rail</nav>,
}));
vi.mock("../src/components/shell/InspectorPanel", () => ({
  InspectorPanel: () => <aside>Inspector Panel</aside>,
}));
vi.mock("../src/components/shell/StatusBar", () => ({
  StatusBar: () => <footer>Status Bar</footer>,
}));
vi.mock("../src/components/shell/CommandPalette", () => ({
  CommandPalette: () => null,
}));
vi.mock("../src/components/shell/NotificationsDrawer", () => ({
  NotificationsDrawer: () => null,
}));

vi.mock("../src/views/OverviewView", () => ({
  OverviewView: () => <section>Overview route</section>,
}));
vi.mock("../src/views/LibraryView", () => ({
  LibraryView: () => <section>Library route</section>,
}));
vi.mock("../src/views/EditorView", () => ({
  EditorView: () => <section>Editor route</section>,
}));
vi.mock("../src/views/AnalysisView", () => ({
  AnalysisView: () => <section>Analysis route</section>,
}));
vi.mock("../src/views/HubView", () => ({
  HubView: () => <section>Hub route</section>,
}));
vi.mock("../src/views/JobsView", () => ({
  JobsView: () => <section>Jobs route</section>,
}));
vi.mock("../src/views/ReportsView", () => ({
  ReportsView: () => <section>Reports route</section>,
}));
vi.mock("../src/views/SettingsView", () => ({
  SettingsView: () => <section>Settings route</section>,
}));

import { App } from "../src/App";

describe("lazy desktop routes", () => {
  afterEach(() => {
    cleanup();
    routeState.activeRoute = "overview";
    vi.clearAllMocks();
  });

  it("renders the default route and resolves analysis/settings asynchronously", async () => {
    const consoleError = vi.spyOn(console, "error").mockImplementation(() => undefined);
    const view = render(<App />);

    expect(await screen.findByText("Overview route")).toBeTruthy();

    await act(async () => {
      routeState.activeRoute = "analysis";
      view.rerender(<App />);
    });
    expect(await screen.findByText("Analysis route")).toBeTruthy();

    await act(async () => {
      routeState.activeRoute = "settings";
      view.rerender(<App />);
    });
    expect(await screen.findByText("Settings route")).toBeTruthy();

    expect(consoleError.mock.calls.filter(([message]) => String(message).includes("act(...)")).length).toBe(0);
    consoleError.mockRestore();
  });
});
