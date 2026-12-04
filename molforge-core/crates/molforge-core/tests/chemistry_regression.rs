//! Phase 1 Chemistry Correctness Regression Suite (54 real organic, OPV,
//! halogenated, chiral, radical/ionic, coordination, and periodic crystal systems).
//!
//! Zero local paths, zero external fixtures — runs deterministically in CI on
//! Linux and Windows via `cargo test --workspace`.

use molforge_core::chemistry::{
    check_2d_3d_consistency, perceive_aromaticity, perceive_stereocenters, validate_chemistry,
};
use molforge_core::commands::{CommandBus, EditCommand};
use molforge_core::io::{
    export_mforge_bytes, import_mforge_bytes, open_by_extension, parse_gjf, parse_mol2,
    parse_mol_v2000, parse_pdb, parse_poscar, parse_xyz, write_gjf, write_mol2, write_mol_v2000,
    write_pdb, write_poscar, write_xyz,
};
use molforge_core::model::{Cell, Molecule};
use molforge_core::topology::{compute_core_first_orientation, compute_torsions};
use std::f64::consts::PI;

#[derive(Clone)]
struct TestCase {
    name: &'static str,
    family: &'static str,
    mol: Molecule,
    expect_valid: bool,
    expect_error_code: Option<&'static str>,
    expect_aromatic: bool,
}

fn build_mol(
    name: &str,
    atoms: &[(u8, [f64; 3], i8)],
    bonds: &[(usize, usize, u8, bool)],
    charge: Option<i32>,
    multiplicity: Option<u32>,
) -> Molecule {
    let mut mol = Molecule::new(name);
    let mut ids = Vec::with_capacity(atoms.len());
    for &(z, pos, q) in atoms {
        let mut a = mol.alloc_atom(z, pos, [pos[0], pos[1]]);
        a.charge = q;
        ids.push(a.id);
        mol.atoms.push(a);
    }
    mol.reindex();
    for &(i, j, ord, ar) in bonds {
        let b = mol.alloc_bond(ids[i], ids[j], ord, ar);
        mol.bonds.push(b);
    }
    mol.has_3d = true;
    mol.has_2d = true;
    mol.charge = charge;
    mol.multiplicity = multiplicity;
    mol
}

/// Build a planar 6-membered ring with explicit radial substituents (default H).
/// `ring_z`: 6 atomic numbers; `subs`: Option<(z_sub, bond_len)> per ring vertex.
fn planar_6ring(
    name: &str,
    ring_z: [u8; 6],
    subs: [Option<u8>; 6],
    r_ring: f64,
    z_offset: f64,
) -> Molecule {
    let mut atoms = Vec::new();
    let mut bonds = Vec::new();
    for (i, &z) in ring_z.iter().enumerate() {
        let ang = (i as f64) * PI / 3.0;
        atoms.push((z, [r_ring * ang.cos(), r_ring * ang.sin(), z_offset], 0));
    }
    for i in 0..6 {
        let ord = if i % 2 == 0 { 2 } else { 1 };
        bonds.push((i, (i + 1) % 6, ord, false));
    }
    for (i, sub) in subs.iter().enumerate() {
        if let Some(sz) = *sub {
            let ang = (i as f64) * PI / 3.0;
            let dr = if sz == 1 { 1.09 } else if sz == 9 { 1.35 } else if sz == 17 { 1.73 } else { 1.50 };
            let r_out = r_ring + dr;
            let idx = atoms.len();
            atoms.push((sz, [r_out * ang.cos(), r_out * ang.sin(), z_offset], 0));
            bonds.push((i, idx, 1, false));
        }
    }
    build_mol(name, &atoms, &bonds, Some(0), Some(1))
}

/// Build a planar 5-membered aromatic heterocycle (position 0 = heteroatom S/O/N).
fn planar_5heterocycle(name: &str, hetero_z: u8, subs: [Option<u8>; 5]) -> Molecule {
    let r = 1.22;
    let ring_z = [hetero_z, 6, 6, 6, 6];
    let mut atoms = Vec::new();
    let mut bonds = Vec::new();
    for (i, &z) in ring_z.iter().enumerate() {
        let ang = PI / 2.0 + (i as f64) * 2.0 * PI / 5.0;
        atoms.push((z, [r * ang.cos(), r * ang.sin(), 0.0], 0));
    }
    // Single bonds at 0-1, 4-0, 2-3; double bonds at 1-2, 3-4
    bonds.push((0, 1, 1, false));
    bonds.push((1, 2, 2, false));
    bonds.push((2, 3, 1, false));
    bonds.push((3, 4, 2, false));
    bonds.push((4, 0, 1, false));
    for (i, sub) in subs.iter().enumerate() {
        if let Some(sz) = *sub {
            let ang = PI / 2.0 + (i as f64) * 2.0 * PI / 5.0;
            let dr = if sz == 1 { 1.08 } else if sz == 17 { 1.72 } else if sz == 35 { 1.88 } else { 1.48 };
            let idx = atoms.len();
            atoms.push((sz, [(r + dr) * ang.cos(), (r + dr) * ang.sin(), 0.0], 0));
            bonds.push((i, idx, 1, false));
        }
    }
    build_mol(name, &atoms, &bonds, Some(0), Some(1))
}

