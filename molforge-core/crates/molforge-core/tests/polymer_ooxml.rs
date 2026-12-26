use molforge_core::model::Molecule;
use molforge_core::polymer::{assemble_polymer_2d, plan_copolymer_ratio};
use molforge_core::ssot_export::{
    build_dedup_xlsx, export_ssot_directory_to_dedup_xlsx, export_ssot_folder,
    reverse_sync_cdxml_directory, XlsxImageRow,
};

#[test]
fn copolymer_ratio_simplification_and_even_interleaving() {
    let p19 = plan_copolymer_ratio(95, 5).unwrap();
    assert_eq!(p19.ratio_label, "19:1");
    assert_eq!(p19.total_units, 20);
    assert_eq!(p19.sequence.iter().filter(|&&c| c == 'B').count(), 1);

    let p17 = plan_copolymer_ratio(85, 15).unwrap();
    assert_eq!(p17.ratio_label, "17:3");
    assert_eq!(p17.total_units, 20);
    assert_eq!(p17.sequence.iter().filter(|&&c| c == 'B').count(), 3);

    let p9 = plan_copolymer_ratio(90, 10).unwrap();
    assert_eq!(p9.ratio_label, "9:1");
    assert_eq!(p9.total_units, 10);
}

#[test]
fn polymer_assembly_passes_halogen_and_mw_conservation() {
    let mut mono_a = Molecule::new("ThiopheneF");
    let c1 = mono_a.push_atom(6, [0.0, 0.0, 0.0], [0.0, 0.0]);
    let s = mono_a.push_atom(16, [0.7, 0.9, 0.0], [0.7, 0.9]);
    let c2 = mono_a.push_atom(6, [1.4, 0.0, 0.0], [1.4, 0.0]);
    let f = mono_a.push_atom(9, [0.7, -1.0, 0.0], [0.7, -1.0]);
    mono_a.push_bond(c1, s, 1, false);
    mono_a.push_bond(s, c2, 1, false);
    mono_a.push_bond(c1, f, 1, false);
    mono_a.atom_mut(c1).unwrap().attachment_point = Some(1);
    mono_a.atom_mut(c2).unwrap().attachment_point = Some(2);

    let plan = plan_copolymer_ratio(4, 0).unwrap();
    let (poly, cons) = assemble_polymer_2d(&mono_a, None, &plan, true).unwrap();
    assert!(cons.ok, "conservation failed: {:?}", cons.mismatches);
    assert_eq!(poly.atoms.len(), 16);
    assert_eq!(*cons.actual_counts.get("F").unwrap(), 4);
    assert_eq!(*cons.actual_counts.get("S").unwrap(), 4);
    assert!(!poly.annotations.is_empty());
}

#[test]
fn dual_monomer_copolymer_17_to_3_preserves_exact_f_and_cl_stoichiometry() {
    let mut mono_a = Molecule::new("DonorUnitF");
    let a1 = mono_a.push_atom(6, [0.0, 0.0, 0.0], [0.0, 0.0]);
    let as1 = mono_a.push_atom(16, [0.7, 0.8, 0.0], [0.7, 0.8]);
    let a2 = mono_a.push_atom(6, [1.4, 0.0, 0.0], [1.4, 0.0]);
    let af = mono_a.push_atom(9, [0.7, -0.9, 0.0], [0.7, -0.9]);
    mono_a.push_bond(a1, as1, 1, false);
    mono_a.push_bond(as1, a2, 1, false);
    mono_a.push_bond(a1, af, 1, false);
    mono_a.atom_mut(a1).unwrap().attachment_point = Some(1);
    mono_a.atom_mut(a2).unwrap().attachment_point = Some(2);

    let mut mono_b = Molecule::new("GuestUnitCl2");
    let b1 = mono_b.push_atom(6, [0.0, 0.0, 0.0], [0.0, 0.0]);
    let b2 = mono_b.push_atom(6, [1.4, 0.0, 0.0], [1.4, 0.0]);
    let cl1 = mono_b.push_atom(17, [0.0, 1.1, 0.0], [0.0, 1.1]);
    let cl2 = mono_b.push_atom(17, [1.4, -1.1, 0.0], [1.4, -1.1]);
    mono_b.push_bond(b1, b2, 2, false);
    mono_b.push_bond(b1, cl1, 1, false);
    mono_b.push_bond(b2, cl2, 1, false);
    mono_b.atom_mut(b1).unwrap().attachment_point = Some(1);
    mono_b.atom_mut(b2).unwrap().attachment_point = Some(2);

    let plan = plan_copolymer_ratio(85, 15).unwrap();
    assert_eq!(plan.ratio_label, "17:3");
    let (copoly, cons) = assemble_polymer_2d(&mono_a, Some(&mono_b), &plan, true).unwrap();
    assert!(cons.ok, "copolymer conservation failed: {:?}", cons.mismatches);
    assert_eq!(copoly.atoms.len(), 17 * 4 + 3 * 4);
    assert_eq!(*cons.actual_counts.get("F").unwrap(), 17);
    assert_eq!(*cons.actual_counts.get("Cl").unwrap(), 6);
}

