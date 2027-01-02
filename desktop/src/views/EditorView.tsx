import React, { lazy, Suspense, useRef, useState, useEffect } from "react";
import { molApi } from "../services/api";
import { isLightTheme, type LintIssue, type LintReport, type ScaffoldEntry } from "../types/studio";
import { DEFAULT_RING_TEMPLATES, useStudioStore } from "../store/useStudioStore";
import { Molecule2DCanvas } from "../components/editor/Molecule2DCanvas";
import { Viewport3D } from "../components/editor/Viewport3D";
import { PeriodicTableModal } from "../components/editor/PeriodicTableModal";
import { ChemicalToolRail } from "../components/editor/ChemicalToolRail";
import { LinterPanel } from "../components/editor/LinterPanel";
import { MotifLibraryDrawer } from "../components/editor/MotifLibraryDrawer";
import { EditorTopActionStrip } from "../components/editor/EditorTopActionStrip";
import { computeGeometryMeasurement } from "../components/editor/measurement";
import { FragmentsLayer } from "../components/layers/FragmentsLayer";
const OpvPipelineModal = lazy(() => import("../components/editor/OpvPipelineModal").then((m) => ({ default: m.OpvPipelineModal })));
const PolymerStudioModal = lazy(() => import("../components/editor/PolymerStudioModal").then((m) => ({ default: m.PolymerStudioModal })));
const CalculationSetupModal = lazy(() => import("../components/layers/CalculationSetupModal").then((m) => ({ default: m.CalculationSetupModal })));
const OrbitalLadderModal = lazy(() => import("../components/layers/OrbitalLadderModal").then((m) => ({ default: m.OrbitalLadderModal })));
const CoordinatesTableModal = lazy(() => import("../components/layers/CoordinatesTableModal").then((m) => ({ default: m.CoordinatesTableModal })));
const AiCopilotLayer = lazy(() => import("../components/layers/AiCopilotLayer").then((m) => ({ default: m.AiCopilotLayer })));

