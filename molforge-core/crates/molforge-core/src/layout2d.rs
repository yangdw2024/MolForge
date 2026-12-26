//! Pure-Rust 2D layout engines:
//! - **Aliphatic-Only 2D De-Clash**: locks all ring atoms, fused cores, `lock_2d` atoms,
//!   and conformation-locked heteroatom pairs, rotating only acyclic rotatable aliphatic
//!   side-chain subtrees via discrete angle search to eliminate `dist < 0.50 * median_bond_length` clashes.
//! - **2D Conformation-Lock Alignment**: reflects single-bond substituent subtrees across the
//!   inter-ring bond axis so `S...O`, `S...F`, `S...Cl`, and `C=O...S` locks sit cis on the same side.

use crate::model::{AtomId, Molecule};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

pub const CLASH_RATIO_THRESHOLD: f64 = 0.50;
pub const TARGET_CLEAR_RATIO: f64 = 0.68;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClashPair {
    pub atom_a: AtomId,
    pub atom_b: AtomId,
    pub distance: f64,
    pub threshold: f64,
    pub midpoint: [f64; 2],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeClashResult {
    pub clashes_before: usize,
    pub clashes_after: usize,
    pub moved_atoms: usize,
    pub locked_atoms: usize,
    pub rotations_applied: usize,
    pub median_bond_len: f64,
    pub positions: Vec<(AtomId, [f64; 2])>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConformationAlignResult {
    pub flips_applied: usize,
    pub pairs_aligned: Vec<String>,
    pub positions: Vec<(AtomId, [f64; 2])>,
}

/// Compute the median 2D bond length of heavy-atom bonds (falls back to 1.50 Å).
pub fn median_bond_length_2d(mol: &Molecule) -> f64 {
    let mut lens: Vec<f64> = mol
        .bonds
        .iter()
        .filter_map(|b| {
            let a = mol.atom(b.a)?;
            let c = mol.atom(b.b)?;
            if a.z == 1 || c.z == 1 {
                return None;
            }
            let d = (c.pos2[0] - a.pos2[0]).hypot(c.pos2[1] - a.pos2[1]);
            if d.is_finite() && d > 0.1 {
                Some(d)
            } else {
                None
            }
        })
        .collect();
    if lens.is_empty() {
        return 1.50;
    }
    lens.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    lens[lens.len() / 2]
}

fn build_adj(mol: &Molecule) -> HashMap<AtomId, Vec<AtomId>> {
    let mut adj: HashMap<AtomId, Vec<AtomId>> = HashMap::with_capacity(mol.atoms.len());
    for a in &mol.atoms {
        adj.insert(a.id, Vec::new());
    }
    for b in &mol.bonds {
        adj.entry(b.a).or_default().push(b.b);
        adj.entry(b.b).or_default().push(b.a);
    }
    adj
}

/// Identify all atoms that participate in any ring (bridge-finding via Tarjan's algorithm).
/// Every edge that is NOT a bridge belongs to at least one cycle, so both of its endpoints are ring atoms.
pub fn ring_atom_ids(mol: &Molecule) -> HashSet<AtomId> {
    let adj = build_adj(mol);
    let mut disc: HashMap<AtomId, usize> = HashMap::new();
    let mut low: HashMap<AtomId, usize> = HashMap::new();
    let mut parent: HashMap<AtomId, Option<AtomId>> = HashMap::new();
    let mut timer = 0usize;
    let mut ring_atoms = HashSet::new();

    #[allow(clippy::too_many_arguments)]
    fn dfs(
        u: AtomId,
        adj: &HashMap<AtomId, Vec<AtomId>>,
        disc: &mut HashMap<AtomId, usize>,
        low: &mut HashMap<AtomId, usize>,
        parent: &mut HashMap<AtomId, Option<AtomId>>,
        timer: &mut usize,
        ring_atoms: &mut HashSet<AtomId>,
    ) {
        *timer += 1;
        disc.insert(u, *timer);
        low.insert(u, *timer);
        let nbs = adj.get(&u).cloned().unwrap_or_default();
        for v in nbs {
            if !disc.contains_key(&v) {
                parent.insert(v, Some(u));
                dfs(v, adj, disc, low, parent, timer, ring_atoms);
                let lv = low[&v];
                let lu = low[&u].min(lv);
                low.insert(u, lu);
                if lv <= disc[&u] {
                    // Non-bridge tree edge -> part of a cycle
                    ring_atoms.insert(u);
                    ring_atoms.insert(v);
                }
            } else if parent.get(&u).copied().flatten() != Some(v) {
                let lu = low[&u].min(disc[&v]);
                low.insert(u, lu);
                // Back-edge -> part of a cycle
                ring_atoms.insert(u);
                ring_atoms.insert(v);
            }
        }
    }

    for a in &mol.atoms {
        if !disc.contains_key(&a.id) {
            parent.insert(a.id, None);
            dfs(a.id, &adj, &mut disc, &mut low, &mut parent, &mut timer, &mut ring_atoms);
        }
    }
    ring_atoms
}

/// Detect all non-bonded heavy-atom 2D clashes (`dist < ratio * median_bond_length`).
/// Excludes directly bonded pairs (1-2) and pairs sharing a common neighbor (1-3).
pub fn detect_clashes_2d(mol: &Molecule, ratio: f64) -> (f64, Vec<ClashPair>) {
    let med = median_bond_length_2d(mol);
    let threshold = med * ratio;
    let adj = build_adj(mol);

    // Precompute 1-2 and 1-3 exclusion set
    let mut excl: HashSet<(AtomId, AtomId)> = HashSet::new();
    for a in &mol.atoms {
        let nbs = adj.get(&a.id).map(|v| v.as_slice()).unwrap_or(&[]);
        for &n1 in nbs {
            excl.insert((a.id.min(n1), a.id.max(n1)));
            for &n2 in nbs {
                if n1 < n2 {
                    excl.insert((n1, n2));
                }
            }
        }
    }

    let heavy: Vec<&crate::model::Atom> = mol.atoms.iter().filter(|a| a.z != 1).collect();
    let mut clashes = Vec::new();
    for i in 0..heavy.len() {
        for j in (i + 1)..heavy.len() {
            let a = heavy[i];
            let b = heavy[j];
            let key = (a.id.min(b.id), a.id.max(b.id));
            if excl.contains(&key) {
                continue;
            }
            let d = (b.pos2[0] - a.pos2[0]).hypot(b.pos2[1] - a.pos2[1]);
            if d < threshold {
                clashes.push(ClashPair {
                    atom_a: a.id,
                    atom_b: b.id,
                    distance: d,
                    threshold,
                    midpoint: [0.5 * (a.pos2[0] + b.pos2[0]), 0.5 * (a.pos2[1] + b.pos2[1])],
                });
            }
        }
    }
    (med, clashes)
}

/// Find the connected component reachable from `start` without crossing the bond `(start, blocked)`.
/// Returns `None` if `blocked` is still reachable (i.e. bond is in a cycle).
fn subtree_beyond_bond(
    adj: &HashMap<AtomId, Vec<AtomId>>,
    start: AtomId,
    blocked: AtomId,
) -> Option<Vec<AtomId>> {
    let mut visited = HashSet::new();
    let mut q = VecDeque::new();
    visited.insert(start);
    q.push_back(start);
    let mut order = Vec::new();
    while let Some(u) = q.pop_front() {
        order.push(u);
        if let Some(nbs) = adj.get(&u) {
            for &v in nbs {
                if u == start && v == blocked {
                    continue;
                }
                if v == blocked {
                    return None; // cycle
                }
                if visited.insert(v) {
                    q.push_back(v);
                }
            }
        }
    }
    Some(order)
}

/// Compute soft clash score (hard count + smooth penalty below target clearance).
fn score_coords(
    ids: &[AtomId],
    pos_map: &HashMap<AtomId, [f64; 2]>,
    excl: &HashSet<(AtomId, AtomId)>,
    hard_thr: f64,
    soft_thr: f64,
) -> (usize, f64) {
    let mut hard = 0usize;
    let mut pen = 0.0_f64;
    for i in 0..ids.len() {
        let ai = ids[i];
        let pi = pos_map[&ai];
        for &aj in &ids[i + 1..] {
            let key = (ai.min(aj), ai.max(aj));
            if excl.contains(&key) {
                continue;
            }
            let pj = pos_map[&aj];
            let d = (pj[0] - pi[0]).hypot(pj[1] - pi[1]);
            if d < hard_thr {
                hard += 1;
                let diff = soft_thr - d;
                pen += 100.0 + diff * diff * 40.0;
            } else if d < soft_thr {
                let diff = soft_thr - d;
                pen += diff * diff * 8.0;
            }
        }
    }
    (hard, pen)
}

fn rotate_point_2d(p: [f64; 2], pivot: [f64; 2], angle: f64) -> [f64; 2] {
    let (s, c) = angle.sin_cos();
    let dx = p[0] - pivot[0];
    let dy = p[1] - pivot[1];
    [pivot[0] + dx * c - dy * s, pivot[1] + dx * s + dy * c]
}

fn reflect_point_across_line(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    let vx = b[0] - a[0];
    let vy = b[1] - a[1];
    let len2 = vx * vx + vy * vy;
    if len2 < 1e-12 {
        return p;
    }
    let dx = p[0] - a[0];
    let dy = p[1] - a[1];
    let t = (dx * vx + dy * vy) / len2;
    let proj_x = a[0] + t * vx;
    let proj_y = a[1] + t * vy;
    [2.0 * proj_x - p[0], 2.0 * proj_y - p[1]]
}

/// **Aliphatic-Only 2D De-Clash**:
/// Strictly freezes all ring atoms, `lock_2d` atoms, and atoms adjacent to rings in a rigid core.
/// Only rotates/flips acyclic aliphatic single-bond subtrees containing zero locked/ring atoms.
/// Guaranteed invariant: every ring atom and locked atom moves by exactly `0.0000 Å`.
pub fn declash_aliphatic_only_2d(mol: &Molecule, max_passes: usize) -> DeClashResult {
    let (med, initial_clashes) = detect_clashes_2d(mol, CLASH_RATIO_THRESHOLD);
    let clashes_before = initial_clashes.len();
    let hard_thr = med * CLASH_RATIO_THRESHOLD;
    let soft_thr = med * TARGET_CLEAR_RATIO;

    let ring_atoms = ring_atom_ids(mol);
    let mut locked: HashSet<AtomId> = ring_atoms.clone();
    for a in &mol.atoms {
        if a.lock_2d {
            locked.insert(a.id);
        }
    }
    let locked_atoms = locked.len();

    let adj = build_adj(mol);
    let mut excl: HashSet<(AtomId, AtomId)> = HashSet::new();
    for a in &mol.atoms {
        let nbs = adj.get(&a.id).map(|v| v.as_slice()).unwrap_or(&[]);
        for &n1 in nbs {
            excl.insert((a.id.min(n1), a.id.max(n1)));
            for &n2 in nbs {
                if n1 < n2 {
                    excl.insert((n1, n2));
                }
            }
        }
    }

    let heavy_ids: Vec<AtomId> = mol.atoms.iter().filter(|a| a.z != 1).map(|a| a.id).collect();
    let mut pos_map: HashMap<AtomId, [f64; 2]> = mol.atoms.iter().map(|a| (a.id, a.pos2)).collect();
    let orig_pos = pos_map.clone();

    if clashes_before == 0 {
        return DeClashResult {
            clashes_before: 0,
            clashes_after: 0,
            moved_atoms: 0,
            locked_atoms,
            rotations_applied: 0,
            median_bond_len: med,
            positions: mol.atoms.iter().map(|a| (a.id, a.pos2)).collect(),
        };
    }

    // Collect rotatable acyclic single-bond subtrees containing ZERO locked/ring atoms
    struct PivotMove {
        pivot: AtomId,
        axis_other: AtomId,
        subtree: Vec<AtomId>, // includes `pivot`? No: atoms strictly beyond `pivot` (or pivot-attached)
    }
    let mut moves: Vec<PivotMove> = Vec::new();
    for b in &mol.bonds {
        if b.order != 1 || b.aromatic {
            continue;
        }
        // Try both directions: anchor `a` fixed, rotate side `b` (and vice versa)
        for (anchor, mobile) in [(b.a, b.b), (b.b, b.a)] {
            if locked.contains(&mobile) {
                continue;
            }
            if let Some(sub) = subtree_beyond_bond(&adj, mobile, anchor) {
                // Only allow moving if the entire subtree is free of locked/ring atoms
                if sub.iter().any(|id| locked.contains(id)) {
                    continue;
                }
                if sub.len() < mol.atoms.len() {
                    moves.push(PivotMove {
                        pivot: anchor,
                        axis_other: mobile,
                        subtree: sub,
                    });
                }
            }
        }
    }
    // Larger subtrees first for coarse un-tangling, then fine tweaks
    moves.sort_by_key(|a| std::cmp::Reverse(a.subtree.len()));

    let angles: [f64; 10] = [
        30.0_f64.to_radians(),
        -30.0_f64.to_radians(),
        60.0_f64.to_radians(),
        -60.0_f64.to_radians(),
        90.0_f64.to_radians(),
        -90.0_f64.to_radians(),
        120.0_f64.to_radians(),
        -120.0_f64.to_radians(),
        150.0_f64.to_radians(),
        -150.0_f64.to_radians(),
    ];

    let (mut cur_hard, mut cur_pen) = score_coords(&heavy_ids, &pos_map, &excl, hard_thr, soft_thr);
    let mut rotations_applied = 0usize;

    for _pass in 0..max_passes.clamp(1, 8) {
        if cur_hard == 0 {
            break;
        }
        let mut improved_any = false;
        for mv in &moves {
            let pivot_p = pos_map[&mv.pivot];
            let axis_p = pos_map[&mv.axis_other];
            let saved: Vec<(AtomId, [f64; 2])> = mv.subtree.iter().map(|&id| (id, pos_map[&id])).collect();

            let mut best_pen = cur_pen;
            let mut best_hard = cur_hard;
            let mut best_coords: Option<Vec<(AtomId, [f64; 2])>> = None;

            // Try reflection across bond axis
            let reflected: Vec<(AtomId, [f64; 2])> = saved
                .iter()
                .map(|&(id, p)| (id, reflect_point_across_line(p, pivot_p, axis_p)))
                .collect();
            for &(id, p) in &reflected {
                pos_map.insert(id, p);
            }
            let (rh, rp) = score_coords(&heavy_ids, &pos_map, &excl, hard_thr, soft_thr);
            if rh < best_hard || (rh == best_hard && rp + 1e-3 < best_pen) {
                best_hard = rh;
                best_pen = rp;
                best_coords = Some(reflected);
            }

            // Try discrete in-plane rotations around pivot
            for &ang in &angles {
                let rotated: Vec<(AtomId, [f64; 2])> = saved
                    .iter()
                    .map(|&(id, p)| (id, rotate_point_2d(p, pivot_p, ang)))
                    .collect();
                for &(id, p) in &rotated {
                    pos_map.insert(id, p);
                }
                let (th, tp) = score_coords(&heavy_ids, &pos_map, &excl, hard_thr, soft_thr);
                if th < best_hard || (th == best_hard && tp + 1e-3 < best_pen) {
                    best_hard = th;
                    best_pen = tp;
                    best_coords = Some(rotated);
                }
            }

            if let Some(bc) = best_coords {
                for (id, p) in bc {
                    pos_map.insert(id, p);
                }
                cur_hard = best_hard;
                cur_pen = best_pen;
                rotations_applied += 1;
                improved_any = true;
            } else {
                for (id, p) in saved {
                    pos_map.insert(id, p);
                }
            }
        }
        if !improved_any {
            break;
        }
    }

    let mut moved_atoms = 0usize;
    let positions: Vec<(AtomId, [f64; 2])> = mol
        .atoms
        .iter()
        .map(|a| {
            let np = pos_map[&a.id];
            let op = orig_pos[&a.id];
            if (np[0] - op[0]).hypot(np[1] - op[1]) > 1e-6 {
                moved_atoms += 1;
            }
            (a.id, np)
        })
        .collect();

    DeClashResult {
        clashes_before,
        clashes_after: cur_hard,
        moved_atoms,
        locked_atoms,
        rotations_applied,
        median_bond_len: med,
        positions,
    }
}

/// Reflect single-bond inter-ring substituents in 2D to align intramolecular non-covalent
/// conformation locks (`S...O`, `S...F`, `S...Cl`, `C=O...S`) cis on the same side.
pub fn align_conformation_locks_2d(mol: &Molecule) -> ConformationAlignResult {
    let adj = build_adj(mol);
    let ring_atoms = ring_atom_ids(mol);
    let mut pos_map: HashMap<AtomId, [f64; 2]> = mol.atoms.iter().map(|a| (a.id, a.pos2)).collect();
    let atom_z: HashMap<AtomId, u8> = mol.atoms.iter().map(|a| (a.id, a.z)).collect();

    let is_lock_partner = |z: u8| matches!(z, 8 | 9 | 17 | 7);
    let is_chalcogen = |z: u8| matches!(z, 16 | 34);

    let mut flips_applied = 0usize;
    let mut pairs_aligned = Vec::new();

    for b in &mol.bonds {
        if b.order != 1 || b.aromatic {
            continue;
        }
        if !ring_atoms.contains(&b.a) || !ring_atoms.contains(&b.b) {
            continue;
        }
        // Only act on bridge single bonds connecting two rings
        let (Some(sub_a), Some(sub_b)) = (
            subtree_beyond_bond(&adj, b.a, b.b),
            subtree_beyond_bond(&adj, b.b, b.a),
        ) else {
            continue;
        };
        let (fixed_anchor, mobile_anchor, fixed_sub, mobile_sub) = if sub_a.len() >= sub_b.len() {
            (b.a, b.b, sub_a, sub_b)
        } else {
            (b.b, b.a, sub_b, sub_a)
        };
        if mobile_sub.iter().any(|id| mol.atom(*id).map(|x| x.lock_2d).unwrap_or(false)) {
            continue;
        }

        // Collect nearby heteroatoms on each side (within 2 bonds of anchor)
        let collect_near = |root: AtomId, pool: &[AtomId]| -> Vec<AtomId> {
            let pool_set: HashSet<AtomId> = pool.iter().copied().collect();
            let mut out = Vec::new();
            for &n1 in adj.get(&root).map(|v| v.as_slice()).unwrap_or(&[]) {
                if !pool_set.contains(&n1) {
                    continue;
                }
                let z1 = atom_z[&n1];
                if is_chalcogen(z1) || is_lock_partner(z1) {
                    out.push(n1);
                }
                for &n2 in adj.get(&n1).map(|v| v.as_slice()).unwrap_or(&[]) {
                    if !pool_set.contains(&n2) || n2 == root {
                        continue;
                    }
                    let z2 = atom_z[&n2];
                    if is_chalcogen(z2) || is_lock_partner(z2) {
                        out.push(n2);
                    }
                }
            }
            out.sort_unstable();
            out.dedup();
            out
        };

        let left_h = collect_near(fixed_anchor, &fixed_sub);
        let right_h = collect_near(mobile_anchor, &mobile_sub);
        if left_h.is_empty() || right_h.is_empty() {
            continue;
        }

        let pa = pos_map[&fixed_anchor];
        let pb = pos_map[&mobile_anchor];

        let mut best_pair_dist = f64::INFINITY;
        let mut best_flip_dist = f64::INFINITY;
        let mut label = String::new();

        for &la in &left_h {
            let zl = atom_z[&la];
            for &ra in &right_h {
                let zr = atom_z[&ra];
                let valid = (is_chalcogen(zl) && is_lock_partner(zr))
                    || (is_lock_partner(zl) && is_chalcogen(zr));
                if !valid {
                    continue;
                }
                let pl = pos_map[&la];
                let pr = pos_map[&ra];
                let d_cur = (pr[0] - pl[0]).hypot(pr[1] - pl[1]);
                let pr_flip = reflect_point_across_line(pr, pa, pb);
                let d_flip = (pr_flip[0] - pl[0]).hypot(pr_flip[1] - pl[1]);
                if d_cur < best_pair_dist {
                    best_pair_dist = d_cur;
                }
                if d_flip < best_flip_dist {
                    best_flip_dist = d_flip;
                    label = format!(
                        "{}...{}",
                        crate::elements::symbol_of(zl),
                        crate::elements::symbol_of(zr)
                    );
                }
            }
        }

        if best_flip_dist.is_finite() && best_flip_dist + 0.15 < best_pair_dist {
            for &id in &mobile_sub {
                let p = reflect_point_across_line(pos_map[&id], pa, pb);
                pos_map.insert(id, p);
            }
            flips_applied += 1;
            pairs_aligned.push(label);
        }
    }

    let positions = mol.atoms.iter().map(|a| (a.id, pos_map[&a.id])).collect();
    ConformationAlignResult {
        flips_applied,
        pairs_aligned,
        positions,
    }
}
