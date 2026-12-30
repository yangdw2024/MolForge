//! v0.20.0 Round-Trip Losslessness & Golden Determinism Regression Suite.

use molforge_core::cdxml::{parse_cdxml, write_cdxml, CdxmlExportOptions};
use molforge_core::elements;
use molforge_core::engines::EnginePaths;
use molforge_core::hub::HubRegistry;
use molforge_core::io::{
    export_mforge_bytes, import_mforge_bytes, parse_mol_v2000, parse_pdb, parse_xyz, write_gjf,
    write_mol2, write_mol_v2000, write_orca_inp, write_pdb, write_poscar, write_xtb_input,
    write_xyz,
};
use molforge_core::presets::{build_preset, preset_names};
use molforge_core::summary::{formula, molecular_weight};
use molforge_core::workflow::plan_workflow_from_intent;

#[test]
fn periodic_table_embedded_json_is_complete() {
    assert!(elements::all().len() >= 118);
    assert_eq!(elements::symbol_of(1), "H");
    assert_eq!(elements::symbol_of(6), "C");
    assert_eq!(elements::symbol_of(7), "N");
    assert_eq!(elements::symbol_of(8), "O");
    assert_eq!(elements::symbol_of(16), "S");
    assert_eq!(elements::symbol_of(118), "Og");
}

#[test]
fn all_builtin_presets_have_valid_formulas_and_finite_coords() {
    let names = preset_names();
    assert!(names.len() >= 6, "expected at least 6 built-in presets");
    for id in names {
        let mol = build_preset(&id).unwrap_or_else(|| panic!("preset {id} failed to build"));
        assert!(!mol.atoms.is_empty(), "preset {id} has no atoms");
        assert!(!formula(&mol).is_empty(), "preset {id} has empty formula");
        let mw = molecular_weight(&mol);
        assert!(mw.is_finite() && mw > 0.0, "preset {id} invalid MW: {mw}");
        for a in &mol.atoms {
            assert!(
                a.pos[0].is_finite() && a.pos[1].is_finite() && a.pos[2].is_finite(),
                "preset {id} has non-finite 3D coords"
            );
            assert!(
                a.pos2[0].is_finite() && a.pos2[1].is_finite(),
                "preset {id} has non-finite 2D coords"
            );
        }
    }
}

#[test]
fn multiformat_roundtrip_preserves_formula_and_atom_counts() {
    for id in ["benzene", "caffeine"] {
        let orig = build_preset(id).expect("preset must exist");
        let orig_n = orig.atoms.len();
        let orig_formula = formula(&orig);

        // XYZ round-trip
        let xyz = write_xyz(&orig);
        let rt_xyz = parse_xyz(&xyz, id).expect("parse_xyz failed");
        assert_eq!(rt_xyz.atoms.len(), orig_n, "{id} XYZ atom count mismatch");
        assert_eq!(formula(&rt_xyz), orig_formula, "{id} XYZ formula mismatch");

        // MOL V2000 round-trip
        let mol2k = write_mol_v2000(&orig);
        let rt_mol = parse_mol_v2000(&mol2k, id).expect("parse_mol_v2000 failed");
        assert_eq!(rt_mol.atoms.len(), orig_n, "{id} MOL atom count mismatch");
        assert_eq!(rt_mol.bonds.len(), orig.bonds.len(), "{id} MOL bond count mismatch");
        assert_eq!(formula(&rt_mol), orig_formula, "{id} MOL formula mismatch");

        // PDB round-trip
        let pdb = write_pdb(&orig);
        let rt_pdb = parse_pdb(&pdb, id).expect("parse_pdb failed");
        assert_eq!(rt_pdb.atoms.len(), orig_n, "{id} PDB atom count mismatch");
        assert_eq!(formula(&rt_pdb), orig_formula, "{id} PDB formula mismatch");

        // CDXML round-trip
        let cdxml = write_cdxml(
            &orig,
            &CdxmlExportOptions {
                style: orig.style_2d,
                multipage: true,
                include_annotations: true,
            },
        );
        let rt_cdxml = parse_cdxml(&cdxml, id).expect("parse_cdxml failed");
        assert_eq!(rt_cdxml.atoms.len(), orig_n, "{id} CDXML atom count mismatch");
        assert_eq!(formula(&rt_cdxml), orig_formula, "{id} CDXML formula mismatch");

        // Binary MFORGE round-trip
        let mforge_bytes = export_mforge_bytes(&orig).expect("export_mforge_bytes failed");
        let rt_mforge = import_mforge_bytes(&mforge_bytes).expect("import_mforge_bytes failed");
        assert_eq!(rt_mforge.atoms.len(), orig_n, "{id} MFORGE atom count mismatch");
        assert_eq!(rt_mforge.bonds.len(), orig.bonds.len(), "{id} MFORGE bond count mismatch");
        assert_eq!(formula(&rt_mforge), orig_formula, "{id} MFORGE formula mismatch");
    }
}

#[test]
fn quantum_chemistry_exporters_produce_valid_headers() {
    let mol = build_preset("benzene").expect("benzene preset");
    let gjf = write_gjf(&mol, "B3LYP", "6-31G(d)", 0, 1, true);
    assert!(gjf.contains("B3LYP") && gjf.contains("6-31G(d)"));

    let orca = write_orca_inp(&mol, "B3LYP", "def2-SVP", 0, 1, true);
    assert!(orca.contains("B3LYP") && orca.contains("def2-SVP"));

    let xtb = write_xtb_input(&mol, "GFN2-xTB", 0, 1);
    assert!(!xtb.trim().is_empty());

    let mol2 = write_mol2(&mol);
    assert!(mol2.contains("@<TRIPOS>MOLECULE") && mol2.contains("@<TRIPOS>ATOM"));

    let poscar = write_poscar(&mol);
    assert!(!poscar.trim().is_empty());
}

#[test]
fn workflow_intent_planner_is_panic_free_on_arbitrary_queries() {
    let registry = HubRegistry::new();
    let paths = EnginePaths::default();
    for query in ["", "unknown gibberish 12345", "run gromacs md rdf", "xtb opt", "dft scf"] {
        let proposal = plan_workflow_from_intent(query, &registry, &paths, None);
        assert!(!proposal.selected_workflow.id.is_empty());
    }
}
