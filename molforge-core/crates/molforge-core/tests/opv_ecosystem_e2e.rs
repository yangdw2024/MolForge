use molforge_core::engines::{ActiveRunGuard, EnginePaths};
use molforge_core::io;
use molforge_core::opv_ecosystem::{
    build_periodic_blend_box_3d, build_pi_pi_dimer_3d, export_dynamol_run_bundle,
    export_opv_molecule_v1, extract_literature_structure, handoff_to_ecosystem_tool,
    import_opv_molecule_v1, MdBundleExportRequest, OpvDeviceMetrics, OpvSourceMeta,
    DYNAMOL_BUNDLE_SCHEMA, MOLNOVA_SCENE_SCHEMA, OPV_MOLECULE_SCHEMA,
};
use molforge_core::presets;

#[test]
fn end_to_end_opv_molecule_v1_to_dimer_box_calchem_and_dynamol_bundle() {
    // 1. Literature scaffold extraction -> opv.molecule.v1 -> 2D/3D validation
    let base_mol = presets::build_preset("caffeine").expect("preset");
    let contract = export_opv_molecule_v1(
        &base_mol,
        "acceptor",
        "CN1C=NC2=C1C(=O)N(C(=O)N2C)C",
        Some("CN1C=NC2=C1C(=O)N(C(=O)N2C)C".into()),
        Some("small_molecule".into()),
        None,
        None,
        OpvSourceMeta {
            doi: "10.1002/adma.202600001".into(),
            title: "End-to-End OPV Closed Loop Test".into(),
            extraction_method: "ocsr_pdf_figure".into(),
            confidence: 0.97,
        },
        OpvDeviceMetrics {
            blend_partner: Some("PM6".into()),
            pce_pct: Some(19.6),
            voc_v: Some(0.87),
            jsc_ma_cm2: Some(28.4),
            ff_pct: Some(79.3),
        },
        true,
    );
    assert_eq!(contract.schema, OPV_MOLECULE_SCHEMA);

    let (imported, verify_rep) =
        import_opv_molecule_v1(&contract, None).expect("import opv.molecule.v1");
    assert_eq!(imported.atoms.len(), base_mol.atoms.len());
    assert!(verify_rep.chemistry_validation.valid);
    assert_eq!(verify_rep.lint_report.error_count, 0);

    // 1b. Random terpolymer opv.molecule.v1 contract metadata preservation (n=1 + unit2 + molar fraction)
    let terpoly_contract = export_opv_molecule_v1(
        &base_mol,
        "donor",
        "c1ccsc1",
        Some("c1ccsc1".into()),
        Some("random_terpolymer".into()),
        Some("c1cc(F)sc1".into()),
        Some(0.80),
        OpvSourceMeta::default(),
        OpvDeviceMetrics::default(),
        true,
    );
    assert_eq!(
        terpoly_contract.molecule.polymer_class.as_deref(),
        Some("random_terpolymer")
    );
    assert_eq!(terpoly_contract.molecule.unit1_mol_frac, Some(0.80));
    let (_, terpoly_rep) =
        import_opv_molecule_v1(&terpoly_contract, None).expect("import terpolymer");
    assert_eq!(
        terpoly_rep.contract.molecule.unit2_smiles.as_deref(),
        Some("c1cc(F)sc1")
    );

    // 2. Build 3D pi-pi donor-acceptor dimer
    let donor = presets::build_preset("benzene").expect("benzene");
    let (dimer, dimer_rep) =
        build_pi_pi_dimer_3d(&donor, &imported, 3.45, 0.5, 0.0, 15.0).expect("build dimer");
    assert_eq!(dimer.atoms.len(), donor.atoms.len() + imported.atoms.len());
    assert!(dimer_rep.min_intermolecular_distance_ang >= 1.65);

    // 3. Build periodic blend box
    let (blend_box, box_rep) =
        build_periodic_blend_box_3d(&[(&donor, "donor", 2), (&imported, "acceptor", 2)], 0.35)
            .expect("periodic blend box");
    assert_eq!(box_rep.total_molecules, 4);
    assert!(blend_box.cell.is_some());

    // 4. Unified 9-engine QC input card generators
    let cc_card = io::write_calchem_input(&imported, "B3LYP", "def2-SVP", 0, 1, true);
    assert!(cc_card.contains("calchem opt"));
    let gjf_card = io::write_gjf(&imported, "B3LYP", "6-31G(d)", 0, 1, true);
    assert!(gjf_card.contains("#p B3LYP/6-31G(d) Opt"));
    let orca_card = io::write_orca_inp(&imported, "B3LYP", "def2-SVP", 0, 1, true);
    assert!(orca_card.contains("! B3LYP def2-SVP Opt"));
    let rest_card = io::write_rest_ctrl(&imported, "b3lyp", "def2-svp", 0, 1);
    assert!(rest_card.contains("[ctrl]"));
    let pyscf_card = io::write_pyscf_script(&imported, "B3LYP", "def2-svp", 0, 1, false);
    assert!(pyscf_card.contains("from pyscf import gto, scf, dft"));
    let xtb_card = io::write_xtb_input(&imported, "gfn2", 0, 1);
    assert!(xtb_card.contains("--gfn 2"));
    let qchem_card = io::write_qchem_inp(&imported, "wB97X-D", "def2-SVP", 0, 1, true);
    assert!(qchem_card.contains("$rem") && qchem_card.contains("wB97X-D"));
    let cp2k_card = io::write_cp2k_inp(&blend_box, "PBE", "DZVP-MOLOPT-SR-GTH", 0, 1, false);
    assert!(cp2k_card.contains("&FORCE_EVAL") && cp2k_card.contains("Quickstep"));
    let vasp_card = io::write_poscar(&blend_box);
    assert!(vasp_card.contains("Direct") || vasp_card.contains("Cartesian"));

    // 5. Export dynamol.run_bundle.v1 + molnova.scene.v1 + provenance.v1
    let tmp = std::env::temp_dir().join(format!("molforge_opv_e2e_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let bundle_res = export_dynamol_run_bundle(
        &blend_box,
        &tmp,
        &MdBundleExportRequest {
            engine: "dynamol".into(),
            temp_k: 300.0,
            dt_ps: 0.002,
            nsteps: 10_000,
            include_lammps: true,
            source_smiles: Some("CN1C=NC2=C1C(=O)N(C(=O)N2C)C".into()),
        },
    )
    .expect("export dynamol.run_bundle.v1");

    assert_eq!(bundle_res.schema, DYNAMOL_BUNDLE_SCHEMA);
    assert!(!bundle_res.sha256_chain.smiles_or_2d_sha256.is_empty());
    assert!(!bundle_res.sha256_chain.conformer_3d_xyz_sha256.is_empty());
    assert!(!bundle_res.sha256_chain.forcefield_itp_sha256.is_empty());

    // Ensure system.top contains ONLY relative #include paths (zero Windows drive colons or leading slashes!)
    let top_content = std::fs::read_to_string(tmp.join("system.top")).expect("read system.top");
    assert!(top_content.contains("#include \"itp/"));
    assert!(!top_content.contains(":\\") && !top_content.contains(":/"));

    // Ensure molnova_scene.json conforms to molnova.scene.v1
    let scene_raw =
        std::fs::read_to_string(&bundle_res.molnova_scene_path).expect("read molnova scene");
    let scene_val: serde_json::Value = serde_json::from_str(&scene_raw).expect("parse scene json");
    assert_eq!(scene_val["schema"], MOLNOVA_SCENE_SCHEMA);
    assert_eq!(scene_val["dpi"], 600);

    // 6. Handoff manifest check for MolNova and WaveCraft
    let handoff_dir = tmp.join("handoff");
    let mn_handoff = handoff_to_ecosystem_tool(
        &imported,
        "molnova",
        &handoff_dir,
        None,
        false,
        &EnginePaths::default(),
    )
    .expect("molnova handoff");
    assert!(mn_handoff.ok);
    assert!(std::path::Path::new(&mn_handoff.artifact_path).is_file());

    let wc_handoff = handoff_to_ecosystem_tool(
        &imported,
        "wavecraft",
        &handoff_dir,
        None,
        false,
        &EnginePaths::default(),
    )
    .expect("wavecraft handoff");
    assert!(wc_handoff.ok);
    assert!(std::path::Path::new(&wc_handoff.artifact_path).is_file());

    // 7. ActiveRunGuard RAII scratch directory cleanup check
    let scratch_guard_dir = tmp.join("guard_scratch");
    std::fs::create_dir_all(&scratch_guard_dir).expect("create guard dir");
    std::fs::write(scratch_guard_dir.join("dummy.tmp"), b"test").expect("write dummy");
    {
        let _guard = ActiveRunGuard::new(scratch_guard_dir.clone(), true);
        assert!(scratch_guard_dir.is_dir());
    }
    assert!(!scratch_guard_dir.exists());

    // 8. Negative guardrail when OCSR has neither weights nor hint/manual SMILES
    let no_ocsr = extract_literature_structure(
        None,
        None,
        None,
        "acceptor",
        "",
        None,
        None,
        None,
        &EnginePaths::default(),
    );
    assert!(no_ocsr.is_err());

    let _ = std::fs::remove_dir_all(&tmp);
}