export const EditorView: React.FC = () => {
  const theme = useStudioStore((s) => s.theme);
  const summary = useStudioStore((s) => s.summary);
  const binary = useStudioStore((s) => s.binary);
  const atoms2d = useStudioStore((s) => s.atoms2d);
  const elements = useStudioStore((s) => s.elements);
  const fragments = useStudioStore((s) => s.fragments);

  const layoutMode = useStudioStore((s) => s.layoutMode);
  const setLayoutMode = useStudioStore((s) => s.setLayoutMode);
  const splitRatio = useStudioStore((s) => s.splitRatio);
  const setSplitRatio = useStudioStore((s) => s.setSplitRatio);

  const inspectorOpen = useStudioStore((s) => s.inspectorOpen);
  const setInspectorOpen = useStudioStore((s) => s.setInspectorOpen);
  const setAiDrawerOpen = useStudioStore((s) => s.setAiDrawerOpen);

  const selectedIndices = useStudioStore((s) => s.selectedIndices);
  const setSelectedIndices = useStudioStore((s) => s.setSelectedIndices);
  const activeTool = useStudioStore((s) => s.activeTool);
  const setActiveTool = useStudioStore((s) => s.setActiveTool);
  const activeElementZ = useStudioStore((s) => s.activeElementZ);
  const setActiveElementZ = useStudioStore((s) => s.setActiveElementZ);
  const activeRing = useStudioStore((s) => s.activeRing);
  const setActiveRing = useStudioStore((s) => s.setActiveRing);
  const activeFragmentId = useStudioStore((s) => s.activeFragmentId);
  const setActiveFragmentId = useStudioStore((s) => s.setActiveFragmentId);

  const reprMode = useStudioStore((s) => s.reprMode);
  const setReprMode = useStudioStore((s) => s.setReprMode);
  const atomScale = useStudioStore((s) => s.atomScale);
  const setAtomScale = useStudioStore((s) => s.setAtomScale);
  const bondScale = useStudioStore((s) => s.bondScale);
  const setBondScale = useStudioStore((s) => s.setBondScale);
  const showHydrogens = useStudioStore((s) => s.showHydrogens);
  const setShowHydrogens = useStudioStore((s) => s.setShowHydrogens);
  const showCell = useStudioStore((s) => s.showCell);
  const setShowCell = useStudioStore((s) => s.setShowCell);
  const showAxes = useStudioStore((s) => s.showAxes);
  const setShowAxes = useStudioStore((s) => s.setShowAxes);
  const showAtomIds = useStudioStore((s) => s.showAtomIds);
  const setShowAtomIds = useStudioStore((s) => s.setShowAtomIds);
  const fitNonce = useStudioStore((s) => s.fitNonce);
  const triggerFitCamera = useStudioStore((s) => s.triggerFitCamera);

  const periodicModalOpen = useStudioStore((s) => s.periodicModalOpen);
  const setPeriodicModalOpen = useStudioStore((s) => s.setPeriodicModalOpen);
  const openFilePath = useStudioStore((s) => s.openFilePath);
  const runTask = useStudioStore((s) => s.runTask);

  const [toolLayerOpen, setToolLayerOpen] = useState(true);
  const [isCleaning, setIsCleaning] = useState(false);

  // Floating scientific HUD layer states
  const [fragmentsOpen, setFragmentsOpen] = useState(false);
  const [coordinatesOpen, setCoordinatesOpen] = useState(false);
  const [calculationOpen, setCalculationOpen] = useState(false);
  const [orbitalsOpen, setOrbitalsOpen] = useState(false);
  const [aiCopilotOpen, setAiCopilotOpen] = useState(false);

  // ChemDraw 2D + OSC Blueprint Panels
  const [linterOpen, setLinterOpen] = useState(false);
  const [lintReport, setLintReport] = useState<LintReport | null>(null);
  const [lintLoading, setLintLoading] = useState(false);
  const [polymerOpen, setPolymerOpen] = useState(false);
  const [opvHubOpen, setOpvHubOpen] = useState(false);
  const [motifOpen, setMotifOpen] = useState(false);
  const [scaffolds, setScaffolds] = useState<ScaffoldEntry[]>([]);

  const refreshLint = async () => {
    setLintLoading(true);
    try {
      const rep = await molApi.lint2D();
      setLintReport(rep);
    } catch {
      // ignore transient offline state
    } finally {
      setLintLoading(false);
    }
  };

  useEffect(() => {
    if (atoms2d && linterOpen) {
      void refreshLint();
    }
  }, [atoms2d, linterOpen]);

  useEffect(() => {
    if (motifOpen && scaffolds.length === 0) {
      void molApi.getScaffolds().then((r) => setScaffolds(r.items)).catch(() => {});
    }
  }, [motifOpen, scaffolds.length]);

  const handleDeClash2D = async () => {
    await runTask("脂肪链无损消红点", () => molApi.declash2D(6, true));
    await refreshLint();
  };

  const handleAlignLocks = async () => {
    await runTask("构象锁 2D 对齐", () => molApi.alignConformationLocks());
    await refreshLint();
  };

  const handleFixIssue = async (issue: LintIssue) => {
    if (!issue.fix_action) return;
    if (
      issue.fix_action === "declash_aliphatic" ||
      issue.fix_action === "align_conformation_locks" ||
      issue.fix_action === "swap_3halo_to_4halo"
    ) {
      const act = issue.fix_action;
      await runTask(`修复 ${issue.code}`, () => molApi.lintFix(act));
      await refreshLint();
    }
  };

  const handleExportCdxml = async () => {
    try {
      const res = await molApi.exportFile("cdxml", { style: "osc_bold", multipage: true });
      const blob = new Blob([res.content], { type: "application/xml;charset=utf-8" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = res.filename || "molecule.cdxml";
      a.click();
      URL.revokeObjectURL(url);
    } catch {
      // handled silently if bridge disconnected
    }
  };

  useEffect(() => {
    const handler = (e: Event) => {
      const detail = (e as CustomEvent).detail;
      if (!detail) return;
      if (detail.layer === "fragments") setFragmentsOpen(true);
      else if (detail.layer === "coordinates") setCoordinatesOpen(true);
      else if (detail.layer === "calculation") setCalculationOpen(true);
      else if (detail.layer === "orbitals") setOrbitalsOpen(true);
      else if (detail.layer === "ai_copilot") setAiCopilotOpen(true);
    };
    window.addEventListener("open-hud-layer", handler);
    return () => window.removeEventListener("open-hud-layer", handler);
  }, []);

  const handleClean3D = async () => {
    setIsCleaning(true);
    try {
      await runTask("3D 力场几何优化", () => molApi.clean3D());
    } finally {
      setIsCleaning(false);
    }
  };

  // Spatial geometry measurement — 真实 3D 坐标（/api/atoms 的 x/y/z），非 2D 示意布局
  const measurementResult = computeGeometryMeasurement(atoms2d?.atoms, selectedIndices);
  const containerRef = useRef<HTMLDivElement | null>(null);

  return (
    <div
      data-testid="view-editor"
      ref={containerRef}
      className="relative h-full w-full overflow-hidden"
      onDragOver={(e) => e.preventDefault()}
      onDrop={(e) => {
        e.preventDefault();
        const file = e.dataTransfer.files?.[0] as (File & { path?: string }) | undefined;
        if (file?.path) void openFilePath(file.path);
      }}
    >
      {/* 100% Full-Bleed 2D + 3D Split Canvas */}
      <div className="h-full w-full flex min-w-0 min-h-0">
        {layoutMode !== "3d" && (
          <div
            style={{ width: layoutMode === "split" ? `${splitRatio * 100}%` : "100%" }}
            className="h-full min-w-0"
          >
            <Molecule2DCanvas
              atoms={atoms2d?.atoms ?? []}
              bonds={atoms2d?.bonds ?? []}
              annotations={atoms2d?.annotations ?? []}
              styleMetrics={atoms2d?.style_metrics}
              lintIssues={lintReport?.issues ?? []}
              truncated={Boolean(atoms2d?.truncated)}
              totalAtoms={summary?.num_atoms ?? 0}
              selectedIndices={selectedIndices}
              onSelectIndices={setSelectedIndices}
              darkTheme={!isLightTheme(theme)}
              showAtomIds={showAtomIds}
              activeTool={activeTool}
              activeElementZ={activeElementZ}
              activeRing={activeRing}
              onAddAtom={(params) => void runTask("添加原子", () => molApi.addAtom(params))}
              onChangeElement={(aid, z) => void runTask("修改元素", () => molApi.changeElement(aid, z))}
              onAddBond={(a, b) => void runTask("新建化学键", () => molApi.addBond(a, b, 1))}
              onCycleBond={(bid) => void runTask("切换键级", () => molApi.cycleBondOrder(bid))}
              onSetBondOrder={(bid, order) => void runTask("设置键级", () => molApi.setBondOrder(bid, order))}
              onSetBondStereo={(bid, stereo) => void runTask("设置立体键", () => molApi.setBondStereo(bid, stereo))}
              onSetAtomCharge={(aid, q) => void runTask("设置原子电荷", () => molApi.setAtomCharge(aid, q))}
              onSetAtomProps2D={(p) => void runTask("更新原子 2D 属性", () => molApi.setAtomProps2D(p))}
              onAddChain={(p) => void runTask("绘制无环碳链", () => molApi.addChain(p))}
              onDuplicateSelection={(ids) => void runTask("复制选中片段", () => molApi.duplicateSelection(ids))}
              onMoveAtoms2D={(moves) => void runTask("变换选中原子", () => molApi.moveAtoms2D(moves))}
              onAddAnnotation={(ann) => void runTask("添加注释", () => molApi.editAnnotation({ action: "add", annotation: ann }))}
              onDeleteAtom={(aid) => void runTask("删除原子", () => molApi.deleteAtoms([aid]))}
              onDeleteBond={(bid) => void runTask("删除化学键", () => molApi.deleteBond(bid))}
              onAddRing={(params) =>
                void runTask("插入环系", () =>
                  molApi.addRing({
                    size: activeRing.size,
                    aromatic: activeRing.aromatic,
                    hetero: activeRing.hetero,
                    ...params,
                  })
                )
              }
              onInsertFragment={(anchorAtomId) =>
                void runTask("接枝 3D 片段", () =>
                  molApi.insertFragment({
                    fragment_id: activeFragmentId,
                    anchor_atom_id: anchorAtomId,
                    attach_to_existing: anchorAtomId !== undefined,
                  })
                )
              }
              onMoveAtom={(aid, p2) => void runTask("移动原子", () => molApi.moveAtom(aid, p2))}
              onClean3D={() => void handleClean3D()}
              onDeClash2D={() => void handleDeClash2D()}
              onExportCdxml={() => void handleExportCdxml()}
              onFitCamera={triggerFitCamera}
              onOpenPeriodicTable={() => setPeriodicModalOpen(true)}
            />
          </div>
        )}

        {layoutMode === "split" && (
          <div
            role="separator"
            aria-orientation="vertical"
            className="w-1 shrink-0 cursor-col-resize hover:bg-[var(--accent-primary)] transition-colors"
            style={{ backgroundColor: "var(--border-subtle)" }}
            onDoubleClick={() => setSplitRatio(0.45)}
            onMouseDown={() => {
              const onMove = (ev: MouseEvent) => {
                const rect = containerRef.current?.getBoundingClientRect();
                if (!rect) return;
                setSplitRatio((ev.clientX - rect.left) / Math.max(1, rect.width));
              };
              const onUp = () => {
                window.removeEventListener("mousemove", onMove);
                window.removeEventListener("mouseup", onUp);
              };
              window.addEventListener("mousemove", onMove);
              window.addEventListener("mouseup", onUp);
            }}
          />
        )}

        {layoutMode !== "2d" && (
          <div className="flex-1 h-full min-w-0">
            <Viewport3D
              data={binary}
              reprMode={reprMode}
              onChangeRepr={setReprMode}
              atomScale={atomScale}
              onChangeAtomScale={setAtomScale}
              bondScale={bondScale}
              onChangeBondScale={setBondScale}
              showHydrogens={showHydrogens}
              onToggleHydrogens={() => setShowHydrogens(!showHydrogens)}
              showCell={showCell}
              onToggleCell={() => setShowCell(!showCell)}
              showAxes={showAxes}
              onToggleAxes={() => setShowAxes(!showAxes)}
              darkTheme={!isLightTheme(theme)}
              selectedIndices={selectedIndices}
              onSelectIndices={setSelectedIndices}
              fitNonce={fitNonce}
              onFitCamera={triggerFitCamera}
            />
          </div>
        )}
      </div>

      <EditorTopActionStrip
        layoutMode={layoutMode}
        setLayoutMode={setLayoutMode}
        splitRatio={splitRatio}
        setSplitRatio={setSplitRatio}
        showAtomIds={showAtomIds}
        setShowAtomIds={setShowAtomIds}
        runSmiles={(smiles) => void runTask(`生成 ${smiles}`, () => molApi.buildSmiles(smiles, smiles))}
        onClean3D={() => void handleClean3D()}
        isCleaning={isCleaning}
        measurementResult={measurementResult}
        setAiDrawerOpen={setAiDrawerOpen}
        inspectorOpen={inspectorOpen}
        setInspectorOpen={setInspectorOpen}
        opvHubOpen={opvHubOpen}
        onOpvHub={() => setOpvHubOpen(true)}
        toolLayerOpen={toolLayerOpen}
        setToolLayerOpen={setToolLayerOpen}
        fragmentsOpen={fragmentsOpen}
        setFragmentsOpen={setFragmentsOpen}
        coordinatesOpen={coordinatesOpen}
        setCoordinatesOpen={setCoordinatesOpen}
        calculationOpen={calculationOpen}
        setCalculationOpen={setCalculationOpen}
        orbitalsOpen={orbitalsOpen}
        setOrbitalsOpen={setOrbitalsOpen}
        aiCopilotOpen={aiCopilotOpen}
        setAiCopilotOpen={setAiCopilotOpen}
      />
      {/* Sleek Left Chemical Tool Rail with Popover Drawers */}
      {toolLayerOpen && (
        <ChemicalToolRail
          activeTool={activeTool}
          setActiveTool={setActiveTool}
          activeElementZ={activeElementZ}
          setActiveElementZ={setActiveElementZ}
          activeRing={activeRing}
          setActiveRing={setActiveRing}
          activeFragmentId={activeFragmentId}
          setActiveFragmentId={setActiveFragmentId}
          elements={elements}
          fragments={fragments}
          ringTemplates={DEFAULT_RING_TEMPLATES}
          onOpenPeriodicTable={() => setPeriodicModalOpen(true)}
          onClean3D={() => void handleClean3D()}
          onDeClash2D={() => void handleDeClash2D()}
          onToggleLinter={() => setLinterOpen((v) => !v)}
          onOpenPolymerStudio={() => setPolymerOpen(true)}
          onToggleMotifLibrary={() => setMotifOpen((v) => !v)}
          onExportCdxml={() => void handleExportCdxml()}
          clashCount={lintReport ? lintReport.error_count + lintReport.clash_count : 0}
          isCleaning={isCleaning}
        />
      )}

      <LinterPanel
        open={linterOpen}
        onClose={() => setLinterOpen(false)}
        report={lintReport}
        loading={lintLoading}
        onRefresh={() => void refreshLint()}
        onDeClash={() => void handleDeClash2D()}
        onAlignLocks={() => void handleAlignLocks()}
        onFixIssue={(issue) => void handleFixIssue(issue)}
        onJumpToAtoms={(atomIds) => {
          if (!atoms2d) return;
          const idxs = atoms2d.atoms
            .filter((a) => atomIds.includes(a.atom_id))
            .map((a) => a.index);
          setSelectedIndices(idxs);
        }}
      />

      {polymerOpen && (
        <Suspense fallback={null}>
          <PolymerStudioModal
            open={polymerOpen}
            onClose={() => setPolymerOpen(false)}
            moleculeName={summary?.name ?? "Monomer"}
            onAssemble={(ra, rb, brk, opts) =>
          void runTask("拼接聚合物", () => molApi.assemblePolymer2D(ra, rb, brk, opts))
            }
          />

        </Suspense>
      )}

      <MotifLibraryDrawer
        open={motifOpen}
        onClose={() => setMotifOpen(false)}
        scaffolds={scaffolds}
        onLoadSmiles={(smiles, name) =>
          void runTask(`载入母核 ${name}`, () => molApi.buildSmiles(smiles, name))
        }
      />

      <PeriodicTableModal
        open={periodicModalOpen}
        onClose={() => setPeriodicModalOpen(false)}
        elements={elements}
        activeElementZ={activeElementZ}
        selectedAtomCount={selectedIndices.length}
        onSelectElement={(z, replaceSelected) => {
          setActiveElementZ(z);
          if (replaceSelected && selectedIndices.length > 0 && atoms2d) {
            const aid = atoms2d.atoms[selectedIndices[0]]?.atom_id;
            if (typeof aid === "number") {
              void runTask("替换选中原子元素", () => molApi.changeElement(aid, z));
              return;
            }
          }
          setActiveTool("atom");
        }}
      />

      {opvHubOpen && (
        <Suspense fallback={null}>
          <OpvPipelineModal open onClose={() => setOpvHubOpen(false)} />
        </Suspense>
      )}

      {/* Floating Scientific HUD Layers */}
      <FragmentsLayer isOpen={fragmentsOpen} onClose={() => setFragmentsOpen(false)} />
      {coordinatesOpen && (
        <Suspense fallback={null}>
          <CoordinatesTableModal isOpen onClose={() => setCoordinatesOpen(false)} />
        </Suspense>
      )}
      {calculationOpen && (
        <Suspense fallback={null}>
          <CalculationSetupModal isOpen onClose={() => setCalculationOpen(false)} />
        </Suspense>
      )}
      {orbitalsOpen && (
        <Suspense fallback={null}>
          <OrbitalLadderModal isOpen onClose={() => setOrbitalsOpen(false)} />
        </Suspense>
      )}
      {aiCopilotOpen && (
        <Suspense fallback={null}>
          <AiCopilotLayer isOpen onClose={() => setAiCopilotOpen(false)} />
        </Suspense>
      )}
    </div>
  );
};
