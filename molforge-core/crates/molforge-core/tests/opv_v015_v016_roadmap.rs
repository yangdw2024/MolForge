use molforge_core::opv_batch::{
    apply_qc_refinement_to_itp, build_multicomponent_slab_3d, build_opv_solvent_template,
    ingest_opv_batch_jsonl, list_opv_solvents,
};
use molforge_core::opv_ecosystem::{export_dynamol_run_bundle, MdBundleExportRequest};
use molforge_core::opv_forcefield::{DihedralTorsionFit, OpvQcCouplingsV1};
use molforge_core::presets::build_preset;

#[test]
fn all_five_opv_solvent_templates_build_valid_3d_geometries() {
    let specs = list_opv_solvents();
    assert_eq!(specs.len(), 5);
    for sp in specs {
        let mol = build_opv_solvent_template(&sp.id).expect(&sp.id);
        assert!(mol.has_3d);
        assert!(mol.atoms.len() >= 5);
        assert!(mol.bonds.len() >= 4);
    }
}

#[test]
fn multicomponent_evaporation_slab_exports_dynamol_3dc_bundle() {
    let donor = build_preset("benzene").unwrap();
    let acceptor = build_preset("caffeine").unwrap();
    let (slab, report) = build_multicomponent_slab_3d(
        &donor,
        2,
        Some(&acceptor),
        2,
        None,
        0,
        Some("cf"),
        4,
        Some("dio"),
        1,
        0.55,
        30.0,
    )
    .expect("slab build");

    assert_eq!(report.blend_report.total_molecules, 9);
    assert!((report.box_c_ang - (report.box_a_ang + 30.0)).abs() < 1e-2);
    assert!(report.energygrps.contains(&"DONOR".to_string()));
    assert!(report.energygrps.contains(&"SOLVENT".to_string()));

    let tmp_dir = std::env::temp_dir().join(format!(
        "molforge_slab_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let req = MdBundleExportRequest {
        engine: "dynamol".into(),
        temp_k: 300.0,
        dt_ps: 0.002,
        nsteps: 1000,
        thin_film_3dc: true,
        energygrps: Some(report.energygrps.clone()),
        freezegrps: Some(vec!["SUBSTRATE".into()]),
        evap_z_nm: Some(report.evap_z_nm),
        ..Default::default()
    };
    let exported = export_dynamol_run_bundle(&slab, &tmp_dir, &req).expect("export bundle");
    let mdp = std::fs::read_to_string(tmp_dir.join("md.mdp")).unwrap();
    assert!(mdp.contains("ewald-geometry          = 3dc"));
    assert!(mdp.contains("energygrps              = DONOR ACCEPTOR SOLVENT ADDITIVE"));
    assert!(mdp.contains("freezegrps              = SUBSTRATE"));

    let wf = std::fs::read_to_string(tmp_dir.join("workflow.json")).unwrap();
    assert!(wf.contains("\"kind\": \"evaporation\""));
    assert!(exported.pairs_count > 0);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn qc_refinement_patches_charges_and_rb_dihedrals_preserving_impropers() {
    let raw_itp = "\
[ moleculetype ]
TEST 3

[ atoms ]
     1     ca      1   TEST     C1      1    0.00000    12.0110
     2     ca      1   TEST     C2      2    0.00000    12.0110
     3     ca      1   TEST     C3      3    0.00000    12.0110
     4     ca      1   TEST     C4      4    0.00000    12.0110

[ dihedrals ]
    1     2     3     4     3     4.0000    0.0000   -4.0000    0.0000    0.0000    0.0000
    1     2     3     4     4   180.0000   10.0000         2
";
    let couplings = OpvQcCouplingsV1 {
        method: "wB97X-D/def2-TZVP".into(),
        charge_model: "resp".into(),
        atomic_charges: vec![0.123, -0.118, 0.055, -0.050],
        dihedral_fits: vec![DihedralTorsionFit {
            ai: 1,
            aj: 2,
            ak: 3,
            al: 4,
            rb_coeffs_kj_mol: [12.5, 0.0, -12.5, 0.0, 0.0, 0.0],
            rmse_kj_mol: Some(0.01),
            source: "calchem_pes".into(),
        }],
        ..Default::default()
    };

    let res = apply_qc_refinement_to_itp(raw_itp, &couplings, 0).expect("refine");
    assert_eq!(res.charges_patched, 4);
    assert_eq!(res.dihedrals_patched, 1);
    assert!(res.net_charge_after.abs() < 1e-4);
    assert!(res.refined_itp.contains("12.5000"));
    assert!(res.refined_itp.contains("180.0000   10.0000         2"));
    assert_eq!(res.refined_itp_sha256.len(), 64);
}

#[test]
fn batch_ingest_enforces_schema_confidence_and_polymer_n1_guard() {
    let jsonl = r#"
{"schema":"opv.molecule.v1","source":{"doi":"10.1002/adma.20260001","confidence":0.95},"molecule":{"name":"Y6","role":"acceptor","smiles":"CCCCCC","polymer_class":"small_molecule"}}
{"schema":"opv.molecule.v1","source":{"doi":"10.1002/adma.20260002","confidence":0.92},"molecule":{"name":"PM6","role":"donor","smiles":"*c1ccsc1*","polymer_class":"alternating_copolymer"}}
{"schema":"opv.molecule.v1","source":{"doi":"10.1002/adma.20260003","confidence":0.62},"molecule":{"name":"NFA-LowConf","role":"acceptor","smiles":"c1ccccc1","polymer_class":"small_molecule"}}
{"schema":"bad.schema","source":{"doi":"10.0/bad","confidence":1.0},"molecule":{"name":"Bad","role":"acceptor","smiles":"C"}}
"#;
    let report = ingest_opv_batch_jsonl(jsonl, None).expect("batch ingest");
    assert_eq!(report.total_records, 4);
    assert_eq!(report.accepted_count, 1);
    assert_eq!(report.needs_review_count, 2);
    assert_eq!(report.rejected_count, 1);
    assert!(!report.items[1].polymer_n1_compliant);
}
