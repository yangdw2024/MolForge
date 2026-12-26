use molforge_core::cdxml::{parse_cdxml, write_cdxml, CdxmlExportOptions};
use molforge_core::model::{BondStereo, CanvasAnnotation, Molecule, StylePreset2D};

#[test]
fn cdxml_roundtrip_preserves_stereo_charges_annotations_and_style() {
    let mut mol = Molecule::new("Chiral_OSC & Test");
    mol.style_2d = StylePreset2D::OscBold;
    let c0 = mol.push_atom(6, [0.0, 0.0, 0.0], [0.0, 0.0]);
    let c1 = mol.push_atom(6, [1.5, 0.0, 0.0], [1.5, 0.0]);
    let o2 = mol.push_atom(8, [2.2, 1.2, 0.0], [2.2, 1.2]);
    let n3 = mol.push_atom(7, [-0.8, 1.2, 0.0], [-0.8, 1.2]);
    mol.atom_mut(n3).unwrap().charge = 1;
    mol.atom_mut(o2).unwrap().charge = -1;
    mol.atom_mut(c0).unwrap().lock_2d = true;
    mol.atom_mut(c0).unwrap().attachment_point = Some(1);
    mol.atom_mut(c1).unwrap().attachment_point = Some(2);

    let b0 = mol.push_bond(c0, c1, 1, false).unwrap();
    let b1 = mol.push_bond(c1, o2, 1, false).unwrap();
    let b2 = mol.push_bond(c0, n3, 1, false).unwrap();
    mol.bonds.iter_mut().find(|b| b.id == b0).unwrap().stereo = BondStereo::Wedge;
    mol.bonds.iter_mut().find(|b| b.id == b1).unwrap().stereo = BondStereo::Dash;
    mol.bonds.iter_mut().find(|b| b.id == b2).unwrap().stereo = BondStereo::Wavy;

    mol.annotations.push(CanvasAnnotation::Bracket {
        id: 1,
        min: [-1.2, -0.5],
        max: [2.8, 1.8],
        subscript: "19:1".into(),
        shape: "square".into(),
    });
    mol.annotations.push(CanvasAnnotation::Arrow {
        id: 2,
        start: [3.2, 0.5],
        end: [5.0, 0.5],
        style: "reversible".into(),
        label_top: Some("cat.".into()),
        label_bottom: None,
    });
    mol.annotations.push(CanvasAnnotation::Text {
        id: 3,
        pos: [4.0, -0.8],
        text: "Yield 92%".into(),
        font_size: 10.0,
        bold: true,
    });

    let opts = CdxmlExportOptions {
        style: StylePreset2D::OscBold,
        multipage: true,
        include_annotations: true,
    };
    let xml = write_cdxml(&mol, &opts);
    assert!(xml.contains("BondLength=\"14.40\""));
    assert!(xml.contains("LineWidth=\"1.35\""));
    assert!(xml.contains("BoldWidth=\"2.50\""));
    assert!(xml.contains("Display=\"WedgeBegin\""));
    assert!(xml.contains("Display=\"WedgedHashBegin\""));
    assert!(xml.contains("Display=\"Wavy\""));

    let restored = parse_cdxml(&xml, "fallback").unwrap();
    assert_eq!(restored.name, "Chiral_OSC & Test");
    assert_eq!(restored.atoms.len(), 4);
    assert_eq!(restored.bonds.len(), 3);
    assert_eq!(restored.bonds[0].stereo, BondStereo::Wedge);
    assert_eq!(restored.bonds[1].stereo, BondStereo::Dash);
    assert_eq!(restored.bonds[2].stereo, BondStereo::Wavy);
    assert!(restored.atoms.iter().any(|a| a.charge == 1));
    assert!(restored.atoms.iter().any(|a| a.charge == -1));
    assert!(restored.atoms.iter().any(|a| a.lock_2d));
    assert_eq!(restored.annotations.len(), 4); // bracket + arrow + "cat." + "Yield 92%"
}

#[test]
fn cdxml_multipage_width_pages_for_long_chain() {
    let mut mol = Molecule::new("LongPolymer");
    let mut prev = None;
    for i in 0..50 {
        let x = i as f64 * 1.45;
        let y = if i % 2 == 0 { 0.0 } else { 0.7 };
        let id = mol.push_atom(6, [x, y, 0.0], [x, y]);
        if let Some(p) = prev {
            mol.push_bond(p, id, 1, false);
        }
        prev = Some(id);
    }
    let xml = write_cdxml(&mol, &CdxmlExportOptions::default());
    assert!(
        xml.contains("WidthPages=\"2\"") || xml.contains("WidthPages=\"3\""),
        "expected multipage WidthPages > 1 for 50-atom chain"
    );
}
