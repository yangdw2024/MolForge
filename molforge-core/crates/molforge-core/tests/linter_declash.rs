use molforge_core::commands::{CommandBus, EditCommand};
use molforge_core::layout2d::{declash_aliphatic_only_2d, ring_atom_ids};
use molforge_core::linter::{fix_pendant_3halo_positions, lint_molecule};
use molforge_core::model::Molecule;

#[test]
fn declash_aliphatic_only_never_moves_ring_atoms_and_reduces_clashes() {
    let mut mol = Molecule::new("ClashedAlkylBenzene");
    // Build a benzene ring (atoms 0..6) at radius 1.40
    let mut rids = Vec::new();
    for k in 0..6 {
        let ang = k as f64 * std::f64::consts::PI / 3.0;
        let p = [1.4 * ang.cos(), 1.4 * ang.sin()];
        rids.push(mol.push_atom(6, [p[0], p[1], 0.0], p));
    }
    for k in 0..6 {
        mol.push_bond(rids[k], rids[(k + 1) % 6], 4, true);
    }
    // Attach a badly folded aliphatic side chain straight BACK INTO the benzene ring!
    let c6 = mol.push_atom(6, [0.1, 0.0, 0.0], [0.1, 0.0]);
    let c7 = mol.push_atom(6, [-0.5, 0.1, 0.0], [-0.5, 0.1]);
    let c8 = mol.push_atom(6, [-1.2, 0.05, 0.0], [-1.2, 0.05]);
    mol.push_bond(rids[0], c6, 1, false);
    mol.push_bond(c6, c7, 1, false);
    mol.push_bond(c7, c8, 1, false);

    let ring_set = ring_atom_ids(&mol);
    assert_eq!(ring_set.len(), 6);
    let orig_ring_pos: Vec<_> = rids.iter().map(|&id| mol.atom(id).unwrap().pos2).collect();

    let report_before = lint_molecule(&mol, &[]);
    assert!(report_before.clash_count > 0, "expected clash before declash");

    let res = declash_aliphatic_only_2d(&mol, 6);
    assert!(
        res.clashes_after < res.clashes_before,
        "clashes should decrease: {} -> {}",
        res.clashes_before,
        res.clashes_after
    );

    // Apply through CommandBus and assert exact 0.0000 displacement on ring atoms + full Undo!
    let mut bus = CommandBus::new(mol);
    bus.execute(EditCommand::ApplyPositions2D {
        positions: res.positions,
        label: "DeClash",
    })
    .unwrap();
    for (idx, &rid) in rids.iter().enumerate() {
        let p = bus.mol.atom(rid).unwrap().pos2;
        let o = orig_ring_pos[idx];
        assert!((p[0] - o[0]).abs() < 1e-12 && (p[1] - o[1]).abs() < 1e-12);
    }
    assert!(bus.undo());
}

#[test]
fn linter_detects_and_fixes_pendant_3halo_thiophene() {
    let mut mol = Molecule::new("Pendant3F");
    // Core benzene ring (6 carbons)
    let mut b = Vec::new();
    for k in 0..6 {
        let ang = k as f64 * std::f64::consts::PI / 3.0;
        b.push(mol.push_atom(6, [1.4 * ang.cos(), 1.4 * ang.sin(), 0.0], [1.4 * ang.cos(), 1.4 * ang.sin()]));
    }
    for k in 0..6 {
        mol.push_bond(b[k], b[(k + 1) % 6], 4, true);
    }
    // Pendant thiophene: S(0), C2(1), C3(2), C4(3), C5(4)
    let s = mol.push_atom(16, [4.0, 1.0, 0.0], [4.0, 1.0]);
    let c2 = mol.push_atom(6, [3.0, 0.0, 0.0], [3.0, 0.0]);
    let c3 = mol.push_atom(6, [3.6, -1.2, 0.0], [3.6, -1.2]);
    let c4 = mol.push_atom(6, [5.0, -1.0, 0.0], [5.0, -1.0]);
    let c5 = mol.push_atom(6, [5.2, 0.3, 0.0], [5.2, 0.3]);
    mol.push_bond(s, c2, 4, true);
    mol.push_bond(c2, c3, 4, true);
    mol.push_bond(c3, c4, 4, true);
    mol.push_bond(c4, c5, 4, true);
    mol.push_bond(c5, s, 4, true);
    // Attach pendant at C2 to benzene b[0]
    mol.push_bond(b[0], c2, 1, false);
    // Place Fluorine at 3-position (WRONG -> should trigger PENDANT_3HALO!)
    let f = mol.push_atom(9, [3.2, -2.5, 0.0], [3.2, -2.5]);
    mol.push_bond(c3, f, 1, false);

    let report = lint_molecule(&mol, &[]);
    assert!(report.issues.iter().any(|i| i.code == "PENDANT_3HALO"));

    let fixed = fix_pendant_3halo_positions(&mut mol);
    assert_eq!(fixed, 1);
    let report_after = lint_molecule(&mol, &[]);
    assert!(!report_after.issues.iter().any(|i| i.code == "PENDANT_3HALO"));
}
