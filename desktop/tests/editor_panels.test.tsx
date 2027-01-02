import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { EditorTopActionStrip, type EditorTopActionStripProps } from "../src/components/editor/EditorTopActionStrip";
import { computeGeometryMeasurement } from "../src/components/editor/measurement";
import type { Atom2DItem } from "../src/types/studio";

const atom = (index: number, x: number, y: number, z: number, symbol = "C"): Atom2DItem => ({
  index,
  atom_id: index,
  display_id: index + 1,
  symbol,
  atomic_num: 6,
  x2: x,
  y2: y,
  x,
  y,
  z,
  formal_charge: 0,
  color: [0, 0, 0],
});

const stripProps = (overrides: Partial<EditorTopActionStripProps> = {}): EditorTopActionStripProps => ({
  layoutMode: "split",
  setLayoutMode: vi.fn(),
  splitRatio: 0.5,
  setSplitRatio: vi.fn(),
  showAtomIds: false,
  setShowAtomIds: vi.fn(),
  runSmiles: vi.fn(),
  onClean3D: vi.fn(),
  isCleaning: false,
  measurementResult: null,
  setAiDrawerOpen: vi.fn(),
  inspectorOpen: false,
  setInspectorOpen: vi.fn(),
  opvHubOpen: false,
  onOpvHub: vi.fn(),
  toolLayerOpen: true,
  setToolLayerOpen: vi.fn(),
  fragmentsOpen: false,
  setFragmentsOpen: vi.fn(),
  coordinatesOpen: false,
  setCoordinatesOpen: vi.fn(),
  calculationOpen: false,
  setCalculationOpen: vi.fn(),
  orbitalsOpen: false,
  setOrbitalsOpen: vi.fn(),
  aiCopilotOpen: false,
  setAiCopilotOpen: vi.fn(),
  ...overrides,
});

describe("computeGeometryMeasurement", () => {
  it("computes a two-atom distance with Angstrom precision", () => {
    expect(computeGeometryMeasurement([atom(0, 0, 0, 0), atom(1, 1, 2, 2)], [0, 1])).toMatchObject({
      type: "distance",
      value: "3.000 Å",
    });
  });

  it("computes a bond angle and signed dihedral, including coplanar and collinear branches", () => {
    expect(computeGeometryMeasurement([atom(0, 1, 0, 0), atom(1, 0, 0, 0), atom(2, 0, 1, 0)], [0, 1, 2])).toMatchObject({
      type: "angle",
      value: "90.0°",
    });
    expect(computeGeometryMeasurement([atom(0, 0, 0, 0), atom(1, 1, 0, 0), atom(2, 1, 1, 0), atom(3, 1, 1, 1)], [0, 1, 2, 3])).toMatchObject({
      type: "dihedral",
      value: "90.00°",
    });
    expect(computeGeometryMeasurement([atom(0, 0, 0, 0), atom(1, 1, 0, 0), atom(2, 2, 0, 0), atom(3, 3, 0, 0)], [0, 1, 2, 3])?.value).toBe("共线原子，二面角无定义");
    expect(computeGeometryMeasurement([atom(0, 0, 0, 0), atom(1, 1, 0, 0), atom(2, 1, 1, 0), atom(3, 0, 1, 0)], [0, 1, 2, 3])?.value).toContain("共平面");
  });

  it("returns null for fewer than two selected atoms", () => {
    expect(computeGeometryMeasurement([atom(0, 0, 0, 0)], [0])).toBeNull();
    expect(computeGeometryMeasurement(undefined, [])).toBeNull();
  });
});

describe("EditorTopActionStrip", () => {
  it("toggles between collapsed and expanded states", () => {
    render(<EditorTopActionStrip {...stripProps()} />);
    fireEvent.click(screen.getByTitle("折叠顶部控制栏"));
    expect(screen.getByTitle("展开工作区控制栏")).toBeTruthy();
    fireEvent.click(screen.getByTitle("展开工作区控制栏"));
    expect(screen.getByTitle("折叠顶部控制栏")).toBeTruthy();
  });

  it("trims and submits SMILES, clears input, and exposes clean/ID/measurement controls", () => {
    const runSmiles = vi.fn();
    const onClean3D = vi.fn();
    const setShowAtomIds = vi.fn();
    render(
      <EditorTopActionStrip
        {...stripProps({ runSmiles, onClean3D, setShowAtomIds, measurementResult: { type: "distance", label: "距离 (C#0-C#1)", value: "1.000 Å" } })}
      />,
    );
    const input = screen.getByPlaceholderText("输入 SMILES 生成分子...");
    fireEvent.change(input, { target: { value: "  CCO  " } });
    fireEvent.submit(input.closest("form") as HTMLFormElement);
    expect(runSmiles).toHaveBeenCalledWith("CCO");
    expect((input as HTMLInputElement).value).toBe("");
    fireEvent.click(screen.getByRole("button", { name: "3D 优化" }));
    fireEvent.click(screen.getByRole("button", { name: "#ID" }));
    expect(onClean3D).toHaveBeenCalledTimes(1);
    expect(setShowAtomIds).toHaveBeenCalledWith(true);
    expect(screen.getByText("1.000 Å")).toBeTruthy();
  });

  it("switches viewport modes, shows split presets, and triggers HUD layers", () => {
    const props = stripProps();
    render(<EditorTopActionStrip {...props} />);
    fireEvent.click(screen.getByRole("button", { name: "2D 画布" }));
    fireEvent.click(screen.getByRole("button", { name: "3D 视口" }));
    fireEvent.click(screen.getByRole("button", { name: "65:35" }));
    fireEvent.click(screen.getByRole("button", { name: "碎片库" }));
    fireEvent.click(screen.getByRole("button", { name: "坐标" }));
    fireEvent.click(screen.getByRole("button", { name: "计算" }));
    fireEvent.click(screen.getByRole("button", { name: "能级" }));
    fireEvent.click(screen.getByRole("button", { name: "AI" }));
    expect(props.setLayoutMode).toHaveBeenNthCalledWith(1, "2d");
    expect(props.setLayoutMode).toHaveBeenNthCalledWith(2, "3d");
    expect(props.setSplitRatio).toHaveBeenCalledWith(0.65);
    expect(props.setFragmentsOpen).toHaveBeenCalled();
    expect(props.setCoordinatesOpen).toHaveBeenCalled();
    expect(props.setCalculationOpen).toHaveBeenCalled();
    expect(props.setOrbitalsOpen).toHaveBeenCalled();
    expect(props.setAiCopilotOpen).toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "属性" }));
    expect(props.setAiDrawerOpen).toHaveBeenCalledWith(false);
    expect(props.setInspectorOpen).toHaveBeenCalledWith(true);
  });
});