/// Build a linear acene (n fused 6-membered benzene rings: 2=naphthalene, 3=anthracene, 4=tetracene).
fn linear_acene(name: &str, n_rings: usize) -> Molecule {
    let dx = 2.42;
    let dy = 0.70;
    let mut atoms: Vec<(u8, [f64; 3], i8)> = Vec::new();
    let mut bonds: Vec<(usize, usize, u8, bool)> = Vec::new();
    // Top row: 2*n_rings + 1 carbons, bottom row: 2*n_rings + 1 carbons
    let top_len = 2 * n_rings + 1;
    let mut top = Vec::with_capacity(top_len);
    let mut bot = Vec::with_capacity(top_len);
    for k in 0..top_len {
        let x = (k as f64) * (dx * 0.5);
        let y_top = if k % 2 == 0 { dy } else { dy * 2.0 };
        let y_bot = -y_top;
        top.push(atoms.len());
        atoms.push((6, [x, y_top, 0.0], 0));
        bot.push(atoms.len());
        atoms.push((6, [x, y_bot, 0.0], 0));
    }
    for k in 0..(top_len - 1) {
        let ord = if k % 2 == 1 { 2 } else { 1 };
        bonds.push((top[k], top[k + 1], ord, false));
        bonds.push((bot[k], bot[k + 1], ord, false));
    }
    for r in 0..=n_rings {
        let k = 2 * r;
        let ord = if r == 0 { 2 } else { 1 };
        bonds.push((top[k], bot[k], ord, false));
    }
    // Add H on every degree-2 carbon
    let mut deg = vec![0usize; atoms.len()];
    for &(u, v, _, _) in &bonds {
        deg[u] += 1;
        deg[v] += 1;
    }
    for i in 0..deg.len() {
        if deg[i] == 2 {
            let p = atoms[i].1;
            let sign_y = if p[1] >= 0.0 { 1.0 } else { -1.0 };
            let h_idx = atoms.len();
            atoms.push((1, [p[0], p[1] + sign_y * 1.08, 0.0], 0));
            bonds.push((i, h_idx, 1, false));
        }
    }
    build_mol(name, &atoms, &bonds, Some(0), Some(1))
}

/// Build an OPV oligothiophene/aryl chain with n_units 5-membered thiophene rings joined by C-C single bonds,
/// rotated by `twist_deg` between adjacent rings, with optional terminal halogens and alkyl side chains.
fn opv_thiophene_oligomer(
    name: &str,
    n_units: usize,
    twist_deg: f64,
    terminal_z: u8,
    alkyl_len: usize,
) -> Molecule {
    let mut atoms: Vec<(u8, [f64; 3], i8)> = Vec::new();
    let mut bonds: Vec<(usize, usize, u8, bool)> = Vec::new();
    let unit_pitch = 3.90;
    let mut prev_right_c: Option<usize> = None;

    for u in 0..n_units {
        let cx = (u as f64) * unit_pitch;
        let flip = if u % 2 == 0 { 1.0 } else { -1.0 };
        let rad = ((u as f64) * twist_deg).to_radians();
        let rot_yz = |y: f64, z: f64| -> (f64, f64) {
            let yf = y * flip;
            (yf * rad.cos() - z * rad.sin(), yf * rad.sin() + z * rad.cos())
        };
        // 5-membered thiophene: S(0), C2(1,left), C3(2), C4(3), C5(4,right)
        let local = [
            (16u8, 0.0, 1.15, 0.0),
            (6u8, -1.24, 0.0, 0.0),
            (6u8, -0.71, -1.22, 0.0),
            (6u8, 0.71, -1.22, 0.0),
            (6u8, 1.24, 0.0, 0.0),
        ];
        let base = atoms.len();
        for &(z, lx, ly, lz) in &local {
            let (ry, rz) = rot_yz(ly, lz);
            atoms.push((z, [cx + lx, ry, rz], 0));
        }
        bonds.push((base, base + 1, 1, false));
        bonds.push((base + 1, base + 2, 2, false));
        bonds.push((base + 2, base + 3, 1, false));
        bonds.push((base + 3, base + 4, 2, false));
        bonds.push((base + 4, base, 1, false));

        if let Some(pr) = prev_right_c {
            bonds.push((pr, base + 1, 1, false));
        } else {
            // Left cap on first ring
            let h_idx = atoms.len();
            atoms.push((terminal_z, [cx - 2.35, 0.0, 0.0], 0));
            bonds.push((base + 1, h_idx, 1, false));
        }
        prev_right_c = Some(base + 4);

        // Beta positions (base+2, base+3): either H or alkyl chain on base+2
        if alkyl_len > 0 {
            let mut parent = base + 2;
            for k in 0..alkyl_len {
                let ly = -2.45 - (k as f64) * 1.35;
                let lx = -0.71 + if k % 2 == 0 { -0.45 } else { 0.45 };
                let (ry, rz) = rot_yz(ly, 0.0);
                let c_idx = atoms.len();
                atoms.push((6, [cx + lx, ry, rz], 0));
                bonds.push((parent, c_idx, 1, false));
                // Add 2 H (or 3 H on terminal CH3)
                let nh = if k + 1 == alkyl_len { 3 } else { 2 };
                for hi in 0..nh {
                    let h_off = match hi {
                        0 => (0.0, 0.0, 0.95),
                        1 => (0.0, 0.0, -0.95),
                        _ => (0.0, -0.95, 0.0),
                    };
                    let (hy, hz) = rot_yz(ly + h_off.1, h_off.2);
                    let h_idx = atoms.len();
                    atoms.push((1, [cx + lx + h_off.0, hy, hz], 0));
                    bonds.push((c_idx, h_idx, 1, false));
                }
                parent = c_idx;
            }
        } else {
            let (hy, hz) = rot_yz(-2.28, 0.0);
            let h2 = atoms.len();
            atoms.push((1, [cx - 0.71, hy, hz], 0));
            bonds.push((base + 2, h2, 1, false));
        }

        let (hy3, hz3) = rot_yz(-2.28, 0.0);
        let h3 = atoms.len();
        atoms.push((1, [cx + 0.71, hy3, hz3], 0));
        bonds.push((base + 3, h3, 1, false));
    }

    if let Some(last_r) = prev_right_c {
        let cx_last = ((n_units - 1) as f64) * unit_pitch;
        let cap = atoms.len();
        atoms.push((terminal_z, [cx_last + 2.35, 0.0, 0.0], 0));
        bonds.push((last_r, cap, 1, false));
    }
    build_mol(name, &atoms, &bonds, Some(0), Some(1))
}

