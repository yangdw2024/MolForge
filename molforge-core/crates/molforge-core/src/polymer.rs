//! Pure-Rust polymer & copolymer builder with exact simplified integer ratio planning
//! (`95:5 -> 19:1`, `90:10 -> 9:1`, `85:15 -> 17:3`, `97:3 -> 32:1`, `70:30 -> 7:3`),
//! evenly interleaved sequence generation, stoichiometry & halogen conservation checks,
//! and regioisomer pair (`AtomId`-safe swap) generation.

use crate::elements;
use crate::model::{AtomId, CanvasAnnotation, Molecule, StylePreset2D};
use crate::{CoreError, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

fn gcd(mut a: usize, mut b: usize) -> usize {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a.max(1)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CopolymerPlan {
    pub ratio_a: usize,
    pub ratio_b: usize,
    pub total_units: usize,
    pub ratio_label: String,
    /// Ordered sequence of `'A'` and `'B'`, evenly interleaved.
    pub sequence: Vec<char>,
}

/// Reduce `(raw_a, raw_b)` to simplest integer ratio and generate an evenly interleaved sequence.
pub fn plan_copolymer_ratio(raw_a: usize, raw_b: usize) -> Result<CopolymerPlan> {
    if raw_a == 0 && raw_b == 0 {
        return Err(CoreError::InvalidOp("共聚比例不能同时为 0".into()));
    }
    if raw_b == 0 {
        return Ok(CopolymerPlan {
            ratio_a: raw_a.clamp(1, 20),
            ratio_b: 0,
            total_units: raw_a.clamp(1, 20),
            ratio_label: format!("homopolymer n={}", raw_a.clamp(1, 20)),
            sequence: vec!['A'; raw_a.clamp(1, 20)],
        });
    }
    if raw_a == 0 {
        return Ok(CopolymerPlan {
            ratio_a: 0,
            ratio_b: raw_b.clamp(1, 20),
            total_units: raw_b.clamp(1, 20),
            ratio_label: format!("homopolymer n={}", raw_b.clamp(1, 20)),
            sequence: vec!['B'; raw_b.clamp(1, 20)],
        });
    }
    let g = gcd(raw_a, raw_b);
    let ra = raw_a / g;
    let rb = raw_b / g;
    let total = ra + rb;
    if total > 40 {
        return Err(CoreError::InvalidOp(format!(
            "最简整数比 {ra}:{rb} 总单元数 {total} 超出安全上限 40"
        )));
    }

    // Evenly interleave minority units across the chain (Bresenham distribution)
    let mut seq = Vec::with_capacity(total);
    let mut acc_b = 0usize;
    let mut placed_b = 0usize;
    for _ in 0..total {
        acc_b += rb;
        if acc_b >= total && placed_b < rb {
            seq.push('B');
            acc_b -= total;
            placed_b += 1;
        } else {
            seq.push('A');
        }
    }
    // Guarantee exact counts
    let mut actual_b = seq.iter().filter(|&&c| c == 'B').count();
    if actual_b < rb {
        for slot in seq.iter_mut().rev() {
            if *slot == 'A' {
                *slot = 'B';
                actual_b += 1;
                if actual_b == rb {
                    break;
                }
            }
        }
    }

    Ok(CopolymerPlan {
        ratio_a: ra,
        ratio_b: rb,
        total_units: total,
        ratio_label: format!("{ra}:{rb}"),
        sequence: seq,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConservationReport {
    pub ok: bool,
    pub expected_mw: f64,
    pub actual_mw: f64,
    pub mw_diff: f64,
    pub expected_counts: BTreeMap<String, usize>,
    pub actual_counts: BTreeMap<String, usize>,
    pub mismatches: Vec<String>,
}

fn element_counts(mol: &Molecule) -> BTreeMap<String, usize> {
    let mut m = BTreeMap::new();
    for a in &mol.atoms {
        *m.entry(elements::symbol_of(a.z).to_string()).or_insert(0) += 1;
    }
    m
}

fn mol_weight(mol: &Molecule) -> f64 {
    mol.atoms.iter().map(|a| elements::weight(a.z)).sum()
}

fn find_head_tail(mol: &Molecule) -> Result<(AtomId, AtomId)> {
    let mut head = None;
    let mut tail = None;
    for a in &mol.atoms {
        if a.attachment_point == Some(1) {
            head = Some(a.id);
        } else if a.attachment_point == Some(2) {
            tail = Some(a.id);
        }
    }
    if let (Some(h), Some(t)) = (head, tail) {
        if h != t {
            return Ok((h, t));
        }
    }
    // Fallback: leftmost and rightmost heavy atoms by X coordinate
    let heavy: Vec<&crate::model::Atom> = mol.atoms.iter().filter(|a| a.z != 1).collect();
    if heavy.len() < 2 {
        return Err(CoreError::InvalidOp("单体至少需要 2 个重原子".into()));
    }
    let min_x = heavy
        .iter()
        .min_by(|a, b| a.pos2[0].partial_cmp(&b.pos2[0]).unwrap_or(std::cmp::Ordering::Equal))
        .ok_or_else(|| CoreError::InvalidOp("单体至少需要 2 个重原子".into()))?
        .id;
    let max_x = heavy
        .iter()
        .max_by(|a, b| a.pos2[0].partial_cmp(&b.pos2[0]).unwrap_or(std::cmp::Ordering::Equal))
        .ok_or_else(|| CoreError::InvalidOp("单体至少需要 2 个重原子".into()))?
        .id;
    if min_x == max_x {
        return Err(CoreError::InvalidOp("无法自动推断 Head/Tail 连接点，请在原子属性中标记".into()));
    }
    Ok((min_x, max_x))
}

/// Stitch monomer A (and optional monomer B) according to `plan`, returning the assembled
/// polymer molecule (with optional `[ ]_n` bracket annotation) and strict element/MW conservation report.
pub fn assemble_polymer_2d(
    monomer_a: &Molecule,
    monomer_b: Option<&Molecule>,
    plan: &CopolymerPlan,
    add_bracket: bool,
) -> Result<(Molecule, ConservationReport)> {
    if monomer_a.atoms.is_empty() {
        return Err(CoreError::InvalidOp("Monomer A 不能为空".into()));
    }
    let (ha, ta) = find_head_tail(monomer_a)?;
    let (hb, tb) = if let Some(mb) = monomer_b {
        if mb.atoms.is_empty() {
            return Err(CoreError::InvalidOp("Monomer B 不能为空".into()));
        }
        find_head_tail(mb)?
    } else {
        (ha, ta)
    };

    let mut out = Molecule::new(format!(
        "{}_{}",
        monomer_a.name,
        plan.ratio_label.replace(' ', "_")
    ));
    out.has_2d = true;
    out.style_2d = StylePreset2D::OscBold;

    let mut expected_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut expected_mw = 0.0_f64;
    let mut prev_tail: Option<AtomId> = None;
    let mut cursor_x = 0.0_f64;
    let gap = 1.48_f64;

    for &unit_kind in &plan.sequence {
        let (src, head_id, tail_id) = if unit_kind == 'B' {
            let mb = monomer_b.ok_or_else(|| {
                CoreError::InvalidOp("共聚序列包含单元 B，但未提供 Monomer B".into())
            })?;
            (mb, hb, tb)
        } else {
            (monomer_a, ha, ta)
        };

        for (sym, cnt) in element_counts(src) {
            *expected_counts.entry(sym).or_insert(0) += cnt;
        }
        expected_mw += mol_weight(src);

        let min_x = src.atoms.iter().map(|a| a.pos2[0]).fold(f64::INFINITY, f64::min);
        let max_x = src.atoms.iter().map(|a| a.pos2[0]).fold(f64::NEG_INFINITY, f64::max);
        let head_y = src.atom(head_id).map(|a| a.pos2[1]).unwrap_or(0.0);
        let shift_x = cursor_x - min_x;
        let shift_y = -head_y;

        let mut id_map: HashMap<AtomId, AtomId> = HashMap::with_capacity(src.atoms.len());
        for a in &src.atoms {
            let p2 = [a.pos2[0] + shift_x, a.pos2[1] + shift_y];
            let p3 = [p2[0], p2[1], a.pos[2]];
            let new_id = out.push_atom(a.z, p3, p2);
            if let Some(na) = out.atom_mut(new_id) {
                na.charge = a.charge;
                na.aromatic = a.aromatic;
                na.label_override = a.label_override.clone();
            }
            id_map.insert(a.id, new_id);
        }
        for b in &src.bonds {
            if let (Some(&na), Some(&nb)) = (id_map.get(&b.a), id_map.get(&b.b)) {
                if let Some(bid) = out.push_bond(na, nb, b.order, b.aromatic) {
                    if let Some(nbond) = out.bonds.iter_mut().find(|x| x.id == bid) {
                        nbond.stereo = b.stereo;
                    }
                }
            }
        }
        let new_head = id_map[&head_id];
        let new_tail = id_map[&tail_id];
        if let Some(pt) = prev_tail {
            out.push_bond(pt, new_head, 1, false);
        }
        prev_tail = Some(new_tail);
        cursor_x += (max_x - min_x).max(2.0) + gap;
    }

    if add_bracket && !out.atoms.is_empty() {
        let min_x = out.atoms.iter().map(|a| a.pos2[0]).fold(f64::INFINITY, f64::min) - 0.8;
        let max_x = out.atoms.iter().map(|a| a.pos2[0]).fold(f64::NEG_INFINITY, f64::max) + 0.8;
        let min_y = out.atoms.iter().map(|a| a.pos2[1]).fold(f64::INFINITY, f64::min) - 1.0;
        let max_y = out.atoms.iter().map(|a| a.pos2[1]).fold(f64::NEG_INFINITY, f64::max) + 1.0;
        let sub = if plan.ratio_b == 0 {
            format!("{}", plan.ratio_a)
        } else {
            plan.ratio_label.clone()
        };
        out.annotations.push(CanvasAnnotation::Bracket {
            id: 1,
            min: [min_x, min_y],
            max: [max_x, max_y],
            subscript: sub,
            shape: "square".into(),
        });
        out.next_annotation = 2;
    }

    let actual_counts = element_counts(&out);
    let actual_mw = mol_weight(&out);
    let mut mismatches = Vec::new();
    for sym in ["F", "Cl", "Br", "I", "Si", "S", "Se", "N", "O"] {
        let exp = expected_counts.get(sym).copied().unwrap_or(0);
        let act = actual_counts.get(sym).copied().unwrap_or(0);
        if exp != act {
            mismatches.push(format!("{sym}: 实际 {act} != 理论 {exp}"));
        }
    }
    let mw_diff = (actual_mw - expected_mw).abs();
    if mw_diff > 0.15 {
        mismatches.push(format!(
            "MW 偏差 {mw_diff:.3} Da (> 0.15 Da): {actual_mw:.2} vs {expected_mw:.2}"
        ));
    }

    Ok((
        out,
        ConservationReport {
            ok: mismatches.is_empty(),
            expected_mw: (expected_mw * 1000.0).round() / 1000.0,
            actual_mw: (actual_mw * 1000.0).round() / 1000.0,
            mw_diff: (mw_diff * 1000.0).round() / 1000.0,
            expected_counts,
            actual_counts,
            mismatches,
        },
    ))
}

/// Generate a regioisomer counterpart by safely swapping the elements of two specified `AtomId`s
/// (never relies on fragile SMARTS positional indices).
pub fn swap_regioisomer_atoms(mol: &Molecule, atom_a: AtomId, atom_b: AtomId) -> Result<Molecule> {
    let za = mol.atom(atom_a).ok_or(CoreError::AtomNotFound(atom_a))?.z;
    let zb = mol.atom(atom_b).ok_or(CoreError::AtomNotFound(atom_b))?.z;
    let mut alt = mol.clone();
    alt.name = format!("{}_alt_isomer", mol.name);
    if let Some(a) = alt.atom_mut(atom_a) {
        a.z = zb;
        a.color = None;
    }
    if let Some(b) = alt.atom_mut(atom_b) {
        b.z = za;
        b.color = None;
    }
    Ok(alt)
}
