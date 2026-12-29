//! OPV Batch Literature Ingestion (`osc-papers-daily` -> `opv.molecule.v1` JSONL),
//! Built-in OPV Solvent/Additive 3D Templates (CF, CB, o-XY, CN, DIO),
//! Multi-Component Thin-Film Evaporation Slab Builder (Donor + Acceptor + Guest + Solvent + Vacuum),
//! and CalChem/QC -> `.itp` Charge & RB-Dihedral Refinement Engine.

use crate::io;
use crate::linter;
use crate::model::{Cell, Molecule};
use crate::opv_ecosystem::{
    build_periodic_blend_box_3d, BlendBoxReport, OpvMoleculeV1, OPV_MOLECULE_SCHEMA,
};
use crate::opv_forcefield::{normalize_atomic_charges, OpvQcCouplingsV1};
use crate::ssot_export;
use crate::{CoreError, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SolventSpec {
    pub id: String,
    pub name: String,
    pub resname: String,
    pub formula: String,
    pub boiling_point_c: f64,
    pub liquid_density_g_cm3: f64,
    pub role: String,
}

/// Catalog of standard OPV processing solvents & high-boiling additives.
pub fn list_opv_solvents() -> Vec<SolventSpec> {
    vec![
        SolventSpec {
            id: "cf".into(),
            name: "Chloroform (CF)".into(),
            resname: "CLF".into(),
            formula: "CHCl3".into(),
            boiling_point_c: 61.2,
            liquid_density_g_cm3: 1.49,
            role: "solvent".into(),
        },
        SolventSpec {
            id: "cb".into(),
            name: "Chlorobenzene (CB)".into(),
            resname: "CLB".into(),
            formula: "C6H5Cl".into(),
            boiling_point_c: 131.7,
            liquid_density_g_cm3: 1.11,
            role: "solvent".into(),
        },
        SolventSpec {
            id: "oxy".into(),
            name: "o-Xylene (o-XY)".into(),
            resname: "OXY".into(),
            formula: "C8H10".into(),
            boiling_point_c: 144.4,
            liquid_density_g_cm3: 0.88,
            role: "solvent".into(),
        },
        SolventSpec {
            id: "cn".into(),
            name: "1-Chloronaphthalene (CN)".into(),
            resname: "CLN".into(),
            formula: "C10H7Cl".into(),
            boiling_point_c: 259.3,
            liquid_density_g_cm3: 1.19,
            role: "additive".into(),
        },
        SolventSpec {
            id: "dio".into(),
            name: "1,8-Diiodooctane (DIO)".into(),
            resname: "DIO".into(),
            formula: "C8H16I2".into(),
            boiling_point_c: 332.5,
            liquid_density_g_cm3: 1.84,
            role: "additive".into(),
        },
    ]
}

/// Build a pure-Rust, geometrically valid 3D molecule for an OPV solvent or additive.
pub fn build_opv_solvent_template(id: &str) -> Result<Molecule> {
    match id.trim().to_ascii_lowercase().as_str() {
        "cf" | "chloroform" | "chcl3" => {
            let mut m = Molecule::new("CLF");
            m.has_3d = true;
            m.has_2d = true;
            // Tetrahedral CHCl3 (C-H = 1.09 Å, C-Cl = 1.77 Å)
            let c = m.push_atom(6, [0.0, 0.0, 0.0], [0.0, 0.0]);
            let h = m.push_atom(1, [0.0, 0.0, 1.09], [0.0, 1.09]);
            let s = 1.77 * (8.0_f64 / 9.0).sqrt();
            let z = -1.77 / 3.0;
            let cl1 = m.push_atom(17, [s, 0.0, z], [1.5, -0.6]);
            let cl2 = m.push_atom(17, [-0.5 * s, 0.8660254 * s, z], [-1.5, -0.6]);
            let cl3 = m.push_atom(17, [-0.5 * s, -0.8660254 * s, z], [0.0, -1.5]);
            m.push_bond(c, h, 1, false);
            m.push_bond(c, cl1, 1, false);
            m.push_bond(c, cl2, 1, false);
            m.push_bond(c, cl3, 1, false);
            Ok(m)
        }
        "cb" | "chlorobenzene" | "c6h5cl" => {
            let mut m = Molecule::new("CLB");
            m.has_3d = true;
            m.has_2d = true;
            let r = 1.395_f64;
            let mut ring = Vec::with_capacity(6);
            for k in 0..6 {
                let a = (k as f64) * std::f64::consts::PI / 3.0;
                let p = [r * a.cos(), r * a.sin(), 0.0];
                let id = m.push_atom(6, p, [p[0], p[1]]);
                if let Some(at) = m.atom_mut(id) {
                    at.aromatic = true;
                }
                ring.push(id);
            }
            for k in 0..6 {
                m.push_bond(ring[k], ring[(k + 1) % 6], 4, true);
            }
            let cl = m.push_atom(17, [r + 1.74, 0.0, 0.0], [r + 1.74, 0.0]);
            m.push_bond(ring[0], cl, 1, false);
            for (k, &cid) in ring.iter().enumerate().skip(1) {
                let a = (k as f64) * std::f64::consts::PI / 3.0;
                let rh = r + 1.085;
                let h = m.push_atom(1, [rh * a.cos(), rh * a.sin(), 0.0], [rh * a.cos(), rh * a.sin()]);
                m.push_bond(cid, h, 1, false);
            }
            Ok(m)
        }
        "oxy" | "o-xy" | "o-xylene" | "xylene" => {
            let mut m = Molecule::new("OXY");
            m.has_3d = true;
            m.has_2d = true;
            let r = 1.395_f64;
            let mut ring = Vec::with_capacity(6);
            for k in 0..6 {
                let a = (k as f64) * std::f64::consts::PI / 3.0;
                let p = [r * a.cos(), r * a.sin(), 0.0];
                let id = m.push_atom(6, p, [p[0], p[1]]);
                if let Some(at) = m.atom_mut(id) {
                    at.aromatic = true;
                }
                ring.push(id);
            }
            for k in 0..6 {
                m.push_bond(ring[k], ring[(k + 1) % 6], 4, true);
            }
            // Two ortho-methyl carbons at k=0,1
            for k in [0usize, 1usize] {
                let a = (k as f64) * std::f64::consts::PI / 3.0;
                let rm = r + 1.51;
                let cx = rm * a.cos();
                let cy = rm * a.sin();
                let cm = m.push_atom(6, [cx, cy, 0.0], [cx, cy]);
                m.push_bond(ring[k], cm, 1, false);
                let ux = a.cos();
                let uy = a.sin();
                let h1 = m.push_atom(1, [cx + 0.55 * ux, cy + 0.55 * uy, 0.92], [cx + 0.5, cy + 0.5]);
                let h2 = m.push_atom(1, [cx + 0.55 * ux, cy + 0.55 * uy, -0.92], [cx + 0.5, cy - 0.5]);
                let h3 = m.push_atom(1, [cx + 1.09 * ux, cy + 1.09 * uy, 0.0], [cx + 1.0, cy]);
                m.push_bond(cm, h1, 1, false);
                m.push_bond(cm, h2, 1, false);
                m.push_bond(cm, h3, 1, false);
            }
            for (k, &cid) in ring.iter().enumerate().skip(2) {
                let a = (k as f64) * std::f64::consts::PI / 3.0;
                let rh = r + 1.085;
                let h = m.push_atom(1, [rh * a.cos(), rh * a.sin(), 0.0], [rh * a.cos(), rh * a.sin()]);
                m.push_bond(cid, h, 1, false);
            }
            Ok(m)
        }
        "cn" | "1-chloronaphthalene" | "cln" => {
            let mut m = Molecule::new("CLN");
            m.has_3d = true;
            m.has_2d = true;
            let dx = 1.21_f64;
            let dy = 0.70_f64;
            let coords: [[f64; 2]; 10] = [
                [0.0, dy],
                [dx, 0.0],
                [2.0 * dx, dy],
                [2.0 * dx, 3.0 * dy],
                [dx, 4.0 * dy],
                [0.0, 3.0 * dy],
                [-dx, 4.0 * dy],
                [-2.0 * dx, 3.0 * dy],
                [-2.0 * dx, dy],
                [-dx, 0.0],
            ];
            let mut ids = Vec::with_capacity(10);
            for p in coords {
                let id = m.push_atom(6, [p[0], p[1], 0.0], p);
                if let Some(at) = m.atom_mut(id) {
                    at.aromatic = true;
                }
                ids.push(id);
            }
            for &(u, v) in &[
                (0, 1),
                (1, 2),
                (2, 3),
                (3, 4),
                (4, 5),
                (5, 0),
                (5, 6),
                (6, 7),
                (7, 8),
                (8, 9),
                (9, 0),
            ] {
                m.push_bond(ids[u], ids[v], 4, true);
            }
            let cl = m.push_atom(17, [dx, -1.74, 0.0], [dx, -1.74]);
            m.push_bond(ids[1], cl, 1, false);
            for &(idx, ox, oy) in &[
                (2usize, 0.94, -0.54),
                (3, 0.94, 0.54),
                (4, 0.0, 1.08),
                (6, 0.0, 1.08),
                (7, -0.94, 0.54),
                (8, -0.94, -0.54),
                (9, 0.0, -1.08),
            ] {
                let p = coords[idx];
                let h = m.push_atom(1, [p[0] + ox, p[1] + oy, 0.0], [p[0] + ox, p[1] + oy]);
                m.push_bond(ids[idx], h, 1, false);
            }
            Ok(m)
        }
        "dio" | "1,8-diiodooctane" => {
            let mut m = Molecule::new("DIO");
            m.has_3d = true;
            m.has_2d = true;
            let mut cids = Vec::with_capacity(8);
            for i in 0..8 {
                let x = (i as f64) * 1.26;
                let y = if i % 2 == 0 { 0.0 } else { 0.89 };
                let cid = m.push_atom(6, [x, y, 0.0], [x, y]);
                cids.push(cid);
                if i > 0 {
                    m.push_bond(cids[i - 1], cid, 1, false);
                }
                let hy_dir = if i % 2 == 0 { -0.55 } else { 0.55 };
                let h1 = m.push_atom(1, [x, y + hy_dir, 0.89], [x, y + hy_dir]);
                let h2 = m.push_atom(1, [x, y + hy_dir, -0.89], [x, y + hy_dir]);
                m.push_bond(cid, h1, 1, false);
                m.push_bond(cid, h2, 1, false);
            }
            // Tetrahedral sp3 C-I bond length ~2.14 A along the zigzag alkyl axis
            let i1 = m.push_atom(53, [-1.75, 1.24, 0.0], [-1.75, 1.24]);
            let i2 = m.push_atom(53, [7.0 * 1.26 + 1.75, -0.35, 0.0], [7.0 * 1.26 + 1.75, -0.35]);
            m.push_bond(cids[0], i1, 1, false);
            m.push_bond(cids[7], i2, 1, false);
            Ok(m)
        }
        other => Err(CoreError::InvalidOp(format!(
            "未知 OPV 溶剂/添加剂模板 '{other}'（支持: cf, cb, oxy, cn, dio）"
        ))),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlabBuildReport {
    pub blend_report: BlendBoxReport,
    pub box_a_ang: f64,
    pub box_b_ang: f64,
    pub box_c_ang: f64,
    pub vacuum_gap_ang: f64,
    pub evap_z_nm: f64,
    pub energygrps: Vec<String>,
    pub solvent_id: Option<String>,
    pub solvent_count: usize,
    pub additive_id: Option<String>,
    pub additive_count: usize,
}

/// Build a multi-component OPV thin-film evaporation slab:
/// Donor + optional Acceptor + optional 3rd Component + explicit Solvent (CF/CB/o-XY)
/// + optional Additive (CN/DIO) + top `vacuum_gap_ang` along Z for DynaMol `3dc` evaporation.
#[allow(clippy::too_many_arguments)]
pub fn build_multicomponent_slab_3d(
    donor: &Molecule,
    donor_count: usize,
    acceptor: Option<&Molecule>,
    acceptor_count: usize,
    guest: Option<&Molecule>,
    guest_count: usize,
    solvent_id: Option<&str>,
    solvent_count: usize,
    additive_id: Option<&str>,
    additive_count: usize,
    target_density_g_cm3: f64,
    vacuum_gap_ang: f64,
) -> Result<(Molecule, SlabBuildReport)> {
    let solv_mol = match solvent_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(sid) if solvent_count > 0 => Some((sid.to_string(), build_opv_solvent_template(sid)?)),
        _ => None,
    };
    let add_mol = match additive_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(aid) if additive_count > 0 => Some((aid.to_string(), build_opv_solvent_template(aid)?)),
        _ => None,
    };

    let mut comps: Vec<(&Molecule, &str, usize)> = Vec::new();
    let mut energygrps: Vec<String> = Vec::new();
    if donor_count > 0 {
        comps.push((donor, "donor", donor_count));
        energygrps.push("DONOR".into());
    }
    if let Some(acc) = acceptor {
        if acceptor_count > 0 {
            comps.push((acc, "acceptor", acceptor_count));
            energygrps.push("ACCEPTOR".into());
        }
    }
    if let Some(g) = guest {
        if guest_count > 0 {
            comps.push((g, "guest", guest_count));
            energygrps.push("GUEST".into());
        }
    }
    if let Some((_, ref sm)) = solv_mol {
        comps.push((sm, "solvent", solvent_count));
        energygrps.push("SOLVENT".into());
    }
    if let Some((_, ref am)) = add_mol {
        comps.push((am, "additive", additive_count));
        energygrps.push("ADDITIVE".into());
    }

    let (mut boxed, blend_report) = build_periodic_blend_box_3d(&comps, target_density_g_cm3)?;
    let vac = vacuum_gap_ang.clamp(0.0, 200.0);
    let base_l = blend_report.box_length_ang;
    let c_ang = base_l + vac;
    boxed.cell = Some(Cell {
        a: base_l,
        b: base_l,
        c: c_ang,
        alpha: 90.0,
        beta: 90.0,
        gamma: 90.0,
        space_group: "P1".into(),
    });
    boxed.name = format!("{}_Slab3DC", boxed.name);

    // Evaporation removal plane sits cleanly above the liquid film in the vacuum region
    let evap_z_nm = ((base_l + 0.5 * vac) * 0.1 * 1000.0).round() / 1000.0;
    let report = SlabBuildReport {
        blend_report,
        box_a_ang: (base_l * 1000.0).round() / 1000.0,
        box_b_ang: (base_l * 1000.0).round() / 1000.0,
        box_c_ang: (c_ang * 1000.0).round() / 1000.0,
        vacuum_gap_ang: vac,
        evap_z_nm,
        energygrps,
        solvent_id: solv_mol.map(|(id, _)| id),
        solvent_count: if solvent_id.is_some() { solvent_count } else { 0 },
        additive_id: add_mol.map(|(id, _)| id),
        additive_count: if additive_id.is_some() { additive_count } else { 0 },
    };
    Ok((boxed, report))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItpRefinementReport {
    pub refined_itp: String,
    pub charges_patched: usize,
    pub dihedrals_patched: usize,
    pub net_charge_after: f64,
    pub source_method: String,
    pub charge_model: String,
    pub refined_itp_sha256: String,
}

/// Patch an existing GROMACS `.itp` string with `CalChem` / QC atomic charges (integer-normalized)
/// and fitted 6-term Ryckaert-Bellemans (`funct 3`) dihedral coefficients, returning the refined
/// `.itp` text plus SHA-256 provenance digest.
pub fn apply_qc_refinement_to_itp(
    itp_text: &str,
    couplings: &OpvQcCouplingsV1,
    target_net_charge: i32,
) -> Result<ItpRefinementReport> {
    if itp_text.trim().is_empty() {
        return Err(CoreError::InvalidOp("itp_text 不能为空".into()));
    }

    let norm_charges = if !couplings.atomic_charges.is_empty() {
        Some(normalize_atomic_charges(
            &couplings.atomic_charges,
            target_net_charge,
        ))
    } else {
        None
    };

    let mut dih_map: HashMap<(usize, usize, usize, usize), [f64; 6]> = HashMap::new();
    for fit in &couplings.dihedral_fits {
        dih_map.insert((fit.ai, fit.aj, fit.ak, fit.al), fit.rb_coeffs_kj_mol);
        dih_map.insert((fit.al, fit.ak, fit.aj, fit.ai), fit.rb_coeffs_kj_mol);
    }

    let mut section = String::new();
    let mut atom_idx = 0usize;
    let mut charges_patched = 0usize;
    let mut dihedrals_patched = 0usize;
    let mut net_charge_after = 0.0_f64;
    let mut out = String::with_capacity(itp_text.len() + 512);
    let _ = writeln!(
        out,
        "; Refined by MolForge QC->ITP engine ({} / {})",
        couplings.engine, couplings.method
    );

    for raw_line in itp_text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with('[') && trimmed.contains(']') {
            if let Some(end) = trimmed.find(']') {
                section = trimmed[1..end].trim().to_ascii_lowercase();
            }
            out.push_str(raw_line);
            out.push('\n');
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') {
            out.push_str(raw_line);
            out.push('\n');
            continue;
        }

        let code_part = trimmed.split(';').next().unwrap_or("").trim();
        let cols: Vec<&str> = code_part.split_whitespace().collect();

        if section == "atoms" && cols.len() >= 7 {
            if let Some(ref qv) = norm_charges {
                if atom_idx < qv.len() {
                    let q = qv[atom_idx];
                    net_charge_after += q;
                    let mass_str = cols.get(7).copied().unwrap_or("12.0110");
                    let _ = writeln!(
                        out,
                        "{:>6} {:>6} {:>6} {:>6} {:>6} {:>6} {:10.5} {:>10}",
                        cols[0], cols[1], cols[2], cols[3], cols[4], cols[5], q, mass_str
                    );
                    atom_idx += 1;
                    charges_patched += 1;
                    continue;
                }
            }
            if let Ok(q) = cols[6].parse::<f64>() {
                net_charge_after += q;
            }
            atom_idx += 1;
            out.push_str(raw_line);
            out.push('\n');
            continue;
        }

        if section == "dihedrals" && cols.len() >= 5 {
            if let (Ok(ai), Ok(aj), Ok(ak), Ok(al), Ok(funct)) = (
                cols[0].parse::<usize>(),
                cols[1].parse::<usize>(),
                cols[2].parse::<usize>(),
                cols[3].parse::<usize>(),
                cols[4].parse::<u32>(),
            ) {
                if funct != 4 {
                    if let Some(c) = dih_map.get(&(ai, aj, ak, al)) {
                        let _ = writeln!(
                            out,
                            "{:5} {:5} {:5} {:5}     3  {:9.4} {:9.4} {:9.4} {:9.4} {:9.4} {:9.4} ; QC RB override",
                            ai, aj, ak, al, c[0], c[1], c[2], c[3], c[4], c[5]
                        );
                        dihedrals_patched += 1;
                        continue;
                    }
                }
            }
        }

        out.push_str(raw_line);
        out.push('\n');
    }

    let mut hasher = Sha256::new();
    hasher.update(out.as_bytes());
    let sha = format!("{:x}", hasher.finalize());

    Ok(ItpRefinementReport {
        refined_itp: out,
        charges_patched,
        dihedrals_patched,
        net_charge_after: (net_charge_after * 1e6).round() / 1e6,
        source_method: couplings.method.clone(),
        charge_model: couplings.charge_model.clone(),
        refined_itp_sha256: sha,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchIngestItemStatus {
    pub index: usize,
    pub name: String,
    pub role: String,
    pub doi: String,
    pub ok: bool,
    pub needs_review: bool,
    pub polymer_n1_compliant: bool,
    pub lint_errors: usize,
    pub lint_warnings: usize,
    pub clash_count: usize,
    pub issues: Vec<String>,
    pub ssot_folder: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpvBatchIngestReport {
    pub total_records: usize,
    pub accepted_count: usize,
    pub needs_review_count: usize,
    pub rejected_count: usize,
    pub items: Vec<BatchIngestItemStatus>,
}

/// Batch ingest `opv.molecule.v1` JSON array or newline-delimited JSONL (from `osc-papers-daily`).
/// Runs schema checks, polymer `n=1` `repeat_unit_smiles` guard, chemistry/linter audit on embedded XYZ,
/// and optional single-molecule SSOT folder materialization.
pub fn ingest_opv_batch_jsonl(
    payload_text: &str,
    ssot_out_dir: Option<&Path>,
) -> Result<OpvBatchIngestReport> {
    let trimmed = payload_text.trim();
    if trimmed.is_empty() {
        return Err(CoreError::InvalidOp("批量导入内容为空".into()));
    }

    let entries: Vec<OpvMoleculeV1> = if trimmed.starts_with('[') {
        serde_json::from_str(trimmed)
            .map_err(|e| CoreError::Parse(format!("JSON 数组解析失败: {e}")))?
    } else if trimmed.starts_with('{') && !trimmed.contains('\n') {
        vec![serde_json::from_str(trimmed)
            .map_err(|e| CoreError::Parse(format!("JSON 解析失败: {e}")))?]
    } else {
        let mut out = Vec::new();
        for (ln_idx, line) in trimmed.lines().enumerate() {
            let l = line.trim();
            if l.is_empty() {
                continue;
            }
            let item: OpvMoleculeV1 = serde_json::from_str(l)
                .map_err(|e| CoreError::Parse(format!("第 {} 行 JSONL 解析失败: {e}", ln_idx + 1)))?;
            out.push(item);
        }
        out
    };

    let mut items = Vec::with_capacity(entries.len());
    let mut accepted_count = 0usize;
    let mut needs_review_count = 0usize;
    let mut rejected_count = 0usize;

    for (idx, rec) in entries.iter().enumerate() {
        let mut issues = Vec::new();
        let mut ok = true;
        let mut needs_review = false;

        if rec.schema != OPV_MOLECULE_SCHEMA {
            issues.push(format!("schema 不匹配: '{}' != '{OPV_MOLECULE_SCHEMA}'", rec.schema));
            ok = false;
        }
        if rec.molecule.name.trim().is_empty() {
            issues.push("缺少 molecule.name".into());
            ok = false;
        }
        if rec.molecule.smiles.trim().is_empty() && rec.molecule.geometry_xyz.is_none() {
            issues.push("缺少 smiles 与 geometry_xyz".into());
            ok = false;
        }

        // Polymer n=1 standardization guardrail (`OSC_AI_Lake` v2 rule)
        let is_poly = matches!(
            rec.molecule.polymer_class.as_deref(),
            Some("homopolymer" | "alternating_copolymer" | "random_terpolymer")
        );
        let polymer_n1_compliant = !is_poly
            || rec
                .molecule
                .repeat_unit_smiles
                .as_deref()
                .map(|s| !s.trim().is_empty() && !s.contains('*'))
                .unwrap_or(false);
        if is_poly && !polymer_n1_compliant {
            issues.push("聚合物缺少无星号 (*) 的 n=1 H-capped repeat_unit_smiles".into());
            needs_review = true;
        }
        if rec.source.confidence < 0.80 {
            issues.push(format!("OCSR 置信度偏低 ({:.2} < 0.80)，需人工视觉复核", rec.source.confidence));
            needs_review = true;
        }

        let mut lint_errors = 0usize;
        let mut lint_warnings = 0usize;
        let mut clash_count = 0usize;
        let mut ssot_folder = None;

        if let Some(ref xyz) = rec.molecule.geometry_xyz {
            if xyz.contains('\n') {
                match io::parse_xyz(xyz, &rec.molecule.name) {
                    Ok(mol) => {
                        let lint = linter::lint_molecule(&mol, &[]);
                        lint_errors = lint.error_count;
                        lint_warnings = lint.warning_count;
                        clash_count = lint.clash_count;
                        if lint_errors > 0 {
                            issues.push(format!("Linter 检出 {lint_errors} 项结构错误"));
                            needs_review = true;
                        }
                        if let Some(dir) = ssot_out_dir {
                            if let Ok(exported) = ssot_export::export_ssot_folder(
                                &mol,
                                dir,
                                &rec.molecule.role,
                                &format!("DOI:{}", rec.source.doi),
                                None,
                            ) {
                                ssot_folder = Some(exported.folder);
                            }
                        }
                    }
                    Err(e) => {
                        issues.push(format!("geometry_xyz 解析失败: {e}"));
                        ok = false;
                    }
                }
            }
        }

        if !ok {
            rejected_count += 1;
        } else if needs_review {
            needs_review_count += 1;
        } else {
            accepted_count += 1;
        }

        items.push(BatchIngestItemStatus {
            index: idx,
            name: rec.molecule.name.clone(),
            role: rec.molecule.role.clone(),
            doi: rec.source.doi.clone(),
            ok,
            needs_review,
            polymer_n1_compliant,
            lint_errors,
            lint_warnings,
            clash_count,
            issues,
            ssot_folder,
        });
    }

    Ok(OpvBatchIngestReport {
        total_records: entries.len(),
        accepted_count,
        needs_review_count,
        rejected_count,
        items,
    })
}