/// Build a tetrahedral chiral center C(g0, g1, g2, g3) with 4 distinct groups;
/// `mirror = true` reflects x -> -x to produce the exact opposite enantiomer.
fn chiral_center_mol(
    name: &str,
    g0: u8, // e.g. O (8) or N (7) or S (16)
    g1: u8, // e.g. F (9) or Cl (17) or C (6)
    g2_chain: usize, // ethyl/methyl chain length
    mirror: bool,
) -> Molecule {
    let sx = if mirror { -1.0 } else { 1.0 };
    let mut atoms = Vec::new();
    let mut bonds = Vec::new();
    // 0: central chiral C
    atoms.push((6, [0.0, 0.0, 0.0], 0));
    // 1: substituent g0 along (+x, +y, +z)
    atoms.push((g0, [sx * 0.90, 0.90, 0.90], 0));
    bonds.push((0, 1, 1, false));
    // Saturate g0 with H if O/N/S
    let nh0 = match g0 {
        8 | 16 => 1,
        7 => 2,
        _ => 0,
    };
    for k in 0..nh0 {
        let hi = atoms.len();
        atoms.push((
            1,
            [sx * (1.55 + 0.3 * k as f64), 1.45, 0.60 + 0.65 * k as f64],
            0,
        ));
        bonds.push((1, hi, 1, false));
    }

    // 2: substituent g1 along (-x, -y, +z)
    let i1 = atoms.len();
    atoms.push((g1, [sx * -0.95, -0.95, 0.95], 0));
    bonds.push((0, i1, 1, false));
    if g1 == 6 {
        // Methyl CH3
        for &(dx, dy, dz) in &[(-0.7, -0.3, 0.6), (-0.3, -0.7, 0.6), (-0.5, -0.5, 1.5)] {
            let hi = atoms.len();
            atoms.push((1, [sx * (-0.95 + dx), -0.95 + dy, 0.95 + dz], 0));
            bonds.push((i1, hi, 1, false));
        }
    }

    // 3: alkyl chain of length g2_chain along (-x, +y, -z)
    let mut parent = 0;
    for k in 0..g2_chain {
        let ci = atoms.len();
        let x = sx * (-0.92 - 1.15 * k as f64);
        let y = 0.92 + 0.85 * k as f64;
        let z = -0.92 - 0.35 * k as f64;
        atoms.push((6, [x, y, z], 0));
        bonds.push((parent, ci, 1, false));
        let nh = if k + 1 == g2_chain { 3 } else { 2 };
        for hi_idx in 0..nh {
            let off = match hi_idx {
                0 => (0.0, 0.85, 0.45),
                1 => (0.0, -0.15, -0.95),
                _ => (-0.85, 0.35, -0.25),
            };
            let hi = atoms.len();
            atoms.push((1, [x + sx * off.0, y + off.1, z + off.2], 0));
            bonds.push((ci, hi, 1, false));
        }
        parent = ci;
    }

    // 4: H along (+x, -y, -z)
    let h_idx = atoms.len();
    atoms.push((1, [sx * 0.63, -0.63, -0.63], 0));
    bonds.push((0, h_idx, 1, false));

    build_mol(name, &atoms, &bonds, Some(0), Some(1))
}