#[test]
fn ooxml_xlsx_deduplicates_shared_png_media() {
    let img_a = vec![137u8, 80, 78, 71, 13, 10, 26, 10, 1, 2, 3, 4];
    let img_b = vec![137u8, 80, 78, 71, 13, 10, 26, 10, 5, 6, 7, 8];
    let mut rows = Vec::new();
    for i in 0..200 {
        rows.push(XlsxImageRow {
            cells: vec![format!("WOS-{i}"), format!("Mat-{i}")],
            image_png: Some(if i % 2 == 0 { img_a.clone() } else { img_b.clone() }),
        });
    }
    let headers = vec!["WOS".to_string(), "Material".to_string(), "Structure".to_string()];
    let (bytes, stats) = build_dedup_xlsx(&headers, &rows, 2).unwrap();
    assert_eq!(stats.rows, 200);
    assert_eq!(stats.total_image_refs, 200);
    assert_eq!(stats.unique_media_files, 2, "must deduplicate 200 refs down to 2 PNGs");
    assert!(bytes.len() > 200);
}

#[test]
fn recursive_cdxml_reverse_sync_never_modifies_cdxml_and_exports_dedup_xlsx() {
    let tmp = std::env::temp_dir().join(format!("molforge_ssot_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    let mut m1 = Molecule::new("PM6_Unit");
    let c0 = m1.push_atom(6, [0.0, 0.0, 0.0], [0.0, 0.0]);
    let c1 = m1.push_atom(6, [1.5, 0.0, 0.0], [1.5, 0.0]);
    m1.push_bond(c0, c1, 2, false);

    let mut m2 = m1.clone();
    m2.name = "Y6_Core".into();
    let f2 = m2.push_atom(9, [2.4, 0.9, 0.0], [2.4, 0.9]);
    m2.push_bond(c1, f2, 1, false);

    let mut m3 = m1.clone();
    m3.name = "PM6_Batch2".into();

    let r1 = export_ssot_folder(&m1, &tmp, "donor", "batch1", None).unwrap();
    let r2 = export_ssot_folder(&m2, &tmp, "acceptor", "nfa", None).unwrap();
    let r3 = export_ssot_folder(&m3, &tmp, "donor", "batch2", None).unwrap();

    let shared_png = vec![137u8, 80, 78, 71, 13, 10, 26, 10, 9, 9, 9];
    let other_png = vec![137u8, 80, 78, 71, 13, 10, 26, 10, 7, 7, 7];
    std::fs::write(std::path::Path::new(&r1.folder).join("PM6_Unit.png"), &shared_png).unwrap();
    std::fs::write(std::path::Path::new(&r2.folder).join("Y6_Core.png"), &other_png).unwrap();
    std::fs::write(std::path::Path::new(&r3.folder).join("PM6_Batch2.png"), &shared_png).unwrap();

    let cdxml1_path = std::path::Path::new(&r1.folder).join("PM6_Unit.cdxml");
    let before_bytes = std::fs::read(&cdxml1_path).unwrap();

    let synced = reverse_sync_cdxml_directory(&tmp, true).unwrap();
    assert_eq!(synced.len(), 3);
    let after_bytes = std::fs::read(&cdxml1_path).unwrap();
    assert_eq!(before_bytes, after_bytes, "reverse sync MUST NOT modify hand-edited .cdxml");

    let (xlsx_bytes, stats) = export_ssot_directory_to_dedup_xlsx(&tmp).unwrap();
    assert_eq!(stats.rows, 3);
    assert_eq!(stats.total_image_refs, 3);
    assert_eq!(stats.unique_media_files, 2, "2 identical PNGs across 3 folders must dedup to 2 media files");
    assert!(xlsx_bytes.starts_with(b"PK"));

    let _ = std::fs::remove_dir_all(&tmp);
}
