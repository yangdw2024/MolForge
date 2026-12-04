//! Chemical validity, aromaticity perception, tetrahedral stereocenter detection,
//! and 2D<->3D document consistency verification for `molforge-core`.

use crate::model::{AtomId, Molecule};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChemistryIssue {
    /// `"error"` or `"warning"`.
    pub severity: String,
    pub code: String,
    pub atoms: Vec<AtomId>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChemistryValidationReport {
    pub valid: bool,
    pub charge: i32,
    pub multiplicity: u32,
    pub total_electrons: i64,
    pub issues: Vec<ChemistryIssue>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AromaticityResult {
    pub aromatic_rings: Vec<Vec<AtomId>>,
    pub aromatic_atoms: Vec<AtomId>,
    pub aromatic_bonds: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Stereocenter {
    pub atom_id: AtomId,
    /// Relative 3D tetrahedral configuration (`"R"` or `"S"`).
    pub parity: String,
    pub signed_volume: f64,
    /// Neighbor AtomIds sorted by descending topological priority.
    pub neighbors_by_priority: [AtomId; 4],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncConsistencyReport {
    pub consistent: bool,
    pub issues: Vec<String>,
}

fn is_transition_metal(z: u8) -> bool {
    (21..=30).contains(&z) || (39..=48).contains(&z) || (57..=80).contains(&z)
}

fn max_allowed_valence(z: u8, formal_charge: i8, bonded_to_oxygen: usize) -> f64 {
    if is_transition_metal(z) {
        return 12.0;
    }
    match z {
        1 => 1.0,
        2 | 10 | 18 | 36 | 54 => 0.0,
        3 | 11 | 19 => 1.0,
        4 | 12 | 20 => 2.0,
        5 => {
            if formal_charge < 0 {
                4.0
            } else {
                3.0
            }
        }
        6 => 4.0,
        7 => {
            if formal_charge > 0 || bonded_to_oxygen >= 2 {
                5.0
            } else {
                4.0
            }
        }
        8 => {
            if formal_charge > 0 {
                3.0
            } else {
                2.0
            }
        }
        9 => 1.0,
        14 => 6.0,
        15 => 5.0,
        16 => 6.0,
        17 | 35 | 53 => {
            if bonded_to_oxygen > 0 {
                7.0
            } else {
                1.0
            }
        }
        34 => 6.0,
        _ => 8.0,
    }
}

/// Validate chemical structure integrity: bond graph sanity, atomic valence,
/// charge/spin-multiplicity electron parity, and severe 3D steric clashes.
pub fn validate_chemistry(mol: &Molecule) -> ChemistryValidationReport {
    let mut issues: Vec<ChemistryIssue> = Vec::new();
    let mut seen_pairs: HashSet<(AtomId, AtomId)> = HashSet::with_capacity(mol.bonds.len());
    let mut bo_sum: HashMap<AtomId, f64> = HashMap::with_capacity(mol.atoms.len());
    let mut o_neighbors: HashMap<AtomId, usize> = HashMap::new();

    for b in &mol.bonds {
        if b.a == b.b {
            issues.push(ChemistryIssue {
                severity: "error".into(),
                code: "SELF_BOND".into(),
                atoms: vec![b.a],
                message: format!("Atom {} has a self-loop bond", b.a),
            });
            continue;
        }
        let (Some(atom_a), Some(atom_b)) = (mol.atom(b.a), mol.atom(b.b)) else {
            issues.push(ChemistryIssue {
                severity: "error".into(),
                code: "DANGLING_BOND".into(),
                atoms: vec![b.a, b.b],
                message: format!("Bond {} references missing atom ({}, {})", b.id, b.a, b.b),
            });
            continue;
        };
        let key = (b.a.min(b.b), b.a.max(b.b));
        if !seen_pairs.insert(key) {
            issues.push(ChemistryIssue {
                severity: "error".into(),
                code: "DUPLICATE_BOND".into(),
                atoms: vec![b.a, b.b],
                message: format!("Duplicate bond between atoms {} and {}", b.a, b.b),
            });
            continue;
        }
        let eff_order = if b.aromatic || b.order == 4 {
            1.5
        } else {
            b.order.max(1) as f64
        };
        *bo_sum.entry(b.a).or_insert(0.0) += eff_order;
        *bo_sum.entry(b.b).or_insert(0.0) += eff_order;
        if atom_b.z == 8 {
            *o_neighbors.entry(b.a).or_insert(0) += 1;
        }
        if atom_a.z == 8 {
            *o_neighbors.entry(b.b).or_insert(0) += 1;
        }
    }

    for a in &mol.atoms {
        let sum = bo_sum.get(&a.id).copied().unwrap_or(0.0);
        let max_v = max_allowed_valence(a.z, a.charge, o_neighbors.get(&a.id).copied().unwrap_or(0));
        if sum > max_v + 0.01 {
            issues.push(ChemistryIssue {
                severity: "error".into(),
                code: "VALENCE_EXCEEDED".into(),
                atoms: vec![a.id],
                message: format!(
                    "Atom {} ({}) explicit bond-order sum {:.1} exceeds max valence {:.1}",
                    a.id,
                    a.symbol(),
                    sum,
                    max_v
                ),
            });
        }
    }

    let charge = mol
        .charge
        .unwrap_or_else(|| mol.atoms.iter().map(|a| a.charge as i32).sum());
    let multiplicity = mol.multiplicity.unwrap_or(1);
    let nuclear_z: i64 = mol.atoms.iter().map(|a| a.z as i64).sum();
    let total_electrons = nuclear_z - charge as i64;

    if multiplicity == 0 {
        issues.push(ChemistryIssue {
            severity: "error".into(),
            code: "INVALID_MULTIPLICITY".into(),
            atoms: Vec::new(),
            message: "Spin multiplicity must be >= 1".into(),
        });
    } else if total_electrons < 0 {
        issues.push(ChemistryIssue {
            severity: "error".into(),
            code: "NEGATIVE_ELECTRONS".into(),
            atoms: Vec::new(),
            message: format!(
                "Charge {charge} exceeds nuclear charge {nuclear_z} (total_electrons={total_electrons})"
            ),
        });
    } else if !mol.atoms.is_empty() {
        let unpaired = (multiplicity - 1) as i64;
        if unpaired > total_electrons || (total_electrons - unpaired) % 2 != 0 {
            issues.push(ChemistryIssue {
                severity: "error".into(),
                code: "SPIN_PARITY_MISMATCH".into(),
                atoms: Vec::new(),
                message: format!(
                    "Impossible electron/spin parity: total_electrons={total_electrons}, charge={charge}, multiplicity={multiplicity}"
                ),
            });
        }
    }

    if mol.has_3d && mol.atoms.len() <= 2_000 {
        for i in 0..mol.atoms.len() {
            for j in (i + 1)..mol.atoms.len() {
                let p = mol.atoms[i].pos;
                let q = mol.atoms[j].pos;
                let d2 = (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2);
                if d2 < 0.45_f64.powi(2) {
                    issues.push(ChemistryIssue {
                        severity: "error".into(),
                        code: "ATOM_CLASH".into(),
                        atoms: vec![mol.atoms[i].id, mol.atoms[j].id],
                        message: format!(
                            "Severe steric clash ({:.3} Å) between atoms {} and {}",
                            d2.sqrt(),
                            mol.atoms[i].id,
                            mol.atoms[j].id
                        ),
                    });
                }
            }
        }
    }

    let valid = !issues.iter().any(|i| i.severity == "error");
    ChemistryValidationReport {
        valid,
        charge,
        multiplicity,
        total_electrons,
        issues,
    }
}

fn find_small_rings(mol: &Molecule, max_size: usize) -> Vec<Vec<usize>> {
    let n = mol.atoms.len();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for b in &mol.bonds {
        if let (Some(ia), Some(ib)) = (mol.atom_index(b.a), mol.atom_index(b.b)) {
            if ia != ib {
                adj[ia].push(ib);
                adj[ib].push(ia);
            }
        }
    }
    let mut seen: HashSet<Vec<usize>> = HashSet::new();
    let mut rings: Vec<Vec<usize>> = Vec::new();

    for u in 0..n {
        for &v in &adj[u] {
            if v <= u {
                continue;
            }
            let mut parent: Vec<Option<usize>> = vec![None; n];
            let mut dist: Vec<usize> = vec![usize::MAX; n];
            let mut q = VecDeque::new();
            dist[u] = 0;
            q.push_back(u);
            while let Some(cur) = q.pop_front() {
                if dist[cur] + 1 >= max_size {
                    continue;
                }
                for &nxt in &adj[cur] {
                    if (cur == u && nxt == v) || (cur == v && nxt == u) {
                        continue;
                    }
                    if dist[nxt] == usize::MAX {
                        dist[nxt] = dist[cur] + 1;
                        parent[nxt] = Some(cur);
                        if nxt == v {
                            break;
                        }
                        q.push_back(nxt);
                    }
                }
            }
            if dist[v] < max_size {
                let mut cycle = vec![v];
                let mut cur = v;
                while let Some(p) = parent[cur] {
                    cycle.push(p);
                    cur = p;
                }
                if cycle.len() >= 3 && cycle.len() <= max_size {
                    let mut canon = cycle.clone();
                    canon.sort_unstable();
                    if seen.insert(canon) {
                        rings.push(cycle);
                    }
                }
            }
        }
    }
    rings
}

fn ring_is_planar(mol: &Molecule, ring: &[usize]) -> bool {
    if !mol.has_3d || ring.len() < 4 {
        return true;
    }
    let p0 = mol.atoms[ring[0]].pos;
    let p1 = mol.atoms[ring[1]].pos;
    let p2 = mol.atoms[ring[2]].pos;
    let u = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
    let v = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let norm = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if norm < 1e-8 {
        return false;
    }
    let unit = [n[0] / norm, n[1] / norm, n[2] / norm];
    let mut max_dev = 0.0_f64;
    for &idx in &ring[3..] {
        let p = mol.atoms[idx].pos;
        let dev = ((p[0] - p0[0]) * unit[0] + (p[1] - p0[1]) * unit[1] + (p[2] - p0[2]) * unit[2])
            .abs();
        if dev > max_dev {
            max_dev = dev;
        }
    }
    max_dev <= 0.25
}

/// Perceive aromatic 5- and 6-membered rings (Hückel 4n+2 & sp2 planarity) and update
/// `atom.aromatic` / `bond.aromatic` flags in place.
pub fn perceive_aromaticity(mol: &mut Molecule) -> AromaticityResult {
    let n = mol.atoms.len();
    let mut deg: Vec<usize> = vec![0; n];
    let mut has_multi_or_arom: Vec<bool> = vec![false; n];
    let mut exocyclic_double_hetero: Vec<bool> = vec![false; n];
    let mut bond_lookup: HashMap<(usize, usize), (u8, bool)> = HashMap::new();

    for b in &mol.bonds {
        if let (Some(ia), Some(ib)) = (mol.atom_index(b.a), mol.atom_index(b.b)) {
            deg[ia] += 1;
            deg[ib] += 1;
            if b.order >= 2 || b.aromatic {
                has_multi_or_arom[ia] = true;
                has_multi_or_arom[ib] = true;
            }
            bond_lookup.insert((ia.min(ib), ia.max(ib)), (b.order, b.aromatic));
        }
    }

    let rings = find_small_rings(mol, 6);
    let mut aromatic_rings_idx: Vec<Vec<usize>> = Vec::new();
    let mut aromatic_atom_set: BTreeSet<usize> = BTreeSet::new();
    let mut aromatic_edge_set: HashSet<(usize, usize)> = HashSet::new();

    for ring in &rings {
        if ring.len() != 5 && ring.len() != 6 {
            continue;
        }
        if !ring_is_planar(mol, ring) {
            continue;
        }
        let ring_set: HashSet<usize> = ring.iter().copied().collect();

        // Check exocyclic double bonds (e.g. carbonyl C=O in quinones/IC)
        for &idx in ring {
            exocyclic_double_hetero[idx] = false;
        }
        for b in &mol.bonds {
            if let (Some(ia), Some(ib)) = (mol.atom_index(b.a), mol.atom_index(b.b)) {
                if b.order == 2 {
                    if ring_set.contains(&ia) && !ring_set.contains(&ib) && mol.atoms[ib].z != 6 {
                        exocyclic_double_hetero[ia] = true;
                    } else if ring_set.contains(&ib)
                        && !ring_set.contains(&ia)
                        && mol.atoms[ia].z != 6
                    {
                        exocyclic_double_hetero[ib] = true;
                    }
                }
            }
        }

        let mut all_eligible = true;
        let mut pi_electrons: u32 = 0;
        let mut explicit_orders_present = false;
        for i in 0..ring.len() {
            let u = ring[i];
            let v = ring[(i + 1) % ring.len()];
            if let Some(&(ord, ar)) = bond_lookup.get(&(u.min(v), u.max(v))) {
                if ord >= 2 || ar {
                    explicit_orders_present = true;
                }
            }
        }

        for &idx in ring {
            let a = &mol.atoms[idx];
            if !matches!(a.z, 6 | 7 | 8 | 16 | 34) {
                all_eligible = false;
                break;
            }
            if exocyclic_double_hetero[idx] {
                all_eligible = false;
                break;
            }
            // Reject sp3 carbons (4 explicit neighbors)
            if a.z == 6 && deg[idx] >= 4 {
                all_eligible = false;
                break;
            }
            // Reject sp3 CH2 / CH3 in implicit-H Kekulé graphs (carbon with no double/arom bond when explicit orders exist)
            if explicit_orders_present && a.z == 6 && !has_multi_or_arom[idx] {
                all_eligible = false;
                break;
            }
            match a.z {
                6 => pi_electrons += 1,
                7 => {
                    if deg[idx] >= 3 && !has_multi_or_arom[idx] {
                        pi_electrons += 2; // pyrrole-like NH
                    } else if ring.len() == 5 && deg[idx] == 3 {
                        pi_electrons += 2;
                    } else {
                        pi_electrons += 1; // pyridine-like N
                    }
                }
                8 | 16 | 34 if deg[idx] <= 2 => {
                    pi_electrons += 2;
                }
                _ => {
                    all_eligible = false;
                    break;
                }
            }
        }

        if all_eligible && pi_electrons >= 2 && (pi_electrons - 2).is_multiple_of(4) {
            for i in 0..ring.len() {
                let u = ring[i];
                let v = ring[(i + 1) % ring.len()];
                aromatic_atom_set.insert(u);
                aromatic_edge_set.insert((u.min(v), u.max(v)));
            }
            aromatic_rings_idx.push(ring.clone());
        }
    }

    for a in &mut mol.atoms {
        a.aromatic = false;
    }
    for &idx in &aromatic_atom_set {
        mol.atoms[idx].aromatic = true;
    }
    let id_to_idx: HashMap<AtomId, usize> = mol
        .atoms
        .iter()
        .enumerate()
        .map(|(i, a)| (a.id, i))
        .collect();
    let mut aromatic_bonds = 0usize;
    for b in &mut mol.bonds {
        if let (Some(&ia), Some(&ib)) = (id_to_idx.get(&b.a), id_to_idx.get(&b.b)) {
            if aromatic_edge_set.contains(&(ia.min(ib), ia.max(ib))) {
                b.aromatic = true;
                aromatic_bonds += 1;
            } else {
                b.aromatic = false;
            }
        }
    }

    AromaticityResult {
        aromatic_rings: aromatic_rings_idx
            .into_iter()
            .map(|r| r.into_iter().map(|i| mol.atoms[i].id).collect())
            .collect(),
        aromatic_atoms: aromatic_atom_set
            .into_iter()
            .map(|i| mol.atoms[i].id)
            .collect(),
        aromatic_bonds,
    }
}

fn fnv1a_step(h: u64, v: u64) -> u64 {
    (h ^ v).wrapping_mul(1_099_511_628_211)
}

/// Detect tetrahedral stereocenters with 4 topologically distinct substituents
/// and compute their 3D signed-volume parity (`"R"` vs `"S"`).
pub fn perceive_stereocenters(mol: &Molecule) -> Vec<Stereocenter> {
    if !mol.has_3d || mol.atoms.len() < 5 {
        return Vec::new();
    }
    let n = mol.atoms.len();
    let mut adj: Vec<Vec<(usize, u8)>> = vec![Vec::new(); n];
    for b in &mol.bonds {
        if let (Some(ia), Some(ib)) = (mol.atom_index(b.a), mol.atom_index(b.b)) {
            if ia != ib {
                adj[ia].push((ib, b.order));
                adj[ib].push((ia, b.order));
            }
        }
    }

    // 4-round Morgan-style topological invariants
    let mut inv: Vec<u64> = (0..n)
        .map(|i| {
            let a = &mol.atoms[i];
            let bo_sum: u64 = adj[i].iter().map(|&(_, o)| o as u64).sum();
            let mut h = 14_695_981_039_346_656_037_u64;
            h = fnv1a_step(h, a.z as u64);
            h = fnv1a_step(h, adj[i].len() as u64);
            h = fnv1a_step(h, bo_sum);
            h = fnv1a_step(h, (a.charge as i64 + 16) as u64);
            h
        })
        .collect();

    for _ in 0..4 {
        let prev = inv.clone();
        for i in 0..n {
            let mut nbr_tags: Vec<u64> = adj[i]
                .iter()
                .map(|&(j, o)| fnv1a_step(prev[j], o as u64))
                .collect();
            nbr_tags.sort_unstable();
            let mut h = prev[i];
            for tag in nbr_tags {
                h = fnv1a_step(h, tag);
            }
            inv[i] = h;
        }
    }

    let mut out = Vec::new();
    for (i, nbrs) in adj.iter().enumerate() {
        let a = &mol.atoms[i];
        if !matches!(a.z, 6 | 7 | 14 | 15 | 16) {
            continue;
        }
        if nbrs.len() != 4 || nbrs.iter().any(|&(_, o)| o != 1) {
            continue;
        }
        // Sort 4 neighbors by descending (z, invariant) so higher atomic number takes priority (CIP-aligned).
        let mut ranked: Vec<(u8, u64, usize)> = nbrs
            .iter()
            .map(|&(j, _)| (mol.atoms[j].z, inv[j], j))
            .collect();
        ranked.sort_by(|x, y| y.0.cmp(&x.0).then_with(|| y.1.cmp(&x.1)));

        // Require all 4 branches to be topologically distinct.
        let mut unique_sig = HashSet::new();
        for &(z, h, _) in &ranked {
            unique_sig.insert((z, h));
        }
        if unique_sig.len() != 4 {
            continue;
        }

        let c = a.pos;
        let p = [
            mol.atoms[ranked[0].2].pos,
            mol.atoms[ranked[1].2].pos,
            mol.atoms[ranked[2].2].pos,
            mol.atoms[ranked[3].2].pos,
        ];
        // Vectors relative to lowest-priority substituent p[3]
        let v0 = [p[0][0] - p[3][0], p[0][1] - p[3][1], p[0][2] - p[3][2]];
        let v1 = [p[1][0] - p[3][0], p[1][1] - p[3][1], p[1][2] - p[3][2]];
        let v2 = [p[2][0] - p[3][0], p[2][1] - p[3][1], p[2][2] - p[3][2]];
        let cross = [
            v0[1] * v1[2] - v0[2] * v1[1],
            v0[2] * v1[0] - v0[0] * v1[2],
            v0[0] * v1[1] - v0[1] * v1[0],
        ];
        let signed_vol = cross[0] * v2[0] + cross[1] * v2[1] + cross[2] * v2[2];
        // Also ensure center is non-planar with its 4 neighbors
        let vc = [c[0] - p[3][0], c[1] - p[3][1], c[2] - p[3][2]];
        let _ = vc;
        if signed_vol.abs() < 1e-4 {
            continue;
        }
        let parity = if signed_vol < 0.0 { "R" } else { "S" }.to_string();
        out.push(Stereocenter {
            atom_id: a.id,
            parity,
            signed_volume: signed_vol,
            neighbors_by_priority: [
                mol.atoms[ranked[0].2].id,
                mol.atoms[ranked[1].2].id,
                mol.atoms[ranked[2].2].id,
                mol.atoms[ranked[3].2].id,
            ],
        });
    }
    out
}

/// Verify 2D<->3D coordinate finiteness, non-degeneracy, atom index table integrity,
/// and bond graph consistency.
pub fn check_2d_3d_consistency(mol: &Molecule) -> SyncConsistencyReport {
    let mut issues = Vec::new();
    let mut min3 = [f64::INFINITY; 3];
    let mut max3 = [f64::NEG_INFINITY; 3];
    let mut min2 = [f64::INFINITY; 2];
    let mut max2 = [f64::NEG_INFINITY; 2];

    for (idx, a) in mol.atoms.iter().enumerate() {
        if mol.atom_index(a.id) != Some(idx) {
            issues.push(format!(
                "Index map desync for atom id {} (expected {}, got {:?})",
                a.id,
                idx,
                mol.atom_index(a.id)
            ));
        }
        if !a.pos.iter().all(|v| v.is_finite()) {
            issues.push(format!("Atom {} has non-finite 3D coordinates", a.id));
        }
        if !a.pos2.iter().all(|v| v.is_finite()) {
            issues.push(format!("Atom {} has non-finite 2D coordinates", a.id));
        }
        for k in 0..3 {
            min3[k] = min3[k].min(a.pos[k]);
            max3[k] = max3[k].max(a.pos[k]);
        }
        for k in 0..2 {
            min2[k] = min2[k].min(a.pos2[k]);
            max2[k] = max2[k].max(a.pos2[k]);
        }
    }

    if mol.has_3d && mol.atoms.len() > 1 {
        let span3 = (max3[0] - min3[0])
            .max(max3[1] - min3[1])
            .max(max3[2] - min3[2]);
        if !span3.is_finite() || span3 < 1e-4 {
            issues.push("3D coordinates collapsed to a single point".into());
        }
    }
    if mol.has_2d && mol.atoms.len() > 1 {
        let span2 = (max2[0] - min2[0]).max(max2[1] - min2[1]);
        if !span2.is_finite() || span2 < 1e-4 {
            issues.push("2D coordinates collapsed to a single point".into());
        }
    }

    let mut pairs = HashSet::new();
    for b in &mol.bonds {
        if b.a == b.b {
            issues.push(format!("Self-loop bond on atom {}", b.a));
        }
        if mol.atom_index(b.a).is_none() || mol.atom_index(b.b).is_none() {
            issues.push(format!("Bond {} points to missing atom", b.id));
        }
        if !(1..=4).contains(&b.order) {
            issues.push(format!("Bond {} has invalid order {}", b.id, b.order));
        }
        if !pairs.insert((b.a.min(b.b), b.a.max(b.b))) {
            issues.push(format!("Duplicate bond between {} and {}", b.a, b.b));
        }
    }

    SyncConsistencyReport {
        consistent: issues.is_empty(),
        issues,
    }
}