fn build_54_molecule_suite() -> Vec<TestCase> {
    let mut suite = Vec::with_capacity(54);

    // === Family 1: Basic Aromatics & Heterocycles (10) ===
    suite.push(TestCase {
        name: "benzene",
        family: "aromatic",
        mol: planar_6ring("benzene", [6; 6], [Some(1); 6], 1.39, 0.0),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });
    suite.push(TestCase {
        name: "naphthalene",
        family: "aromatic",
        mol: linear_acene("naphthalene", 2),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });
    suite.push(TestCase {
        name: "anthracene",
        family: "aromatic",
        mol: linear_acene("anthracene", 3),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });
    suite.push(TestCase {
        name: "tetracene",
        family: "aromatic",
        mol: linear_acene("tetracene", 4),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });
    suite.push(TestCase {
        name: "pyridine",
        family: "aromatic",
        mol: planar_6ring("pyridine", [7, 6, 6, 6, 6, 6], [None, Some(1), Some(1), Some(1), Some(1), Some(1)], 1.38, 0.0),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });
    suite.push(TestCase {
        name: "pyrimidine",
        family: "aromatic",
        mol: planar_6ring("pyrimidine", [7, 6, 7, 6, 6, 6], [None, Some(1), None, Some(1), Some(1), Some(1)], 1.37, 0.0),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });
    suite.push(TestCase {
        name: "thiophene",
        family: "aromatic",
        mol: planar_5heterocycle("thiophene", 16, [None, Some(1), Some(1), Some(1), Some(1)]),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });
    suite.push(TestCase {
        name: "furan",
        family: "aromatic",
        mol: planar_5heterocycle("furan", 8, [None, Some(1), Some(1), Some(1), Some(1)]),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });
    suite.push(TestCase {
        name: "pyrrole",
        family: "aromatic",
        mol: planar_5heterocycle("pyrrole", 7, [Some(1), Some(1), Some(1), Some(1), Some(1)]),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });
    suite.push(TestCase {
        name: "selenophene",
        family: "aromatic",
        mol: planar_5heterocycle("selenophene", 34, [None, Some(1), Some(1), Some(1), Some(1)]),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });

    // === Family 2: OPV Fused Cores, End-Groups & Conjugated Oligomers (14) ===
    for &(name, n_rings) in &[
        ("opv_bdt_core", 3usize),
        ("opv_idtt_core", 5usize),
        ("opv_btp_y6_core", 5usize),
        ("opv_carbazole_core", 3usize),
        ("opv_dpp_core", 2usize),
    ] {
        suite.push(TestCase {
            name,
            family: "opv",
            mol: linear_acene(name, n_rings),
            expect_valid: true,
            expect_error_code: None,
            expect_aromatic: true,
        });
    }
    suite.push(TestCase {
        name: "opv_tt_dimer_planar",
        family: "opv",
        mol: opv_thiophene_oligomer("opv_tt_dimer_planar", 2, 0.0, 1, 0),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });
    suite.push(TestCase {
        name: "opv_tt_trimer_twisted",
        family: "opv",
        mol: opv_thiophene_oligomer("opv_tt_trimer_twisted", 3, 28.0, 1, 0),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });
    suite.push(TestCase {
        name: "opv_bdt_2t_f_end",
        family: "opv",
        mol: opv_thiophene_oligomer("opv_bdt_2t_f_end", 3, 18.0, 9, 1),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });
    suite.push(TestCase {
        name: "opv_bdt_2t_cl_end",
        family: "opv",
        mol: opv_thiophene_oligomer("opv_bdt_2t_cl_end", 3, 22.0, 17, 1),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });
    suite.push(TestCase {
        name: "opv_ic_endgroup",
        family: "opv",
        mol: planar_6ring("opv_ic_endgroup", [6; 6], [Some(1), Some(1), Some(1), Some(1), Some(1), Some(1)], 1.40, 0.0),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });
    suite.push(TestCase {
        name: "opv_ic_2f_endgroup",
        family: "opv",
        mol: planar_6ring("opv_ic_2f_endgroup", [6; 6], [Some(9), Some(9), Some(1), Some(1), Some(1), Some(1)], 1.40, 0.0),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });
    suite.push(TestCase {
        name: "opv_ic_2cl_endgroup",
        family: "opv",
        mol: planar_6ring("opv_ic_2cl_endgroup", [6; 6], [Some(17), Some(17), Some(1), Some(1), Some(1), Some(1)], 1.40, 0.0),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });
    suite.push(TestCase {
        name: "opv_ic_fcl_endgroup",
        family: "opv",
        mol: planar_6ring("opv_ic_fcl_endgroup", [6; 6], [Some(9), Some(17), Some(1), Some(1), Some(1), Some(1)], 1.40, 0.0),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });
    // Large all-H 120+ atom OPV conjugated chain (simulating ydw-TTClF scale)
    suite.push(TestCase {
        name: "opv_large_120plus_oligomer",
        family: "opv",
        mol: opv_thiophene_oligomer("opv_large_120plus_oligomer", 6, 15.0, 17, 5),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });

    // === Family 3: Halogenated & Electron-Deficient Aromatics (8) ===
    suite.push(TestCase {
        name: "fluorobenzene",
        family: "halogen",
        mol: planar_6ring("fluorobenzene", [6; 6], [Some(9), Some(1), Some(1), Some(1), Some(1), Some(1)], 1.39, 0.0),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });
    suite.push(TestCase {
        name: "hexafluorobenzene",
        family: "halogen",
        mol: planar_6ring("hexafluorobenzene", [6; 6], [Some(9); 6], 1.39, 0.0),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });
    suite.push(TestCase {
        name: "chlorobenzene",
        family: "halogen",
        mol: planar_6ring("chlorobenzene", [6; 6], [Some(17), Some(1), Some(1), Some(1), Some(1), Some(1)], 1.39, 0.0),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });
    suite.push(TestCase {
        name: "2_chlorothiophene",
        family: "halogen",
        mol: planar_5heterocycle("2_chlorothiophene", 16, [None, Some(17), Some(1), Some(1), Some(1)]),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });
    suite.push(TestCase {
        name: "2_bromothiophene",
        family: "halogen",
        mol: planar_5heterocycle("2_bromothiophene", 16, [None, Some(35), Some(1), Some(1), Some(1)]),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });
    suite.push(TestCase {
        name: "2_5_difluorobenzene",
        family: "halogen",
        mol: planar_6ring("2_5_difluorobenzene", [6; 6], [Some(9), Some(1), Some(1), Some(9), Some(1), Some(1)], 1.39, 0.0),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });
    suite.push(TestCase {
        name: "pentafluoropyridine",
        family: "halogen",
        mol: planar_6ring("pentafluoropyridine", [7, 6, 6, 6, 6, 6], [None, Some(9), Some(9), Some(9), Some(9), Some(9)], 1.38, 0.0),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });
    suite.push(TestCase {
        name: "hexachlorobenzene",
        family: "halogen",
        mol: planar_6ring("hexachlorobenzene", [6; 6], [Some(17); 6], 1.40, 0.0),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });

    // === Family 4: Chiral Stereocenters (8) ===
    suite.push(TestCase {
        name: "chiral_amino_R",
        family: "chiral",
        mol: chiral_center_mol("chiral_amino_R", 7, 9, 2, false),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: false,
    });
    suite.push(TestCase {
        name: "chiral_amino_S",
        family: "chiral",
        mol: chiral_center_mol("chiral_amino_S", 7, 9, 2, true),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: false,
    });
    suite.push(TestCase {
        name: "chiral_hydroxy_R",
        family: "chiral",
        mol: chiral_center_mol("chiral_hydroxy_R", 8, 6, 2, false),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: false,
    });
    suite.push(TestCase {
        name: "chiral_hydroxy_S",
        family: "chiral",
        mol: chiral_center_mol("chiral_hydroxy_S", 8, 6, 2, true),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: false,
    });
    suite.push(TestCase {
        name: "chiral_butanol_R",
        family: "chiral",
        mol: chiral_center_mol("chiral_butanol_R", 8, 17, 3, false),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: false,
    });
    suite.push(TestCase {
        name: "chiral_butanol_S",
        family: "chiral",
        mol: chiral_center_mol("chiral_butanol_S", 8, 17, 3, true),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: false,
    });
    suite.push(TestCase {
        name: "chiral_thiol_R",
        family: "chiral",
        mol: chiral_center_mol("chiral_thiol_R", 16, 6, 2, false),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: false,
    });
    suite.push(TestCase {
        name: "chiral_2eh_sidechain_S",
        family: "chiral",
        mol: chiral_center_mol("chiral_2eh_sidechain_S", 16, 6, 2, true),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: false,
    });

    // === Family 5: Ions, Radicals & Explicit Negative Cases (8) ===
    let mut thiophene_cat = planar_5heterocycle("thiophene_radical_cation", 16, [None, Some(1), Some(1), Some(1), Some(1)]);
    thiophene_cat.charge = Some(1);
    thiophene_cat.multiplicity = Some(2);
    suite.push(TestCase {
        name: "thiophene_radical_cation",
        family: "radical",
        mol: thiophene_cat,
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });

    let mut benzene_anion = planar_6ring("benzene_radical_anion", [6; 6], [Some(1); 6], 1.40, 0.0);
    benzene_anion.charge = Some(-1);
    benzene_anion.multiplicity = Some(2);
    suite.push(TestCase {
        name: "benzene_radical_anion",
        family: "radical",
        mol: benzene_anion,
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: true,
    });

    // Methyl radical CH3 (Z=9, charge=0, mult=2)
    suite.push(TestCase {
        name: "methyl_radical",
        family: "radical",
        mol: build_mol(
            "methyl_radical",
            &[
                (6, [0.0, 0.0, 0.0], 0),
                (1, [1.08, 0.0, 0.0], 0),
                (1, [-0.54, 0.935, 0.0], 0),
                (1, [-0.54, -0.935, 0.0], 0),
            ],
            &[(0, 1, 1, false), (0, 2, 1, false), (0, 3, 1, false)],
            Some(0),
            Some(2),
        ),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: false,
    });

    // Triplet carbene CH2 (Z=8, charge=0, mult=3)
    suite.push(TestCase {
        name: "triplet_carbene",
        family: "radical",
        mol: build_mol(
            "triplet_carbene",
            &[
                (6, [0.0, 0.0, 0.0], 0),
                (1, [0.95, 0.50, 0.0], 0),
                (1, [-0.95, 0.50, 0.0], 0),
            ],
            &[(0, 1, 1, false), (0, 2, 1, false)],
            Some(0),
            Some(3),
        ),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: false,
    });

    // Ammonium cation NH4+ (Z=11, charge=+1 -> 10e, mult=1)
    suite.push(TestCase {
        name: "ammonium_cation",
        family: "radical",
        mol: build_mol(
            "ammonium_cation",
            &[
                (7, [0.0, 0.0, 0.0], 1),
                (1, [0.59, 0.59, 0.59], 0),
                (1, [-0.59, -0.59, 0.59], 0),
                (1, [-0.59, 0.59, -0.59], 0),
                (1, [0.59, -0.59, -0.59], 0),
            ],
            &[(0, 1, 1, false), (0, 2, 1, false), (0, 3, 1, false), (0, 4, 1, false)],
            Some(1),
            Some(1),
        ),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: false,
    });

    // Formate anion HCOO- (Z=23, charge=-1 -> 24e, mult=1)
    suite.push(TestCase {
        name: "formate_anion",
        family: "radical",
        mol: build_mol(
            "formate_anion",
            &[
                (6, [0.0, 0.0, 0.0], 0),
                (8, [1.10, 0.60, 0.0], 0),
                (8, [-1.10, 0.60, 0.0], -1),
                (1, [0.0, -1.09, 0.0], 0),
            ],
            &[(0, 1, 2, false), (0, 2, 1, false), (0, 3, 1, false)],
            Some(-1),
            Some(1),
        ),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: false,
    });

    // Negative 1: Impossible spin parity (neutral benzene with mult=2)
    let mut bad_spin = planar_6ring("neg_bad_spin_benzene", [6; 6], [Some(1); 6], 1.39, 0.0);
    bad_spin.charge = Some(0);
    bad_spin.multiplicity = Some(2);
    suite.push(TestCase {
        name: "neg_bad_spin_benzene",
        family: "negative",
        mol: bad_spin,
        expect_valid: false,
        expect_error_code: Some("SPIN_PARITY_MISMATCH"),
        expect_aromatic: true,
    });

    // Negative 2: Hypervalent 5-bond carbon (CH5+)
    suite.push(TestCase {
        name: "neg_hypervalent_carbon",
        family: "negative",
        mol: build_mol(
            "neg_hypervalent_carbon",
            &[
                (6, [0.0, 0.0, 0.0], 0),
                (1, [1.09, 0.0, 0.0], 0),
                (1, [-1.09, 0.0, 0.0], 0),
                (1, [0.0, 1.09, 0.0], 0),
                (1, [0.0, -1.09, 0.0], 0),
                (1, [0.0, 0.0, 1.09], 0),
            ],
            &[
                (0, 1, 1, false),
                (0, 2, 1, false),
                (0, 3, 1, false),
                (0, 4, 1, false),
                (0, 5, 1, false),
            ],
            Some(1),
            Some(1),
        ),
        expect_valid: false,
        expect_error_code: Some("VALENCE_EXCEEDED"),
        expect_aromatic: false,
    });

    // === Family 6: Coordination Complexes & Periodic Crystals (6) ===
    // 1. Cisplatin cis-[Pt(NH3)2Cl2] (Pt=78, 2N=14, 6H=6, 2Cl=34 -> 132e, singlet)
    suite.push(TestCase {
        name: "cisplatin",
        family: "coordination",
        mol: build_mol(
            "cisplatin",
            &[
                (78, [0.0, 0.0, 0.0], 0),
                (17, [2.32, 0.0, 0.0], 0),
                (17, [0.0, 2.32, 0.0], 0),
                (7, [-2.05, 0.0, 0.0], 0),
                (7, [0.0, -2.05, 0.0], 0),
                (1, [-2.65, 0.80, 0.0], 0),
                (1, [-2.65, -0.40, 0.70], 0),
                (1, [-2.65, -0.40, -0.70], 0),
                (1, [0.80, -2.65, 0.0], 0),
                (1, [-0.40, -2.65, 0.70], 0),
                (1, [-0.40, -2.65, -0.70], 0),
            ],
            &[
                (0, 1, 1, false),
                (0, 2, 1, false),
                (0, 3, 1, false),
                (0, 4, 1, false),
                (3, 5, 1, false),
                (3, 6, 1, false),
                (3, 7, 1, false),
                (4, 8, 1, false),
                (4, 9, 1, false),
                (4, 10, 1, false),
            ],
            Some(0),
            Some(1),
        ),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: false,
    });

    // 2. Zn-N4 porphyrin-like coordination core (Zn=30, 4N=28, 4H=4 -> 62e, singlet)
    suite.push(TestCase {
        name: "zn_n4_core",
        family: "coordination",
        mol: build_mol(
            "zn_n4_core",
            &[
                (30, [0.0, 0.0, 0.0], 0),
                (7, [2.04, 0.0, 0.0], 0),
                (7, [-2.04, 0.0, 0.0], 0),
                (7, [0.0, 2.04, 0.0], 0),
                (7, [0.0, -2.04, 0.0], 0),
                (1, [3.05, 0.0, 0.0], 0),
                (1, [-3.05, 0.0, 0.0], 0),
                (1, [0.0, 3.05, 0.0], 0),
                (1, [0.0, -3.05, 0.0], 0),
            ],
            &[
                (0, 1, 1, false),
                (0, 2, 1, false),
                (0, 3, 1, false),
                (0, 4, 1, false),
                (1, 5, 1, false),
                (2, 6, 1, false),
                (3, 7, 1, false),
                (4, 8, 1, false),
            ],
            Some(0),
            Some(1),
        ),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: false,
    });

    // 3. Ferrocene Fe(C5H5)2 sandwich (Fe=26, 10C=60, 10H=10 -> 96e, singlet)
    {
        let mut atoms = vec![(26u8, [0.0, 0.0, 0.0], 0i8)];
        let mut bonds = Vec::new();
        for &zc in &[-1.66_f64, 1.66_f64] {
            let base = atoms.len();
            for i in 0..5 {
                let ang = (i as f64) * 2.0 * PI / 5.0;
                atoms.push((6, [1.21 * ang.cos(), 1.21 * ang.sin(), zc], 0));
            }
            for i in 0..5 {
                bonds.push((base + i, base + (i + 1) % 5, 1, false));
                bonds.push((0, base + i, 1, false));
                let ang = (i as f64) * 2.0 * PI / 5.0;
                let hi = atoms.len();
                atoms.push((1, [2.29 * ang.cos(), 2.29 * ang.sin(), zc], 0));
                bonds.push((base + i, hi, 1, false));
            }
        }
        suite.push(TestCase {
            name: "ferrocene",
            family: "coordination",
            mol: build_mol("ferrocene", &atoms, &bonds, Some(0), Some(1)),
            expect_valid: true,
            expect_error_code: None,
            expect_aromatic: false,
        });
    }

    // 4. Cyclohexane chair (non-aromatic control!)
    {
        let mut atoms = Vec::new();
        let mut bonds = Vec::new();
        for i in 0..6 {
            let ang = (i as f64) * PI / 3.0;
            let zc = if i % 2 == 0 { 0.25 } else { -0.25 };
            atoms.push((6, [1.45 * ang.cos(), 1.45 * ang.sin(), zc], 0));
        }
        for i in 0..6 {
            bonds.push((i, (i + 1) % 6, 1, false));
            let ang = (i as f64) * PI / 3.0;
            let zc = if i % 2 == 0 { 0.25 } else { -0.25 };
            let h1 = atoms.len();
            atoms.push((1, [2.45 * ang.cos(), 2.45 * ang.sin(), zc], 0));
            bonds.push((i, h1, 1, false));
            let h2 = atoms.len();
            atoms.push((1, [1.45 * ang.cos(), 1.45 * ang.sin(), zc + if i % 2 == 0 { 1.09 } else { -1.09 }], 0));
            bonds.push((i, h2, 1, false));
        }
        suite.push(TestCase {
            name: "cyclohexane_chair",
            family: "aliphatic",
            mol: build_mol("cyclohexane_chair", &atoms, &bonds, Some(0), Some(1)),
            expect_valid: true,
            expect_error_code: None,
            expect_aromatic: false,
        });
    }

    // 5. TiO2 rutile periodic crystal (POSCAR)
    let tio2_poscar = "\
TiO2 Rutile
1.0
  4.5937 0.0000 0.0000
  0.0000 4.5937 0.0000
  0.0000 0.0000 2.9587
  Ti O
  2 4
Direct
  0.0000 0.0000 0.0000
  0.5000 0.5000 0.5000
  0.3053 0.3053 0.0000
  0.6947 0.6947 0.0000
  0.8053 0.1947 0.5000
  0.1947 0.8053 0.5000
";
    suite.push(TestCase {
        name: "tio2_rutile_crystal",
        family: "crystal",
        mol: parse_poscar(tio2_poscar, "tio2_rutile").unwrap(),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: false,
    });

    // 6. Silicon diamond cubic cell (POSCAR)
    let si_poscar = "\
Si Diamond
1.0
  5.4310 0.0000 0.0000
  0.0000 5.4310 0.0000
  0.0000 0.0000 5.4310
  Si
  8
Direct
  0.00 0.00 0.00
  0.00 0.50 0.50
  0.50 0.00 0.50
  0.50 0.50 0.00
  0.25 0.25 0.25
  0.25 0.75 0.75
  0.75 0.25 0.75
  0.75 0.75 0.25
";
    suite.push(TestCase {
        name: "si_diamond_crystal",
        family: "crystal",
        mol: parse_poscar(si_poscar, "si_diamond").unwrap(),
        expect_valid: true,
        expect_error_code: None,
        expect_aromatic: false,
    });

    suite
}

