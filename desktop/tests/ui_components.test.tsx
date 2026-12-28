import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { StructureThumbnail2D } from "../src/components/common/StructureThumbnail2D";
import { EnergyLadderChart } from "../src/components/charts/EnergyLadderChart";
import { AnalysisPlotChart } from "../src/components/charts/AnalysisPlotChart";
import { EvapSlabPanel } from "../src/components/editor/opv/EvapSlabPanel";
import { BatchIngestPanel } from "../src/components/editor/opv/BatchIngestPanel";
import { molApi } from "../src/services/api";
import { CHART_THEMES, exportEcoFigStyleV1, parseEcoFigStyleV1 } from "../src/utils/chartTheme";
import { perceiveDoubleBondEZ, perceiveStereocenterRS, rotatePoint2D } from "../src/components/editor/render2d";

describe("MolForge Studio Scientific UI Components", () => {
  it("renders StructureThumbnail2D vector bonds cleanly and handles empty state", () => {
    const { container, rerender } = render(<StructureThumbnail2D preview={null} />);
    expect(screen.getByText("无二维结构")).toBeTruthy();

    rerender(
      <StructureThumbnail2D
        preview={{
          atoms: [
            { index: 0, symbol: "C", atomic_num: 6, x2: 0, y2: 0, color: [140, 140, 140] },
            { index: 1, symbol: "O", atomic_num: 8, x2: 1.2, y2: 0, color: [240, 60, 60] },
          ],
          bonds: [{ i: 0, j: 1, order: 2, aromatic: false }],
        }}
      />
    );
    expect(container.querySelectorAll("line").length).toBe(2);
    expect(screen.getByText("O")).toBeTruthy();
  });

  it("renders EnergyLadderChart with real TB values and eV axis", () => {
    render(
      <EnergyLadderChart
        activeName="咖啡因"
        qcParsed={null}
        tbResult={{
          molecule_name: "咖啡因",
          homo_ev: -5.965,
          lumo_ev: -2.05,
          gap_ev: 3.915,
          references: [{ name: "PM6 (经典给体)", homo_ev: -5.5, lumo_ev: -3.61, color: "#60A5FA" }],
        }}
      />
    );
    expect(screen.getByText(/HOMO \/ LUMO Energy Ladder/)).toBeTruthy();
    expect(screen.getByText(/H -5\.96/)).toBeTruthy();
    expect(screen.getByText(/Eg=3.92 eV/)).toBeTruthy();
  });

  it("renders AnalysisPlotChart empty state and XY curve plot", () => {
    const { rerender } = render(<AnalysisPlotChart result={null} />);
    expect(screen.getByText("尚未运行分析项")).toBeTruthy();

    rerender(
      <AnalysisPlotChart
        result={{
          analysis_id: "WFN-02",
          title: "HOMO/LUMO 轨道能量序列",
          status: "completed",
          summary: "已计算前线轨道",
          metrics: { homo_ev: -5.96 },
          plot_x: [1, 2, 3],
          plot_y: [-6.4, -5.96, -2.05],
          x_label: "Orbital Index",
          y_label: "Energy (eV)",
        }}
      />
    );
    expect(screen.getByText("WFN-02")).toBeTruthy();
    expect(screen.getByText("Energy (eV)")).toBeTruthy();
  });

  it("round-trips ecofig.style.v1 contract and enforces clean ACS no-grid default", () => {
    expect(CHART_THEMES["acs-bold"].showGridDefault).toBe(false);
    expect(CHART_THEMES["cn-thesis"].bg).toBe("#ffffff");
    const spec = exportEcoFigStyleV1("acs-bold", "okabe-ito", 3.25, 2.45, 600);
    const parsed = parseEcoFigStyleV1(JSON.stringify(spec));
    expect(parsed.schema).toBe("ecofig.style.v1");
    expect(parsed.dpi).toBe(600);
    expect(parsed.colors[0]).toBe("#0072B2");
  });

  it("perceives 2D double-bond (E)/(Z) stereochemistry accurately", () => {
    const mkAtom = (index: number, symbol: string, atomic_num: number, x2: number, y2: number) => ({
      index,
      atom_id: index,
      display_id: index + 1,
      symbol,
      atomic_num,
      x2,
      y2,
      x: x2,
      y: y2,
      z: 0,
      formal_charge: 0,
      color: [0, 0, 0] as [number, number, number],
    });
    // Trans (E)-1,2-difluoroethene: F atoms on opposite sides of C=C
    const atomsE = [
      mkAtom(0, "C", 6, 0, 0),
      mkAtom(1, "C", 6, 1.34, 0),
      mkAtom(2, "F", 9, -0.7, 1.0),
      mkAtom(3, "F", 9, 2.04, -1.0),
    ];
    const bonds = [
      { bond_id: 0, i: 0, j: 1, order: 2, aromatic: false },
      { bond_id: 1, i: 0, j: 2, order: 1, aromatic: false },
      { bond_id: 2, i: 1, j: 3, order: 1, aromatic: false },
    ];
    expect(perceiveDoubleBondEZ(bonds[0], atomsE, bonds)).toBe("E");

    // Cis (Z)-1,2-difluoroethene: F atoms on same side
    const atomsZ = [atomsE[0], atomsE[1], atomsE[2], mkAtom(3, "F", 9, 2.04, 1.0)];
    expect(perceiveDoubleBondEZ(bonds[0], atomsZ, bonds)).toBe("Z");

    // Endocyclic 5-membered ring C=N bond (e.g. Caffeine imidazole) must NOT emit (E)/(Z)
    const ringAtoms = [
      mkAtom(0, "C", 6, 0, 0),
      mkAtom(1, "N", 7, 1.3, 0),
      mkAtom(2, "C", 6, 1.7, 1.2),
      mkAtom(3, "C", 6, 0.65, 2.0),
      mkAtom(4, "N", 7, -0.4, 1.2),
    ];
    const ringBonds = [
      { bond_id: 0, i: 0, j: 1, order: 2, aromatic: false },
      { bond_id: 1, i: 1, j: 2, order: 1, aromatic: false },
      { bond_id: 2, i: 2, j: 3, order: 2, aromatic: false },
      { bond_id: 3, i: 3, j: 4, order: 1, aromatic: false },
      { bond_id: 4, i: 4, j: 0, order: 1, aromatic: false },
    ];
    expect(perceiveDoubleBondEZ(ringBonds[0], ringAtoms, ringBonds)).toBeNull();
  });

  it("perceives 2D tetrahedral (R)/(S) stereocenters and rotates points accurately", () => {
    const mkAtom = (index: number, symbol: string, atomic_num: number, x2: number, y2: number) => ({
      index,
      atom_id: index,
      display_id: index + 1,
      symbol,
      atomic_num,
      x2,
      y2,
      x: x2,
      y: y2,
      z: 0,
      formal_charge: 0,
      color: [0, 0, 0] as [number, number, number],
    });
    // C at origin: Br(35) top, Cl(17) right, F(9) left, H(1) dash (-z) => CW 1->2->3 => (R)
    const atomsRS = [
      mkAtom(0, "C", 6, 0, 0),
      mkAtom(1, "Br", 35, 0, 1.5),
      mkAtom(2, "Cl", 17, 1.5, 0),
      mkAtom(3, "F", 9, -1.5, 0),
      mkAtom(4, "H", 1, 0, -1.0),
    ];
    const bondsR = [
      { bond_id: 0, i: 0, j: 1, order: 1, aromatic: false, stereo: "none" as const },
      { bond_id: 1, i: 0, j: 2, order: 1, aromatic: false, stereo: "none" as const },
      { bond_id: 2, i: 0, j: 3, order: 1, aromatic: false, stereo: "none" as const },
      { bond_id: 3, i: 0, j: 4, order: 1, aromatic: false, stereo: "dash" as const },
    ];
    expect(perceiveStereocenterRS(atomsRS[0], atomsRS, bondsR)).toBe("R");

    // Flip H to wedge (+z) => (S)
    const bondsS = [...bondsR.slice(0, 3), { ...bondsR[3], stereo: "wedge" as const }];
    expect(perceiveStereocenterRS(atomsRS[0], atomsRS, bondsS)).toBe("S");

    // Achiral (two F atoms) => null
    const achiralAtoms = [...atomsRS.slice(0, 2), mkAtom(2, "F", 9, 1.5, 0), atomsRS[3], atomsRS[4]];
    expect(perceiveStereocenterRS(achiralAtoms[0], achiralAtoms, bondsR)).toBeNull();

    // 3-coordinate with implicit H inferred opposite single wedge bond
    const triAtoms = atomsRS.slice(0, 4);
    const triBonds = [
      { bond_id: 0, i: 0, j: 1, order: 1, aromatic: false, stereo: "wedge" as const },
      { bond_id: 1, i: 0, j: 2, order: 1, aromatic: false, stereo: "none" as const },
      { bond_id: 2, i: 0, j: 3, order: 1, aromatic: false, stereo: "none" as const },
    ];
    expect(perceiveStereocenterRS(triAtoms[0], triAtoms, triBonds)).toBe("R");

    // Rotation math: rotate (2, 1) around (1, 1) by +90 deg -> (1, 2)
    const [rx, ry] = rotatePoint2D(2, 1, 1, 1, Math.PI / 2);
    expect(rx).toBeCloseTo(1, 6);
    expect(ry).toBeCloseTo(2, 6);
  });

  it("renders BatchIngestPanel, loads sample JSONL, and displays audit queue", async () => {
    const spy = vi.spyOn(molApi, "batchIngestOpv").mockResolvedValueOnce({
      ok: true,
      report: {
        total_records: 3,
        accepted_count: 1,
        needs_review_count: 2,
        rejected_count: 0,
        items: [
          {
            index: 0,
            name: "Y6",
            role: "acceptor",
            doi: "10.1016/j.joule.2019.01.004",
            ok: true,
            needs_review: false,
            polymer_n1_compliant: true,
            lint_errors: 0,
            lint_warnings: 0,
            clash_count: 0,
            issues: [],
          },
          {
            index: 1,
            name: "PM6_draft",
            role: "donor",
            doi: "10.1002/adma.202003021",
            ok: true,
            needs_review: true,
            polymer_n1_compliant: false,
            lint_errors: 0,
            lint_warnings: 0,
            clash_count: 0,
            issues: ["聚合物缺少无星号 (*) 的 n=1 H-capped repeat_unit_smiles"],
          },
        ],
      },
    });
    render(<BatchIngestPanel onError={() => {}} />);
    fireEvent.click(screen.getByText(/填入演示 JSONL/));
    fireEvent.click(screen.getByText("执行批量入湖校验"));
    await waitFor(() => expect(screen.getByText("PM6_draft")).toBeTruthy());
    expect(screen.getByText("缺 n=1")).toBeTruthy();
    spy.mockRestore();
  });

  it("renders EvapSlabPanel with solvent reference pills and forwards report to MD export", () => {
    const applySpy = vi.fn();
    render(
      <EvapSlabPanel
        slabReport={{
          blend_report: {
            box_length_ang: 24.5,
            box_length_nm: 2.45,
            target_density_g_cm3: 0.55,
            effective_density_g_cm3: 0.542,
            total_molecules: 9,
            total_atoms: 120,
            components: [
              { name: "PM6", resname: "PM6", count: 2, atoms_per_molecule: 40 },
              { name: "CLF", resname: "CLF", count: 7, atoms_per_molecule: 5 },
            ],
          },
          box_a_ang: 24.5,
          box_b_ang: 24.5,
          box_c_ang: 54.5,
          vacuum_gap_ang: 30.0,
          evap_z_nm: 3.95,
          energygrps: ["DONOR", "ACCEPTOR", "SOLVENT"],
          solvent_id: "cf",
          solvent_count: 7,
          additive_id: null,
          additive_count: 0,
        }}
        onSlabBuilt={() => {}}
        onApplyToMdExport={applySpy}
        onError={() => {}}
      />
    );
    expect(screen.getByText(/3\.950 nm/)).toBeTruthy();
    fireEvent.click(screen.getByText(/回填至 MD 导出/));
    expect(applySpy).toHaveBeenCalledWith({
      thinFilm3dc: true,
      energygrps: ["DONOR", "ACCEPTOR", "SOLVENT"],
      freezegrps: [],
      evapZNm: 3.95,
    });
  });
});
