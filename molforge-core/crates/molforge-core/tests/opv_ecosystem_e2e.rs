use molforge_core::engines::{ActiveRunGuard, EnginePaths};
use molforge_core::io;
use molforge_core::opv_ecosystem::{
    build_periodic_blend_box_3d, build_pi_pi_dimer_3d, export_dynamol_run_bundle,
    export_opv_molecule_v1, extract_literature_structure, handoff_to_ecosystem_tool,
    import_opv_molecule_v1, verify_dynamol_run_bundle, MdBundleExportRequest, OpvDeviceMetrics,
    OpvSourceMeta, DYNAMOL_BUNDLE_SCHEMA, MOLNOVA_SCENE_SCHEMA, OPV_MOLECULE_SCHEMA,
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
            ..Default::default()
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

#[test]
fn qc_couplings_rb_dihedral_external_itp_3dc_and_hpc_bundle_e2e() {
    use molforge_core::opv_forcefield::{
        fit_rb_dihedral_from_pes, DihedralTorsionFit, OpvQcCouplingsV1, OPV_QC_COUPLINGS_SCHEMA,
    };

    let mol = presets::build_preset("benzene").expect("benzene");

    // 1. Fit 6-term Ryckaert-Bellemans dihedral from relaxed PES scan
    let scan_points: Vec<(f64, f64)> = (0..=12)
        .map(|k| {
            let deg = (k as f64) * 30.0;
            let psi = (deg - 180.0).to_radians();
            let c = psi.cos();
            (deg, 10.0 + 3.5 * c + 6.0 * c * c)
        })
        .collect();
    let (rb_coeffs, rmse_kj_mol) =
        fit_rb_dihedral_from_pes(&scan_points, false).expect("RB fit");
    assert!(rmse_kj_mol < 0.05);
    let fit = DihedralTorsionFit {
        ai: 1,
        aj: 2,
        ak: 3,
        al: 4,
        rb_coeffs_kj_mol: rb_coeffs,
        rmse_kj_mol: Some(rmse_kj_mol),
        source: "B3LYP/def2-SVP".into(),
    };

    // 2. Build opv.qc_couplings.v1 with partial charges + RB dihedral override
    let mut raw_charges = vec![0.0_f64; mol.atoms.len()];
    if raw_charges.len() >= 2 {
        raw_charges[0] = -0.15;
        raw_charges[1] = 0.15;
    }
    let couplings = OpvQcCouplingsV1 {
        schema: OPV_QC_COUPLINGS_SCHEMA.into(),
        molecule_name: mol.name.clone(),
        engine: "calchem".into(),
        engine_version: "0.9.0".into(),
        method: "B3LYP/def2-SVP".into(),
        charge_model: "RESP".into(),
        atomic_charges: raw_charges,
        dihedral_fits: vec![fit],
        lambda_hole_ev: Some(0.18),
        lambda_electron_ev: Some(0.21),
        v_hole_mev: Some(42.5),
        v_electron_mev: Some(36.0),
        ..Default::default()
    };

    let tmp = std::env::temp_dir().join(format!("molforge_qc_ff_e2e_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);

    let res = export_dynamol_run_bundle(
        &mol,
        &tmp,
        &MdBundleExportRequest {
            engine: "dynamol".into(),
            temp_k: 300.0,
            dt_ps: 0.002,
            nsteps: 20_000,
            include_lammps: false,
            source_smiles: Some("c1ccccc1".into()),
            qc_couplings: Some(couplings),
            external_itp_text: None,
            thin_film_3dc: true,
            hpc_scheduler: Some("slurm".into()),
            ..Default::default()
        },
    )
    .expect("export qc-coupled bundle");

    assert!(res.parameter_provenance.contains("RESP"));
    assert!(res.dihedrals_count > 0);
    assert!(res.pairs_count > 0);
    assert!(tmp.join("qc_couplings.json").is_file());
    assert!(tmp.join("submit_hpc.sh").is_file());
    assert!(tmp.join("verify_provenance.py").is_file());

    let mdp = std::fs::read_to_string(tmp.join("md.mdp")).expect("read md.mdp");
    assert!(mdp.contains("ewald-geometry") && mdp.contains("3dc"));

    let itp_rel = res
        .files
        .iter()
        .find(|f| f.ends_with(".itp"))
        .expect("itp file in bundle");
    let itp = std::fs::read_to_string(tmp.join(itp_rel)).expect("read itp");
    assert!(itp.contains("[ pairs ]"));
    assert!(itp.contains("[ dihedrals ]"));

    // 3. External Sobtop/OpenFF .itp import path
    let ext_itp = "\
; generated by Sobtop\n\
[ atomtypes ]\n\
ca  6  12.0110  0.000  A  0.33997  0.35982\n\
\n\
[ moleculetype ]\n\
SOB_MOL   3\n\
\n\
[ atoms ]\n\
  1  ca  1  SOB  C1  1  0.0000  12.0110\n\
";
    let tmp_ext =
        std::env::temp_dir().join(format!("molforge_ext_itp_e2e_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_ext);
    let ext_res = export_dynamol_run_bundle(
        &mol,
        &tmp_ext,
        &MdBundleExportRequest {
            engine: "dynamol".into(),
            external_itp_text: Some(ext_itp.to_string()),
            ..Default::default()
        },
    )
    .expect("export external itp bundle");
    assert!(ext_res.parameter_provenance.contains("external_itp"));

    let _ = std::fs::remove_dir_all(&tmp);
    let _ = std::fs::remove_dir_all(&tmp_ext);
}

#[test]
fn verify_dynamol_run_bundle_tamper_missing_and_traversal_fail_closed() {
    use molforge_core::opv_forcefield::{OpvQcCouplingsV1, OPV_QC_COUPLINGS_SCHEMA};

    fn export_bundle(dir: &std::path::Path) -> molforge_core::opv_ecosystem::MdBundleExportResult {
        let mol = presets::build_preset("benzene").expect("benzene");
        export_dynamol_run_bundle(
            &mol,
            dir,
            &MdBundleExportRequest {
                engine: "dynamol".into(),
                include_lammps: true,
                source_smiles: Some("c1ccccc1".into()),
                qc_couplings: Some(OpvQcCouplingsV1 {
                    schema: OPV_QC_COUPLINGS_SCHEMA.into(),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .expect("export bundle")
    }

    // 1. Fresh bundle (with opv.qc_couplings.v1 + molnova.scene.v1) verifies green.
    let tmp = std::env::temp_dir().join(format!("molforge_verify_ok_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let res = export_bundle(&tmp);
    assert!(tmp.join("qc_couplings.json").is_file());
    assert!(std::path::Path::new(&res.molnova_scene_path).is_file());

    let ok_report = verify_dynamol_run_bundle(&tmp);
    assert!(
        ok_report.ok,
        "fresh bundle must verify green: {:?}",
        ok_report.errors
    );
    assert!(
        ok_report.checked_files >= 3,
        "checked_files={}",
        ok_report.checked_files
    );
    assert_eq!(ok_report.mismatches, 0);
    assert_eq!(ok_report.missing_files, 0);
    assert_eq!(ok_report.errors.len(), 0);

    // 2. Tamper one product file (the .itp) by a single byte -> mismatch, fail-closed.
    let itp_abs = res
        .files
        .iter()
        .find(|f| f.ends_with(".itp"))
        .cloned()
        .expect("itp path");
    let mut bytes = std::fs::read(&itp_abs).expect("read itp");
    bytes[0] ^= 0xFF;
    std::fs::write(&itp_abs, &bytes).expect("write tampered itp");

    let tampered = verify_dynamol_run_bundle(&tmp);
    assert!(!tampered.ok, "tampered bundle must fail closed");
    assert!(tampered.mismatches >= 1, "mismatches={}", tampered.mismatches);
    let _ = std::fs::remove_dir_all(&tmp);

    // 3. Delete one product file -> missing, fail-closed.
    let tmp2 =
        std::env::temp_dir().join(format!("molforge_verify_missing_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp2);
    let _res2 = export_bundle(&tmp2);
    std::fs::remove_file(tmp2.join("frame.gro")).expect("delete frame.gro");

    let missing = verify_dynamol_run_bundle(&tmp2);
    assert!(!missing.ok, "missing file must fail closed");
    assert!(
        missing.missing_files >= 1,
        "missing_files={}",
        missing.missing_files
    );
    let _ = std::fs::remove_dir_all(&tmp2);

    // 4. Inject a path-traversal artifact into provenance.json -> reject, fail-closed.
    let tmp3 =
        std::env::temp_dir().join(format!("molforge_verify_traversal_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp3);
    let _res3 = export_bundle(&tmp3);
    let prov_path = tmp3.join("provenance.json");
    let mut prov: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&prov_path).expect("read provenance"))
            .expect("parse provenance");
    if let Some(arr) = prov.get_mut("artifacts").and_then(|v| v.as_array_mut()) {
        arr.push(serde_json::json!({
            "role": "other",
            "path": "../escape.txt",
            "format": "txt",
            "size_bytes": 0,
            "sha256": "deadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeef"
        }));
    }
    std::fs::write(&prov_path, serde_json::to_vec_pretty(&prov).expect("serialize provenance"))
        .expect("write provenance");

    let traversal = verify_dynamol_run_bundle(&tmp3);
    assert!(!traversal.ok, "path traversal must fail closed");
    assert!(
        !traversal.errors.is_empty(),
        "expected traversal diagnostic"
    );
    let _ = std::fs::remove_dir_all(&tmp3);
}

#[test]
fn verify_dynamol_run_bundle_cross_version_schema_and_fail_closed_matrix() {
    fn export_base(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "molforge_verify_v045_{tag}_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mol = presets::build_preset("benzene").expect("benzene");
        export_dynamol_run_bundle(
            &mol,
            &dir,
            &MdBundleExportRequest {
                engine: "dynamol".into(),
                include_lammps: false,
                source_smiles: Some("c1ccccc1".into()),
                ..Default::default()
            },
        )
        .expect("export base bundle");
        dir
    }

    fn read_json(path: &std::path::Path) -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(path).expect("read json")).expect("parse json")
    }

    fn write_json(path: &std::path::Path, val: &serde_json::Value) {
        std::fs::write(path, serde_json::to_vec_pretty(val).expect("serialize json"))
            .expect("write json");
    }

    // 1. Legacy minimal bundle (no optional qc_couplings / sha256_chain, uses legacy mdp_file key)
    //    and forward-compatible unknown extra fields across manifests -> verifies green.
    let compat_dir = export_base("compat");
    let mut bundle = read_json(&compat_dir.join("bundle.json"));
    if let Some(obj) = bundle.as_object_mut() {
        obj.remove("sha256_chain");
        obj.remove("qc_couplings_schema");
        if let Some(mdp_val) = obj.remove("mdp") {
            obj.insert("mdp_file".into(), mdp_val);
        }
        obj.insert(
            "future_metadata_v2".into(),
            serde_json::json!({ "campaign": "opv-2027", "schema_hint": "forward-compat" }),
        );
    }
    write_json(&compat_dir.join("bundle.json"), &bundle);

    let mut scene = read_json(&compat_dir.join("outputs").join("molnova_scene.json"));
    if let Some(obj) = scene.as_object_mut() {
        obj.insert("camera_preset_v2".into(), serde_json::json!("isometric"));
    }
    let scene_path = compat_dir.join("outputs").join("molnova_scene.json");
    write_json(&scene_path, &scene);
    let scene_bytes = std::fs::read(&scene_path).expect("read updated scene");
    let scene_sha = {
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(&scene_bytes);
        format!("{:x}", hasher.finalize())
    };

    let mut prov = read_json(&compat_dir.join("provenance.json"));
    if let Some(obj) = prov.as_object_mut() {
        obj.insert("future_provenance_ext".into(), serde_json::json!(true));
    }
    if let Some(arr) = prov.get_mut("artifacts").and_then(|v| v.as_array_mut()) {
        for item in arr.iter_mut() {
            if item
                .get("path")
                .and_then(|v| v.as_str())
                .is_some_and(|p| p.ends_with("molnova_scene.json"))
            {
                if let Some(obj) = item.as_object_mut() {
                    obj.insert("sha256".into(), serde_json::json!(scene_sha));
                }
            }
        }
    }
    write_json(&compat_dir.join("provenance.json"), &prov);

    let compat_report = verify_dynamol_run_bundle(&compat_dir);
    assert!(
        compat_report.ok,
        "legacy minimal + forward-compatible extra fields must verify green: errors={:?}, mismatches={}, missing={}",
        compat_report.errors,
        compat_report.mismatches,
        compat_report.missing_files
    );
    assert!(
        compat_report.checked_files >= 3,
        "expected >= 3 verified artifacts, got {}",
        compat_report.checked_files
    );
    let _ = std::fs::remove_dir_all(&compat_dir);

    // 2. Stripped / empty artifacts bypass attempt -> must fail closed (never ok with 0 files).
    let empty_dir = export_base("empty_artifacts");
    let mut b_empty = read_json(&empty_dir.join("bundle.json"));
    if let Some(obj) = b_empty.as_object_mut() {
        obj.remove("sha256_chain");
    }
    write_json(&empty_dir.join("bundle.json"), &b_empty);
    let mut p_empty = read_json(&empty_dir.join("provenance.json"));
    if let Some(obj) = p_empty.as_object_mut() {
        obj.insert("artifacts".into(), serde_json::json!([]));
    }
    write_json(&empty_dir.join("provenance.json"), &p_empty);

    let empty_report = verify_dynamol_run_bundle(&empty_dir);
    assert!(!empty_report.ok, "empty artifact list must fail closed");
    assert_eq!(empty_report.checked_files, 0);
    assert!(
        empty_report
            .errors
            .iter()
            .any(|e| e.contains("no verifiable artifact")),
        "expected empty-artifact diagnostic, got {:?}",
        empty_report.errors
    );
    let _ = std::fs::remove_dir_all(&empty_dir);

    // 3. Malformed / truncated / empty sha256 digest in provenance.json -> must fail closed.
    let bad_hash_dir = export_base("bad_hash");
    let mut p_bad = read_json(&bad_hash_dir.join("provenance.json"));
    if let Some(arr) = p_bad.get_mut("artifacts").and_then(|v| v.as_array_mut()) {
        if let Some(first) = arr.first_mut().and_then(|v| v.as_object_mut()) {
            first.insert("sha256".into(), serde_json::json!("deadbeef-not-64-hex"));
        }
        arr.push(serde_json::json!({
            "role": "other",
            "path": "frame.gro",
            "format": "gro",
            "sha256": ""
        }));
    }
    write_json(&bad_hash_dir.join("provenance.json"), &p_bad);

    let bad_hash_report = verify_dynamol_run_bundle(&bad_hash_dir);
    assert!(!bad_hash_report.ok, "malformed/empty sha256 must fail closed");
    assert!(
        bad_hash_report
            .errors
            .iter()
            .any(|e| e.contains("invalid sha256")),
        "expected invalid sha256 diagnostic, got {:?}",
        bad_hash_report.errors
    );
    assert!(
        bad_hash_report
            .errors
            .iter()
            .any(|e| e.contains("missing valid 'sha256'")),
        "expected missing sha256 diagnostic, got {:?}",
        bad_hash_report.errors
    );
    let _ = std::fs::remove_dir_all(&bad_hash_dir);

    // 4. Unsupported future schema versions -> fail closed for both bundle.json and provenance.json.
    let v2_bundle_dir = export_base("v2_bundle");
    let mut b_v2 = read_json(&v2_bundle_dir.join("bundle.json"));
    if let Some(obj) = b_v2.as_object_mut() {
        obj.insert("schema".into(), serde_json::json!("dynamol.run_bundle.v2"));
    }
    write_json(&v2_bundle_dir.join("bundle.json"), &b_v2);
    let v2_bundle_report = verify_dynamol_run_bundle(&v2_bundle_dir);
    assert!(!v2_bundle_report.ok, "unsupported bundle schema must fail closed");
    assert!(
        v2_bundle_report
            .errors
            .iter()
            .any(|e| e.contains("unexpected bundle.json schema")),
        "errors={:?}",
        v2_bundle_report.errors
    );
    let _ = std::fs::remove_dir_all(&v2_bundle_dir);

    let v2_prov_dir = export_base("v2_prov");
    let mut p_v2 = read_json(&v2_prov_dir.join("provenance.json"));
    if let Some(obj) = p_v2.as_object_mut() {
        obj.insert(
            "schema_version".into(),
            serde_json::json!("molforge.provenance.v2"),
        );
    }
    write_json(&v2_prov_dir.join("provenance.json"), &p_v2);
    let v2_prov_report = verify_dynamol_run_bundle(&v2_prov_dir);
    assert!(!v2_prov_report.ok, "unsupported provenance schema must fail closed");
    assert!(
        v2_prov_report
            .errors
            .iter()
            .any(|e| e.contains("unexpected provenance.json schema_version")),
        "errors={:?}",
        v2_prov_report.errors
    );
    let _ = std::fs::remove_dir_all(&v2_prov_dir);

    // 5. Corrupt molnova_scene.json -> fail closed.
    let corrupt_dir = export_base("corrupt_scene");
    std::fs::write(
        corrupt_dir.join("outputs").join("molnova_scene.json"),
        b"{not valid json",
    )
    .expect("write corrupt scene");
    let corrupt_report = verify_dynamol_run_bundle(&corrupt_dir);
    assert!(!corrupt_report.ok, "corrupt scene JSON must fail closed");
    assert!(!corrupt_report.errors.is_empty());
    let _ = std::fs::remove_dir_all(&corrupt_dir);

    // 6. Conflicting SHA-256 between bundle.json sha256_chain and provenance.json -> fail closed.
    let conflict_dir = export_base("conflict_hash");
    let mut b_conflict = read_json(&conflict_dir.join("bundle.json"));
    if let Some(chain) = b_conflict
        .get_mut("sha256_chain")
        .and_then(|v| v.as_object_mut())
    {
        chain.insert(
            "forcefield_itp_sha256".into(),
            serde_json::json!(
                "0000000000000000000000000000000000000000000000000000000000000000"
            ),
        );
    }
    write_json(&conflict_dir.join("bundle.json"), &b_conflict);
    let conflict_report = verify_dynamol_run_bundle(&conflict_dir);
    assert!(!conflict_report.ok, "conflicting sha256 must fail closed");
    assert!(
        conflict_report
            .errors
            .iter()
            .any(|e| e.contains("conflicting sha256")),
        "expected conflicting sha256 diagnostic, got {:?}",
        conflict_report.errors
    );
    let _ = std::fs::remove_dir_all(&conflict_dir);
}