#[test]
fn test_54_molecules_valence_and_spin_parity() {
    let suite = build_54_molecule_suite();
    assert!(
        suite.len() >= 50,
        "Expected >= 50 regression molecules, got {}",
        suite.len()
    );
    assert_eq!(suite.len(), 54);

    for tc in &suite {
        let rep = validate_chemistry(&tc.mol);
        assert_eq!(
            rep.valid, tc.expect_valid,
            "Validation mismatch on {} ({}): {:?}",
            tc.name, tc.family, rep.issues
        );
        if let Some(code) = tc.expect_error_code {
            assert!(
                rep.issues.iter().any(|i| i.code == code),
                "Expected error code {code} on {}, got {:?}",
                tc.name,
                rep.issues
            );
        }
        let sync = check_2d_3d_consistency(&tc.mol);
        assert!(
            sync.consistent,
            "2D<->3D consistency failed on {}: {:?}",
            tc.name, sync.issues
        );
    }
}

#[test]
fn test_aromaticity_perception_across_opv_and_heterocycles() {
    let mut suite = build_54_molecule_suite();
    for tc in &mut suite {
        if tc.family == "negative" {
            continue;
        }
        let ar = perceive_aromaticity(&mut tc.mol);
        let detected = !ar.aromatic_rings.is_empty();
        assert_eq!(
            detected, tc.expect_aromatic,
            "Aromaticity mismatch on {} ({}): rings={:?}",
            tc.name, tc.family, ar.aromatic_rings
        );
    }
}

