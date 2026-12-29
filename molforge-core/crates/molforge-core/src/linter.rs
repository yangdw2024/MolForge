//! Real-time pure-Rust Chemical Linter covering ChemDraw validity checks plus
//! the OSC 16-class structural pitfall rules from the 903-paper / 466-molecule blueprint.
//!
//! Runs in `< 10 ms` per molecule with zero Python dependency.

use crate::chemistry;
use crate::layout2d::{detect_clashes_2d, ring_atom_ids, CLASH_RATIO_THRESHOLD};
use crate::model::{AtomId, BondId, Molecule};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LintIssue {
    pub code: String,
    /// `"error"`, `"warning"`, or `"info"`.
    pub severity: String,
    pub category: String,
    pub message: String,
    pub atoms: Vec<AtomId>,
    #[serde(default)]
    pub bonds: Vec<BondId>,
    #[serde(default)]
    pub point_2d: Option<[f64; 2]>,
    #[serde(default)]
    pub fix_action: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LintReport {
    pub ok: bool,
    pub error_count: usize,
    pub warning_count: usize,
    pub clash_count: usize,
    pub median_bond_len: f64,
    pub ring_atom_count: usize,
    pub issues: Vec<LintIssue>,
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

/// Find small elementary 5- and 6-membered rings (sufficient for thiophene, furan, pyrrole, benzene, BDT, BDD).
fn find_small_rings(mol: &Molecule) -> Vec<Vec<AtomId>> {
    let adj = build_adj(mol);
    let mut seen: HashSet<Vec<AtomId>> = HashSet::new();
    let mut rings = Vec::new();

    for target_len in [5usize, 6usize] {
        for start_atom in &mol.atoms {
            let start = start_atom.id;
            let mut stack: Vec<(AtomId, Vec<AtomId>)> = vec![(start, vec![start])];
            while let Some((u, path)) = stack.pop() {
                if path.len() == target_len {
                    if let Some(nbs) = adj.get(&u) {
                        if nbs.contains(&start) {
                            let mut key = path.clone();
                            key.sort_unstable();
                            if seen.insert(key) {
                                rings.push(path);
                            }
                        }
                    }
                    continue;
                }
                if let Some(nbs) = adj.get(&u) {
                    for &v in nbs {
                        if v < start || path.contains(&v) {
                            continue;
                        }
                        let mut np = path.clone();
                        np.push(v);
                        stack.push((v, np));
                    }
                }
            }
        }
    }
    rings
}

fn is_hetero_5_ring(mol: &Molecule, ring: &[AtomId]) -> Option<AtomId> {
    if ring.len() != 5 {
        return None;
    }
    let mut hetero = None;
    for &id in ring {
        let z = mol.atom(id)?.z;
        if matches!(z, 16 | 34 | 8 | 7) {
            if hetero.is_some() {
                return None; // >1 heteroatom (e.g., thiazole/BT) handled separately
            }
            hetero = Some(id);
        } else if z != 6 {
            return None;
        }
    }
    hetero
}

fn order_5_ring_from_hetero(mol: &Molecule, ring: &[AtomId], h: AtomId) -> Vec<AtomId> {
    let adj = build_adj(mol);
    let set: HashSet<AtomId> = ring.iter().copied().collect();
    let mut ordered = vec![h];
    let mut prev = h;
    let mut cur = adj[&h]
        .iter()
        .copied()
        .find(|n| set.contains(n))
        .unwrap_or(h);
    for _ in 0..4 {
        ordered.push(cur);
        let next = adj[&cur]
            .iter()
            .copied()
            .find(|n| set.contains(n) && *n != prev)
            .unwrap_or(cur);
        prev = cur;
        cur = next;
    }
    ordered
}

fn ring_shares_edge(r1: &[AtomId], r2: &[AtomId]) -> Vec<AtomId> {
    let s1: HashSet<AtomId> = r1.iter().copied().collect();
    r2.iter().copied().filter(|id| s1.contains(id)).collect()
}

fn is_benzene_6(mol: &Molecule, ring: &[AtomId]) -> bool {
    ring.len() == 6 && ring.iter().all(|&id| mol.atom(id).map(|a| a.z == 6).unwrap_or(false))
}

fn has_carbonyl_on_atom(mol: &Molecule, adj: &HashMap<AtomId, Vec<AtomId>>, c_id: AtomId) -> bool {
    adj.get(&c_id)
        .map(|nbs| {
            nbs.iter().any(|&nb| {
                mol.atom(nb).map(|a| a.z == 8).unwrap_or(false)
                    && mol.bond_between(c_id, nb).map(|b| b.order == 2).unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

fn count_disconnected_components(mol: &Molecule, adj: &HashMap<AtomId, Vec<AtomId>>) -> usize {
    let mut visited = HashSet::new();
    let mut count = 0usize;
    for a in &mol.atoms {
        if !visited.insert(a.id) {
            continue;
        }
        count += 1;
        let mut q = VecDeque::new();
        q.push_back(a.id);
        while let Some(u) = q.pop_front() {
            if let Some(nbs) = adj.get(&u) {
                for &v in nbs {
                    if visited.insert(v) {
                        q.push_back(v);
                    }
                }
            }
        }
    }
    count
}

/// Run the full pure-Rust real-time linter on `mol`.
/// Optional `allowlist` suppresses known-intentional codes (e.g. control regioisomers).
pub fn lint_molecule(mol: &Molecule, allowlist: &[String]) -> LintReport {
    let mut issues: Vec<LintIssue> = Vec::new();
    let allowed: HashSet<String> = allowlist.iter().map(|s| s.to_ascii_uppercase()).collect();
    let push_if_allowed = |issues: &mut Vec<LintIssue>, issue: LintIssue| {
        if !allowed.contains(&issue.code.to_ascii_uppercase()) {
            issues.push(issue);
        }
    };

    // 1. Core chemistry validity (valence, duplicate/self/dangling bonds, spin parity)
    let val = chemistry::validate_chemistry(mol);
    for ci in val.issues {
        push_if_allowed(
            &mut issues,
            LintIssue {
                code: ci.code,
                severity: ci.severity,
                category: "化学价态".into(),
                message: ci.message,
                atoms: ci.atoms,
                bonds: Vec::new(),
                point_2d: None,
                fix_action: None,
            },
        );
    }

    let adj = build_adj(mol);
    let r_atoms = ring_atom_ids(mol);

    // 2. Disconnected fragment check
    let comps = count_disconnected_components(mol, &adj);
    if comps > 1 {
        push_if_allowed(
            &mut issues,
            LintIssue {
                code: "DISCONNECTED_FRAG".into(),
                severity: "warning".into(),
                category: "完整性".into(),
                message: format!("画布包含 {comps} 个不相连片段（若为反应式/单体对请忽略）"),
                atoms: Vec::new(),
                bonds: Vec::new(),
                point_2d: None,
                fix_action: None,
            },
        );
    }

    // 3. 2D Clash Red-Dot check (`dist < 0.50 * median_bond_length`)
    let (med, clashes) = detect_clashes_2d(mol, CLASH_RATIO_THRESHOLD);
    let clash_count = clashes.len();
    for cp in clashes {
        push_if_allowed(
            &mut issues,
            LintIssue {
                code: "CLASH_2D".into(),
                severity: "warning".into(),
                category: "2D 排版重叠".into(),
                message: format!(
                    "原子 #{} 与 #{} 间距过近 ({:.2} < {:.2})",
                    cp.atom_a + 1,
                    cp.atom_b + 1,
                    cp.distance,
                    cp.threshold
                ),
                atoms: vec![cp.atom_a, cp.atom_b],
                bonds: Vec::new(),
                point_2d: Some(cp.midpoint),
                fix_action: Some("declash_aliphatic".into()),
            },
        );
    }

    // 4. OSC structural motif checks on 5- and 6-membered rings
    let rings = find_small_rings(mol);
    let ring_5_hetero: Vec<(Vec<AtomId>, AtomId)> = rings
        .iter()
        .filter_map(|r| {
            let h = is_hetero_5_ring(mol, r)?;
            Some((order_5_ring_from_hetero(mol, r, h), h))
        })
        .collect();
    let rings_6: Vec<&Vec<AtomId>> = rings.iter().filter(|r| is_benzene_6(mol, r)).collect();

    // 4a. Check BDT / BDF cis vs trans fusion (`CIS_BDX`)
    for b6 in &rings_6 {
        let fused: Vec<&(Vec<AtomId>, AtomId)> = ring_5_hetero
            .iter()
            .filter(|(r5, _)| ring_shares_edge(b6, r5).len() == 2)
            .collect();
        if fused.len() == 2 {
            let (r5a, ha) = fused[0];
            let (r5b, hb) = fused[1];
            let za = mol.atom(*ha).map(|a| a.z).unwrap_or(0);
            let zb = mol.atom(*hb).map(|a| a.z).unwrap_or(0);
            if za == zb && matches!(za, 16 | 8 | 34) {
                // Find the 2 fused carbons on each side inside the benzene ring order
                let sh_a = ring_shares_edge(b6, r5a);
                let sh_b = ring_shares_edge(b6, r5b);
                // If both heteroatoms point to the SAME side of the benzene ring centroid axis -> cis!
                let cx: f64 = b6.iter().filter_map(|id| mol.atom(*id).map(|a| a.pos2[0])).sum::<f64>() / 6.0;
                let cy: f64 = b6.iter().filter_map(|id| mol.atom(*id).map(|a| a.pos2[1])).sum::<f64>() / 6.0;
                let (Some(atom_a), Some(atom_b)) = (mol.atom(*ha), mol.atom(*hb)) else {
                    continue;
                };
                let (pa, pb) = (atom_a.pos2, atom_b.pos2);
                let dot = (pa[0] - cx) * (pb[0] - cx) + (pa[1] - cy) * (pb[1] - cy);
                // Also check graph-topological distance between the two heteroatom-adjacent carbons:
                // In trans-BDT, the two fused edges are separated by 2 single-carbon gaps (1,2 and 4,5).
                // The heteroatoms attached to opposite sides have distance from benzene centroid pointing ~180° apart (dot < 0).
                let all_shared_unique: HashSet<AtomId> = sh_a.iter().chain(sh_b.iter()).copied().collect();
                if all_shared_unique.len() == 4 && dot > 0.2 {
                    let mut atoms = vec![*ha, *hb];
                    atoms.extend(b6.iter().copied());
                    push_if_allowed(
                        &mut issues,
                        LintIssue {
                            code: "CIS_BDX".into(),
                            severity: "error".into(),
                            category: "骨架异构".into(),
                            message: "检测到疑似 cis-BDT/BDF 构型（标准 OSC 给体应为 trans-benzo[1,2-b:4,5-b']）".into(),
                            atoms,
                            bonds: Vec::new(),
                            point_2d: Some([0.5 * (pa[0] + pb[0]), 0.5 * (pa[1] + pb[1])]),
                            fix_action: Some("align_conformation_locks".into()),
                        },
                    );
                }
            }
        }
    }

    // 4b. Check `[b]-BDD` vs `[c]-BDD` (`WRONG_B_BDD`)
    for b6 in &rings_6 {
        let carbonyl_count = b6
            .iter()
            .filter(|&&cid| has_carbonyl_on_atom(mol, &adj, cid))
            .count();
        if carbonyl_count == 2 {
            let fused: Vec<&(Vec<AtomId>, AtomId)> = ring_5_hetero
                .iter()
                .filter(|(r5, _)| ring_shares_edge(b6, r5).len() == 2)
                .collect();
            if fused.len() == 2 {
                // In [c]-BDD, the two thiophenes are fused via their beta-beta (3,4) bond, NOT touching S!
                for (r5, h) in fused {
                    let shared = ring_shares_edge(b6, r5);
                    let touches_s = shared
                        .iter()
                        .any(|&sc| adj.get(&sc).map(|n| n.contains(h)).unwrap_or(false));
                    if touches_s {
                        push_if_allowed(
                            &mut issues,
                            LintIssue {
                                code: "WRONG_B_BDD".into(),
                                severity: "error".into(),
                                category: "骨架异构".into(),
                                message: "检测到 [b]-BDD 并环（标准 BDD 应为 [c]-BDD: benzo[1,2-c:4,5-c']）".into(),
                                atoms: shared,
                                bonds: Vec::new(),
                                point_2d: mol.atom(*h).map(|a| a.pos2),
                                fix_action: None,
                            },
                        );
                    }
                }
            }
        }
    }

    // 4c. Check pendant 3-halo thiophene (`PENDANT_3HALO`) & 3-thienyl (`THREE_THIENYL`)
    //     & non-2,5 backbone heteroaryl (`NON25_HETEROARYL`)
    for (ord, h) in &ring_5_hetero {
        if ord.len() != 5 {
            continue;
        }
        // Check if this 5-ring is isolated (not fused to another 5/6 ring)
        let is_fused = rings.iter().any(|other| {
            let oset: HashSet<AtomId> = other.iter().copied().collect();
            let shared = ord.iter().filter(|id| oset.contains(id)).count();
            shared == 2 && !other.is_empty() && !(other.len() == 5 && shared == 5)
        });
        if is_fused {
            continue;
        }
        let ring_set: HashSet<AtomId> = ord.iter().copied().collect();
        // Ordered as [S(0), C2(1), C3(2), C4(3), C5(4)]
        let ext_nbs = |cid: AtomId| -> Vec<AtomId> {
            adj.get(&cid)
                .map(|v| {
                    v.iter()
                        .copied()
                        .filter(|n| !ring_set.contains(n) && mol.atom(*n).map(|a| a.z != 1).unwrap_or(false))
                        .collect()
                })
                .unwrap_or_default()
        };
        let (c2, c3, c4, c5) = (ord[1], ord[2], ord[3], ord[4]);
        let (e2, e3, e4, e5) = (ext_nbs(c2), ext_nbs(c3), ext_nbs(c4), ext_nbs(c5));

        let is_halo = |id: AtomId| mol.atom(id).map(|a| matches!(a.z, 9 | 17 | 35 | 53)).unwrap_or(false);
        let is_ring_link = |id: AtomId| r_atoms.contains(&id);

        // Pendant thiophene attached at C2 (only 1 ring attachment) with halogen at C3 -> PENDANT_3HALO
        let attach_c2 = e2.iter().any(|&n| is_ring_link(n));
        let attach_c5 = e5.iter().any(|&n| is_ring_link(n));
        let attach_c3 = e3.iter().any(|&n| is_ring_link(n));
        let attach_c4 = e4.iter().any(|&n| is_ring_link(n));

        if attach_c2 && !attach_c5 && !attach_c3 && !attach_c4 {
            if let Some(&halo_id) = e3.iter().find(|&&n| is_halo(n)) {
                push_if_allowed(
                    &mut issues,
                    LintIssue {
                        code: "PENDANT_3HALO".into(),
                        severity: "error".into(),
                        category: "取代位点".into(),
                        message: "侧链噻吩卤素位于 3-位（标准 OSC 侧链默认应为 4-卤）".into(),
                        atoms: vec![c3, c4, halo_id],
                        bonds: Vec::new(),
                        point_2d: mol.atom(halo_id).map(|a| a.pos2),
                        fix_action: Some("swap_3halo_to_4halo".into()),
                    },
                );
            }
        } else if attach_c5 && !attach_c2 && !attach_c3 && !attach_c4 {
            if let Some(&halo_id) = e4.iter().find(|&&n| is_halo(n)) {
                push_if_allowed(
                    &mut issues,
                    LintIssue {
                        code: "PENDANT_3HALO".into(),
                        severity: "error".into(),
                        category: "取代位点".into(),
                        message: "侧链噻吩卤素位于 3-位（对称侧为 C4；默认应为 4-卤）".into(),
                        atoms: vec![c4, c3, halo_id],
                        bonds: Vec::new(),
                        point_2d: mol.atom(halo_id).map(|a| a.pos2),
                        fix_action: Some("swap_3halo_to_4halo".into()),
                    },
                );
            }
        }

        // Pendant attached solely at beta carbon (3-thienyl) -> THREE_THIENYL
        if (attach_c3 || attach_c4) && !attach_c2 && !attach_c5 {
            let beta = if attach_c3 { c3 } else { c4 };
            push_if_allowed(
                &mut issues,
                LintIssue {
                    code: "THREE_THIENYL".into(),
                    severity: "warning".into(),
                    category: "取代位点".into(),
                    message: "检测到 3-噻吩基连接（请核验原图是否为 2-噻吩基）".into(),
                    atoms: vec![*h, beta],
                    bonds: Vec::new(),
                    point_2d: mol.atom(beta).map(|a| a.pos2),
                    fix_action: None,
                },
            );
        }

        // Backbone heteroaryl with 2 ring links where at least one is NOT 2,5 -> NON25_HETEROARYL
        let n_ring_links = [attach_c2, attach_c3, attach_c4, attach_c5]
            .iter()
            .filter(|&&x| x)
            .count();
        if n_ring_links >= 2 && (attach_c3 || attach_c4) {
            push_if_allowed(
                &mut issues,
                LintIssue {
                    code: "NON25_HETEROARYL".into(),
                    severity: "error".into(),
                    category: "取代位点".into(),
                    message: "主链五元杂芳环未按 2,5-位连接".into(),
                    atoms: ord.clone(),
                    bonds: Vec::new(),
                    point_2d: mol.atom(*h).map(|a| a.pos2),
                    fix_action: None,
                },
            );
        }
    }

    // 5. Overlong unpaginated molecule hint (>= 16 small rings)
    if rings.len() >= 16 {
        push_if_allowed(
            &mut issues,
            LintIssue {
                code: "LONG_POLYMER_MULTIPAGE".into(),
                severity: "info".into(),
                category: "排版提示".into(),
                message: format!(
                    "检测到 {} 个环：导出 .cdxml 时将自动启用横向多页 (WidthPages) 14.40 pt 加粗排版",
                    rings.len()
                ),
                atoms: Vec::new(),
                bonds: Vec::new(),
                point_2d: None,
                fix_action: None,
            },
        );
    }

    let error_count = issues.iter().filter(|i| i.severity == "error").count();
    let warning_count = issues.iter().filter(|i| i.severity == "warning").count();

    LintReport {
        ok: error_count == 0,
        error_count,
        warning_count,
        clash_count,
        median_bond_len: med,
        ring_atom_count: r_atoms.len(),
        issues,
    }
}

/// Deterministic `AtomId`-safe swap for `PENDANT_3HALO`: moves halogen from the 3-position carbon
/// to the adjacent 4-position carbon without touching any other atom indices.
pub fn fix_pendant_3halo_positions(mol: &mut Molecule) -> usize {
    let report = lint_molecule(mol, &[]);
    let mut fixed = 0usize;
    for issue in report.issues {
        if issue.code == "PENDANT_3HALO" && issue.atoms.len() == 3 {
            let (old_c, new_c, halo_id) = (issue.atoms[0], issue.atoms[1], issue.atoms[2]);
            if let Some(pos) = mol
                .bonds
                .iter()
                .position(|b| (b.a == old_c && b.b == halo_id) || (b.a == halo_id && b.b == old_c))
            {
                let bond_a = mol.bonds[pos].a;
                if bond_a == old_c {
                    mol.bonds[pos].a = new_c;
                } else {
                    mol.bonds[pos].b = new_c;
                }
                // Place halogen near new_c pointing outward from ring center if possible
                if let (Some(nc), Some(oc), Some(hp)) = (
                    mol.atom(new_c).map(|a| a.pos2),
                    mol.atom(old_c).map(|a| a.pos2),
                    mol.atom(halo_id).map(|a| a.pos2),
                ) {
                    let dx = hp[0] - oc[0];
                    let dy = hp[1] - oc[1];
                    if let Some(h) = mol.atom_mut(halo_id) {
                        h.pos2 = [nc[0] + dx, nc[1] + dy];
                    }
                }
                fixed += 1;
            }
        }
    }
    fixed
}