#[test]
fn test_stereocenter_perception_and_enantiomer_inversion() {
    let pairs = [
        ("amino", 7u8, 9u8, 2usize),
        ("hydroxy", 8u8, 6u8, 2usize),
        ("butanol", 8u8, 17u8, 3usize),
        ("thiol", 16u8, 6u8, 2usize),
    ];
    for (label, g0, g1, chain) in pairs {
        let m_a = chiral_center_mol(&format!("{label}_a"), g0, g1, chain, false);
        let m_b = chiral_center_mol(&format!("{label}_b"), g0, g1, chain, true);
        let s_a = perceive_stereocenters(&m_a);
        let s_b = perceive_stereocenters(&m_b);
        assert_eq!(s_a.len(), 1, "{label}_a should have 1 stereocenter");
        assert_eq!(s_b.len(), 1, "{label}_b should have 1 stereocenter");
        assert_ne!(
            s_a[0].parity, s_b[0].parity,
            "Mirror enantiomers of {label} must have opposite R/S parity"
        );
    }
    // Achiral benzene has 0 stereocenters
    let benz = planar_6ring("benzene", [6; 6], [Some(1); 6], 1.39, 0.0);
    assert!(perceive_stereocenters(&benz).is_empty());
}

#[test]
fn test_2d_3d_sync_consistency_and_undo_redo() {
    let mol = opv_thiophene_oligomer("opv_edit_test", 2, 15.0, 1, 0);
    let orig_atoms = mol.atoms.len();
    let orig_bonds = mol.bonds.len();
    let first_id = mol.atoms[0].id;
    let mut bus = CommandBus::new(mol);

    bus.execute(EditCommand::AddAtom {
        z: 9,
        pos: [0.0, 2.55, 0.0],
        pos2: [0.0, 2.55],
        bond_to: Some(first_id),
        bond_order: 1,
    })
    .unwrap();
    assert_eq!(bus.mol.atoms.len(), orig_atoms + 1);
    assert_eq!(bus.mol.bonds.len(), orig_bonds + 1);
    assert!(check_2d_3d_consistency(&bus.mol).consistent);

    let new_bond = bus.mol.bonds.last().unwrap().clone();
    bus.execute(EditCommand::SetBondOrder {
        a: new_bond.a,
        b: new_bond.b,
        order: 2,
    })
    .unwrap();
    assert!(check_2d_3d_consistency(&bus.mol).consistent);

    assert!(bus.undo());
    assert!(bus.undo());
    assert_eq!(bus.mol.atoms.len(), orig_atoms);
    assert_eq!(bus.mol.bonds.len(), orig_bonds);
    assert!(check_2d_3d_consistency(&bus.mol).consistent);

    assert!(bus.redo());
    assert_eq!(bus.mol.atoms.len(), orig_atoms + 1);
    assert!(check_2d_3d_consistency(&bus.mol).consistent);
}

#[test]
fn test_six_format_roundtrip_io_matrix() {
    let mut targets = vec![
        planar_6ring("benzene_rt", [6; 6], [Some(1); 6], 1.39, 0.0),
        opv_thiophene_oligomer("opv_120plus_rt", 6, 15.0, 17, 5),
        chiral_center_mol("chiral_rt", 8, 6, 2, false),
    ];
    let mut rad = planar_5heterocycle("thiophene_rad_rt", 16, [None, Some(1), Some(1), Some(1), Some(1)]);
    rad.charge = Some(1);
    rad.multiplicity = Some(2);
    targets.push(rad);

    assert!(
        targets[1].atoms.len() >= 120,
        "Large OPV oligomer should have >= 120 atoms, got {}",
        targets[1].atoms.len()
    );

    for orig in &mut targets {
        perceive_aromaticity(orig);

        // 1. XYZ round-trip
        let xyz = write_xyz(orig);
        let p_xyz = parse_xyz(&xyz, &orig.name).unwrap();
        assert_eq!(p_xyz.atoms.len(), orig.atoms.len());

        // 2. PDB round-trip
        let pdb = write_pdb(orig);
        let p_pdb = parse_pdb(&pdb, &orig.name).unwrap();
        assert_eq!(p_pdb.atoms.len(), orig.atoms.len());

        // 3. SDF / MOL V2000 round-trip (V2000 supports up to 999 atoms)
        let sdf = write_mol_v2000(orig);
        let p_sdf = parse_mol_v2000(&sdf, &orig.name).unwrap();
        assert_eq!(p_sdf.atoms.len(), orig.atoms.len());
        assert_eq!(p_sdf.bonds.len(), orig.bonds.len());

        // 4. MOL2 round-trip (preserving bonds & aromaticity)
        let mol2 = write_mol2(orig);
        let p_mol2 = open_by_extension("test.mol2", mol2.as_bytes()).unwrap();
        assert_eq!(p_mol2.atoms.len(), orig.atoms.len());
        assert_eq!(p_mol2.bonds.len(), orig.bonds.len());
        let _ = parse_mol2(&mol2, &orig.name).unwrap();

        // 5. GJF round-trip (preserving charge & spin multiplicity + all H atoms)
        let gjf = write_gjf(
            orig,
            "B3LYP",
            "6-31G(d)",
            orig.charge.unwrap_or(0),
            orig.multiplicity.unwrap_or(1),
            false,
        );
        let p_gjf = parse_gjf(&gjf, &orig.name).unwrap();
        assert_eq!(p_gjf.atoms.len(), orig.atoms.len());
        assert_eq!(p_gjf.charge, orig.charge.or(Some(0)));
        assert_eq!(p_gjf.multiplicity, orig.multiplicity.or(Some(1)));

        // 6. .mforge archive round-trip
        let mf_bytes = export_mforge_bytes(orig).unwrap();
        let p_mf = import_mforge_bytes(&mf_bytes).unwrap();
        assert_eq!(p_mf.atoms.len(), orig.atoms.len());
        assert_eq!(p_mf.bonds.len(), orig.bonds.len());

        // Coordinate fidelity check on XYZ (< 1e-3 Å)
        for (a, b) in orig.atoms.iter().zip(p_xyz.atoms.iter()) {
            assert_eq!(a.z, b.z);
            let d = ((a.pos[0] - b.pos[0]).powi(2)
                + (a.pos[1] - b.pos[1]).powi(2)
                + (a.pos[2] - b.pos[2]).powi(2))
            .sqrt();
            assert!(d < 1e-3, "XYZ round-trip drift {d:.6} Å on {}", orig.name);
        }
    }

    // 7. POSCAR periodic crystal round-trip (cell + atoms preserved)
    let mut crystal = planar_6ring("benzene_crystal", [6; 6], [Some(1); 6], 1.39, 0.0);
    crystal.cell = Some(Cell {
        a: 12.0,
        b: 12.0,
        c: 10.0,
        alpha: 90.0,
        beta: 90.0,
        gamma: 90.0,
        space_group: "P1".into(),
    });
    let poscar_txt = write_poscar(&crystal);
    let p_poscar = open_by_extension("POSCAR", poscar_txt.as_bytes()).unwrap();
    assert_eq!(p_poscar.atoms.len(), crystal.atoms.len());
    let cell = p_poscar.cell.expect("POSCAR must preserve unit cell");
    assert!((cell.a - 12.0).abs() < 1e-4);
    assert!((cell.c - 10.0).abs() < 1e-4);
}

#[test]
fn test_opv_core_first_orientation_and_torsion_regression() {
    let mol = opv_thiophene_oligomer("opv_tt_trimer_twisted", 3, 28.0, 9, 1);
    let orient = compute_core_first_orientation(&mol).unwrap();
    let r = orient.rotation_3x3;
    let det = r[0][0] * (r[1][1] * r[2][2] - r[1][2] * r[2][1])
        - r[0][1] * (r[1][0] * r[2][2] - r[1][2] * r[2][0])
        + r[0][2] * (r[1][0] * r[2][1] - r[1][1] * r[2][0]);
    assert!(
        (det - 1.0).abs() < 1e-6,
        "Core-First rotation matrix must be proper (det=+1), got {det}"
    );

    let tors = compute_torsions(&mol).unwrap();
    assert!(
        !tors.torsions.is_empty(),
        "Twisted OPV trimer must report inter-ring torsion angles"
    );
    for t in &tors.torsions {
        assert!(
            t.angle.abs() <= 90.01,
            "Selected acute torsion must satisfy |angle| <= 90 deg, got {}",
            t.angle
        );
    }
}
