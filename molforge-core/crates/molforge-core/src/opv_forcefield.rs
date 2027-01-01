//! OPV Quantum-Chemical Force-Field Parameterization & Cross-Repo Coupling Engine:
//! - Contract: `opv.qc_couplings.v1` (RESP/CM5/ESP/ADCH/Mulliken charges, RB dihedral fits,
//!   reorganization energies lambda_h/lambda_e, electronic couplings V_ij, `.fchk` WaveCraft handoff)
//! - Least-squares 6-term Ryckaert-Bellemans dihedral fitter from relaxed QC PES scans
//! - External `.itp` topology parser & validator (Sobtop / Multiwfn / OpenFF / acpype)
//! - Chemical-environment-aware GAFF2 atom typing, `[ pairs ]` (1-4), and `[ dihedrals ]` (funct 3)
//! - Live `CalChem` (`v0.8.0+` / `v0.9.0`) CLI runner via `CALCHEM_BIN` or `PATH` (zero hardcoded paths)
//! - HPC scheduler script (`slurm` / `pbs` / `lsf`) + SHA-256 provenance verifier for `hpc-quantchem-workflow`.

use crate::io;
use crate::model::{Atom, Molecule};
use crate::{CoreError, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const OPV_QC_COUPLINGS_SCHEMA: &str = "opv.qc_couplings.v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DihedralTorsionFit {
    /// 1-based atom indices within the target moleculetype.
    pub ai: usize,
    pub aj: usize,
    pub ak: usize,
    pub al: usize,
    /// Ryckaert-Bellemans coefficients [C0, C1, C2, C3, C4, C5] in kJ/mol.
    pub rb_coeffs_kj_mol: [f64; 6],
    #[serde(default)]
    pub rmse_kj_mol: Option<f64>,
    #[serde(default = "default_dihedral_source")]
    pub source: String,
}

fn default_dihedral_source() -> String {
    "qc_pes_rb_fit".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpvQcCouplingsV1 {
    #[serde(default = "default_couplings_schema")]
    pub schema: String,
    #[serde(default)]
    pub molecule_name: String,
    #[serde(default = "default_qc_engine")]
    pub engine: String,
    #[serde(default)]
    pub engine_version: String,
    #[serde(default = "default_qc_method")]
    pub method: String,
    #[serde(default = "default_charge_model")]
    pub charge_model: String,
    #[serde(default)]
    pub atomic_charges: Vec<f64>,
    #[serde(default)]
    pub dihedral_fits: Vec<DihedralTorsionFit>,
    #[serde(default)]
    pub total_energy_hartree: Option<f64>,
    #[serde(default)]
    pub homo_ev: Option<f64>,
    #[serde(default)]
    pub lumo_ev: Option<f64>,
    #[serde(default)]
    pub gap_ev: Option<f64>,
    #[serde(default)]
    pub dipole_debye: Option<f64>,
    #[serde(default)]
    pub lambda_hole_ev: Option<f64>,
    #[serde(default)]
    pub lambda_electron_ev: Option<f64>,
    #[serde(default)]
    pub v_hole_mev: Option<f64>,
    #[serde(default)]
    pub v_electron_mev: Option<f64>,
    #[serde(default)]
    pub fchk_path: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

fn default_couplings_schema() -> String {
    OPV_QC_COUPLINGS_SCHEMA.to_string()
}
fn default_qc_engine() -> String {
    "CalChem".to_string()
}
fn default_qc_method() -> String {
    "B3LYP/def2-SVP".to_string()
}
fn default_charge_model() -> String {
    "cm5".to_string()
}

impl Default for OpvQcCouplingsV1 {
    fn default() -> Self {
        Self {
            schema: OPV_QC_COUPLINGS_SCHEMA.to_string(),
            molecule_name: String::new(),
            engine: default_qc_engine(),
            engine_version: String::new(),
            method: default_qc_method(),
            charge_model: default_charge_model(),
            atomic_charges: Vec::new(),
            dihedral_fits: Vec::new(),
            total_energy_hartree: None,
            homo_ev: None,
            lumo_ev: None,
            gap_ev: None,
            dipole_debye: None,
            lambda_hole_ev: None,
            lambda_electron_ev: None,
            v_hole_mev: None,
            v_electron_mev: None,
            fchk_path: None,
            notes: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalItpSummary {
    pub valid: bool,
    pub moleculetype_name: String,
    pub atomtypes_count: usize,
    pub atom_count: usize,
    pub net_charge: f64,
    pub bonds_count: usize,
    pub angles_count: usize,
    pub dihedrals_count: usize,
    pub pairs_count: usize,
    pub source_hint: String,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalchemCliRequest {
    #[serde(default = "default_xc")]
    pub xc: String,
    #[serde(default = "default_basis")]
    pub basis: String,
    #[serde(default)]
    pub charge: i32,
    #[serde(default = "default_mult")]
    pub multiplicity: usize,
    #[serde(default)]
    pub gpu: bool,
    #[serde(default)]
    pub write_fchk: bool,
    #[serde(default)]
    pub frag_split: Option<usize>,
}

fn default_xc() -> String {
    "b3lyp".to_string()
}
fn default_basis() -> String {
    "sto-3g".to_string()
}
fn default_mult() -> usize {
    1
}

impl Default for CalchemCliRequest {
    fn default() -> Self {
        Self {
            xc: default_xc(),
            basis: default_basis(),
            charge: 0,
            multiplicity: 1,
            gpu: false,
            write_fchk: true,
            frag_split: None,
        }
    }
}

/// Normalize a vector of partial charges so their sum equals `target_net_charge` exactly.
pub fn normalize_atomic_charges(raw: &[f64], target_net_charge: i32) -> Vec<f64> {
    if raw.is_empty() {
        return Vec::new();
    }
    let sum: f64 = raw.iter().copied().sum();
    let corr = (target_net_charge as f64 - sum) / (raw.len() as f64);
    raw.iter().map(|&q| q + corr).collect()
}

/// Fit 6-term Ryckaert-Bellemans dihedral coefficients `[C0..C5]` (kJ/mol) from relaxed PES points
/// `(angle_deg, energy)` via regularized least-squares normal equations:
///   V(phi) = sum_{n=0}^{5} C_n * cos^n(psi),  psi = phi - 180 deg.
pub fn fit_rb_dihedral_from_pes(
    points: &[(f64, f64)],
    energies_in_kcal: bool,
) -> Result<([f64; 6], f64)> {
    if points.len() < 4 {
        return Err(CoreError::InvalidOp(
            "RB 二面角势能面拟合至少需要 4 个扫描点 (angle_deg, energy)".into(),
        ));
    }
    let scale = if energies_in_kcal { 4.184 } else { 1.0 };
    let min_e = points
        .iter()
        .map(|&(_, e)| e)
        .fold(f64::INFINITY, f64::min);
    if !min_e.is_finite() {
        return Err(CoreError::InvalidOp("二面角扫描能量包含非法浮点值".into()));
    }

    let mut ata = [[0.0_f64; 6]; 6];
    let mut atb = [0.0_f64; 6];
    for &(deg, raw_e) in points {
        let psi = (deg - 180.0).to_radians();
        let c = psi.cos();
        let basis = [1.0, c, c * c, c.powi(3), c.powi(4), c.powi(5)];
        let y = (raw_e - min_e) * scale;
        for i in 0..6 {
            atb[i] += basis[i] * y;
            for j in 0..6 {
                ata[i][j] += basis[i] * basis[j];
            }
        }
    }
    // Mild Tikhonov regularization guarantees invertibility even for 4-5 points or symmetric scans.
    for (i, row) in ata.iter_mut().enumerate() {
        row[i] += 1e-8;
    }

    let coeffs = solve_linear_6x6(ata, atb)?;
    let mut sq_err = 0.0;
    for &(deg, raw_e) in points {
        let psi = (deg - 180.0).to_radians();
        let c = psi.cos();
        let pred = coeffs[0]
            + coeffs[1] * c
            + coeffs[2] * c.powi(2)
            + coeffs[3] * c.powi(3)
            + coeffs[4] * c.powi(4)
            + coeffs[5] * c.powi(5);
        let y = (raw_e - min_e) * scale;
        sq_err += (pred - y).powi(2);
    }
    let rmse = (sq_err / points.len() as f64).sqrt();
    Ok((coeffs, rmse))
}

fn solve_linear_6x6(mut a: [[f64; 6]; 6], mut b: [f64; 6]) -> Result<[f64; 6]> {
    for col in 0..6 {
        let mut pivot = col;
        let mut max_val = a[col][col].abs();
        for (r, row) in a.iter().enumerate().skip(col + 1) {
            if row[col].abs() > max_val {
                max_val = row[col].abs();
                pivot = r;
            }
        }
        if max_val < 1e-14 {
            return Err(CoreError::InvalidOp(
                "二面角扫描点共线/退化，无法求解 RB 系数矩阵".into(),
            ));
        }
        if pivot != col {
            a.swap(col, pivot);
            b.swap(col, pivot);
        }
        let diag = a[col][col];
        let pivot_row = a[col];
        for r in (col + 1)..6 {
            let factor = a[r][col] / diag;
            a[r][col] = 0.0;
            for (cell, &p_val) in a[r][(col + 1)..6].iter_mut().zip(&pivot_row[(col + 1)..6]) {
                *cell -= factor * p_val;
            }
            b[r] -= factor * b[col];
        }
    }
    let mut x = [0.0_f64; 6];
    for i in (0..6).rev() {
        let mut sum = b[i];
        for k in (i + 1)..6 {
            sum -= a[i][k] * x[k];
        }
        x[i] = sum / a[i][i];
    }
    Ok(x)
}

/// Parse and validate an external GROMACS `.itp` topology (from Sobtop / Multiwfn / OpenFF / acpype).
pub fn parse_external_itp(itp_text: &str) -> Result<ExternalItpSummary> {
    let mut section = String::new();
    let mut moleculetype_name = String::new();
    let mut atomtypes_count = 0usize;
    let mut atom_count = 0usize;
    let mut net_charge = 0.0_f64;
    let mut bonds_count = 0usize;
    let mut angles_count = 0usize;
    let mut dihedrals_count = 0usize;
    let mut pairs_count = 0usize;
    let mut warnings = Vec::new();
    let mut source_hint = "external_itp".to_string();

    for raw_line in itp_text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with(';') {
            let low = trimmed.to_ascii_lowercase();
            if low.contains("sobtop") {
                source_hint = "Sobtop".to_string();
            } else if low.contains("multiwfn") {
                source_hint = "Multiwfn".to_string();
            } else if low.contains("openff") {
                source_hint = "OpenFF".to_string();
            } else if low.contains("acpype") || low.contains("antechamber") {
                source_hint = "AmberTools/acpype".to_string();
            }
            continue;
        }
        if trimmed.starts_with("#include") {
            let include_target = trimmed
                .strip_prefix("#include")
                .map(str::trim)
                .unwrap_or("");
            let include_path = include_target.trim_matches(|c| matches!(c, '"' | '<' | '>'));
            let has_windows_drive = include_path.as_bytes().get(1) == Some(&b':');
            if include_path.starts_with('/')
                || include_path.starts_with('\\')
                || has_windows_drive
                || include_path.contains("..")
            {
                return Err(CoreError::InvalidOp(
                    "外部 .itp 包含禁止的绝对路径或越权 #include，请改为相对路径".into(),
                ));
            }
            continue;
        }
        let code = trimmed.split(';').next().unwrap_or("").trim();
        if code.is_empty() {
            continue;
        }
        if code.starts_with('[') && code.ends_with(']') {
            section = code[1..code.len() - 1].trim().to_ascii_lowercase();
            continue;
        }
        let cols: Vec<&str> = code.split_whitespace().collect();
        match section.as_str() {
            "atomtypes" => {
                if cols.len() >= 6 {
                    atomtypes_count += 1;
                }
            }
            "moleculetype" => {
                if moleculetype_name.is_empty() && !cols.is_empty() {
                    moleculetype_name = cols[0].to_string();
                }
            }
            "atoms" => {
                if cols.len() >= 7 {
                    atom_count += 1;
                    if let Ok(q) = cols[6].parse::<f64>() {
                        net_charge += q;
                    }
                }
            }
            "bonds" => {
                if cols.len() >= 3 {
                    bonds_count += 1;
                }
            }
            "angles" => {
                if cols.len() >= 4 {
                    angles_count += 1;
                }
            }
            "dihedrals" => {
                if cols.len() >= 5 {
                    dihedrals_count += 1;
                }
            }
            "pairs" if cols.len() >= 3 => {
                pairs_count += 1;
            }
            _ => {}
        }
    }

    if moleculetype_name.is_empty() || atom_count == 0 {
        return Err(CoreError::Parse(
            "外部 .itp 缺少有效的 [ moleculetype ] 或 [ atoms ] 段落".into(),
        ));
    }
    if (net_charge - net_charge.round()).abs() > 0.01 {
        warnings.push(format!(
            "净电荷 {:.4} 偏离整数超过 0.01 e，建议先执行电荷归一化",
            net_charge
        ));
    }
    if dihedrals_count == 0 {
        warnings.push("外部 .itp 未包含 [ dihedrals ] 段落".to_string());
    }

    Ok(ExternalItpSummary {
        valid: true,
        moleculetype_name,
        atomtypes_count,
        atom_count,
        net_charge,
        bonds_count,
        angles_count,
        dihedrals_count,
        pairs_count,
        source_hint,
        warnings,
    })
}

/// Chemical-environment-aware GAFF2 atom typing (sigma in nm, epsilon in kJ/mol).
pub fn gaff2_env_type(
    atom: &Atom,
    nbr_elems_and_orders: &[(u8, u8, bool)],
) -> (&'static str, f64, f64) {
    gaff2_env_type_with_ring(atom, nbr_elems_and_orders, false, false, false, false)
}

/// Extended GAFF2 atom typing incorporating 5-/6-membered ring perception and sp2 neighbor context
/// (matching AmberTools `gaff2.dat` / Sobtop GAFF2 LJ sigma/epsilon in nm and kJ/mol).
pub fn gaff2_env_type_with_ring(
    atom: &Atom,
    nbr_elems_and_orders: &[(u8, u8, bool)],
    in_ring5: bool,
    in_ring6: bool,
    nbr_is_sp2_carbon: bool,
    nbr_has_hetero: bool,
) -> (&'static str, f64, f64) {
    let has_double_o = nbr_elems_and_orders
        .iter()
        .any(|&(z, order, _)| z == 8 && order >= 2);
    let has_triple_n = nbr_elems_and_orders
        .iter()
        .any(|&(z, order, _)| z == 7 && order >= 3);
    let has_arom_nbr = nbr_elems_and_orders.iter().any(|&(_, _, arom)| arom);
    let has_double_or_arom =
        atom.aromatic || nbr_elems_and_orders.iter().any(|&(_, order, arom)| order >= 2 || arom);

    let deg = nbr_elems_and_orders.len();

    match atom.z {
        1 => {
            if has_arom_nbr || nbr_is_sp2_carbon {
                if nbr_has_hetero {
                    ("h4", 0.25364, 0.06736)
                } else {
                    ("ha", 0.26255, 0.06736)
                }
            } else {
                ("hc", 0.26002, 0.08703)
            }
        }
        6 => {
            if has_triple_n || (deg == 2 && nbr_elems_and_orders.iter().any(|&(z, _, _)| z == 7)) {
                ("c1", 0.34790, 0.66777)
            } else if has_double_o
                || (deg == 3 && nbr_elems_and_orders.iter().any(|&(z, _, _)| z == 8))
            {
                ("c", 0.33152, 0.41338)
            } else if in_ring5 && !in_ring6 && (atom.aromatic || has_double_or_arom || deg == 3) {
                ("cc", 0.33152, 0.41338)
            } else if atom.aromatic || has_double_or_arom || deg == 3 {
                ("ca", 0.33152, 0.41338)
            } else {
                ("c3", 0.33977, 0.45104)
            }
        }
        7 => {
            if nbr_elems_and_orders.iter().any(|&(_, order, _)| order >= 3) || deg == 1 {
                ("n1", 0.32735, 0.45940)
            } else if in_ring5 && (atom.aromatic || has_double_or_arom || deg == 2) {
                ("nc", 0.33842, 0.39371)
            } else if atom.aromatic || has_double_or_arom || deg == 2 {
                ("nb", 0.33842, 0.39371)
            } else {
                ("n3", 0.32500, 0.71128)
            }
        }
        8 => {
            if nbr_elems_and_orders.iter().any(|&(_, order, _)| order >= 2) || deg == 1 {
                ("o", 0.30481, 0.61212)
            } else {
                ("os", 0.30000, 0.71128)
            }
        }
        9 => ("f", 0.30342, 0.34811),
        14 => ("si", 0.38264, 1.25520),
        16 => ("ss", 0.35324, 1.18156),
        17 => ("cl", 0.34709, 1.10876),
        34 => ("se", 0.37800, 1.21750),
        35 => ("br", 0.35455, 1.33888),
        53 => ("i", 0.38309, 1.67360),
        _ => ("cx", 0.34000, 0.45000),
    }
}

/// Lookup AmberTools GAFF2 (`gaff2.dat`) harmonic bond parameters `(b0_nm, kb_kj_mol_nm2)` for OPV
/// conjugated, 5-/6-membered heterocyclic, carbonyl, cyano, halogen, and aliphatic bonds.
pub fn gaff2_bond_params(
    t1: &str,
    t2: &str,
    order: u8,
    aromatic: bool,
    fallback_b0_nm: f64,
) -> (f64, f64) {
    let (a, b) = if t1 <= t2 { (t1, t2) } else { (t2, t1) };
    match (a, b) {
        ("ca", "ca") => (0.13986, 296_436.4),
        ("cc", "cc") | ("cd", "cd") | ("cc", "cd") => (0.14274, 269_466.3),
        ("ca", "cc") | ("ca", "cd") => (0.14080, 285_000.0),
        ("ca", "ha") => (0.10860, 301_825.4),
        ("cc", "ha") | ("cd", "ha") => (0.10838, 304_695.6),
        ("ca", "h4") | ("cc", "h4") | ("cd", "h4") => (0.10809, 308_544.9),
        ("ca", "ss") | ("cc", "ss") | ("cd", "ss") => (0.17538, 193_853.1),
        ("ca", "nb") | ("ca", "nc") | ("ca", "na") | ("cc", "nb") | ("cc", "nc") => {
            (0.13852, 276_135.6)
        }
        ("c", "o") => (0.12190, 494_214.1),
        ("c", "ca") | ("c", "cc") | ("c", "cd") => (0.14687, 235_793.5),
        ("c", "c3") => (0.15270, 196_522.5),
        ("ca", "c3") | ("cc", "c3") => (0.15130, 215_000.0),
        ("c1", "n1") => (0.11643, 622_604.3),
        ("c1", "ca") | ("c1", "cc") | ("c1", "cd") => (0.14318, 265_608.7),
        ("ca", "f") | ("cc", "f") => (0.13502, 280_696.2),
        ("ca", "cl") | ("cc", "cl") => (0.17390, 217_568.0),
        ("ca", "br") | ("cc", "br") => (0.18950, 190_790.4),
        ("ca", "os") | ("c", "os") => (0.13700, 265_000.0),
        ("c3", "os") => (0.14320, 230_000.0),
        ("c3", "c3") => (0.15350, 253_634.1),
        ("c3", "hc") => (0.10962, 288_905.2),
        ("c3", "ss") => (0.18200, 194_974.4),
        ("c3", "i") => (0.21440, 165_000.0),
        ("nb", "ss") | ("nc", "ss") => (0.16701, 267_273.9),
        _ => {
            let kb = if order >= 3 {
                620_000.0
            } else if order == 2 || aromatic {
                295_000.0
            } else {
                260_000.0
            };
            (fallback_b0_nm.clamp(0.095, 0.240), kb)
        }
    }
}

/// Lookup AmberTools GAFF2 (`gaff2.dat`) harmonic angle parameters `(theta0_deg, ktheta_kj_mol_rad2)`
/// for OPV 6-membered rings, 5-membered heterocycles (thiophene/benzothiadiazole), carbonyls, nitriles,
/// and alkyl side chains.
pub fn gaff2_angle_params(t1: &str, tc: &str, t3: &str, fallback_theta_deg: f64) -> (f64, f64) {
    let (a, c) = if t1 <= t3 { (t1, t3) } else { (t3, t1) };
    match (a, tc, c) {
        // 6-membered aromatic rings & substituents
        ("ca", "ca", "ca") => (120.02, 532.79),
        ("ca", "ca", "ha") | ("ca", "ca", "h4") => (119.88, 375.72),
        ("ca", "ca", "f") | ("ca", "ca", "cl") => (118.96, 674.04),
        ("ca", "ca", "c1") | ("cc", "cc", "c1") => (120.25, 525.93),
        ("ca", "ca", "c") | ("ca", "ca", "c3") => (120.00, 520.00),
        ("ca", "ca", "nc") | ("ca", "ca", "nb") => (121.87, 564.00),
        // 5-membered heterocycles (thiophene / BDT / benzothiadiazole)
        ("cc", "cc", "cc") | ("cc", "cc", "cd") | ("cd", "cc", "cd") => (120.86, 520.24),
        ("cc", "cc", "ha") | ("cd", "cc", "ha") => (119.71, 369.87),
        ("cc", "cc", "h4") | ("cd", "cc", "h4") => (126.88, 359.41),
        ("h4", "cc", "ss") | ("ha", "cc", "ss") | ("h4", "ca", "ss") => (120.15, 352.38),
        ("ca", "ca", "ss") | ("cc", "cc", "ss") | ("cd", "cc", "ss") => (121.34, 529.95),
        ("c", "cc", "cc") | ("c", "cd", "cc") => (121.43, 511.45),
        ("c", "cc", "ss") | ("c", "ca", "ss") => (121.22, 526.26),
        ("ca", "ss", "ca") | ("cc", "ss", "cc") | ("ca", "ss", "cc") => (90.36, 854.71),
        ("nb", "ss", "nb") | ("nc", "ss", "nc") => (98.16, 970.35),
        ("ca", "nb", "ca") | ("ca", "nb", "ss") | ("ca", "nc", "ss") | ("ca", "nc", "ca") => {
            (106.53, 730.44)
        }
        // Carbonyl & nitrile groups
        ("c3", "c", "o") => (122.90, 639.73),
        ("ca", "c", "o") | ("cc", "c", "o") | ("cd", "c", "o") => (124.06, 655.72),
        ("c3", "c", "ca") | ("c3", "c", "cc") | ("ca", "c", "ca") | ("cc", "c", "cc") => {
            (118.11, 501.16)
        }
        ("ca", "c1", "n1") | ("cc", "c1", "n1") => (179.52, 487.85),
        // Ethers & aliphatic chains
        ("c3", "os", "ca") | ("c3", "os", "c3") => (114.50, 520.00),
        ("c", "c3", "hc") => (108.95, 365.10),
        ("c3", "c3", "c3") => (110.63, 528.86),
        ("c3", "c3", "hc") => (110.05, 388.28),
        ("c3", "c3", "i") => (111.20, 490.00),
        ("hc", "c3", "i") => (108.50, 355.00),
        ("hc", "c3", "hc") => (107.73, 299.57),
        _ => (fallback_theta_deg, 460.00),
    }
}

/// Emit GROMACS `[ dihedrals ]` improper out-of-plane planarity constraints (funct 4, GAFF2)
/// for 3-coordinate sp2 centers (`ca`, `cc`, `cd`, `c`, `na`, `nc`) so conjugated OPV rings
/// (BDT, BDD, Y6 fused core, carbonyl/cyano substituents) remain planar during NPT annealing.
pub fn write_improper_dihedrals_section(
    itp: &mut String,
    slice: &[Atom],
    atom_types: &[&str],
    bonds_local: &[(usize, usize, u8, bool)],
) -> usize {
    let n = slice.len();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(u, v, _, _) in bonds_local {
        if u < n && v < n {
            adj[u].push(v);
            adj[v].push(u);
        }
    }
    for nbrs in &mut adj {
        nbrs.sort_unstable();
        nbrs.dedup();
    }

    let mut impropers: Vec<(usize, usize, usize, usize, f64, &'static str)> = Vec::new();
    for (center, nbrs) in adj.iter().enumerate() {
        if nbrs.len() != 3 {
            continue;
        }
        let ct = atom_types.get(center).copied().unwrap_or("");
        let (k_imp, tag) = match ct {
            "c" => (43.9320, "gaff2_imp_carbonyl_sp2"),
            "ca" | "cc" | "cd" => (4.6024, "gaff2_imp_arom_sp2"),
            "na" | "nc" | "ne" => (2.0920, "gaff2_imp_hetero_sp2"),
            _ => continue,
        };
        let n0 = nbrs[0] + 1;
        let n1 = nbrs[1] + 1;
        let c1 = center + 1;
        let n2 = nbrs[2] + 1;
        // GROMACS/GAFF2 periodic improper convention: central atom in slot 3 (i-j-center-l)
        impropers.push((n0, n1, c1, n2, k_imp, tag));
    }

    if !impropers.is_empty() {
        itp.push_str(
            "\n[ dihedrals ] ; impropers (GAFF2 sp2 planarity)\n;  ai    aj    ak    al funct   phase(deg)      kd(kJ/mol)   pn\n",
        );
        for &(ai, aj, ak, al, kd, tag) in &impropers {
            let _ = writeln!(
                itp,
                "{:5} {:5} {:5} {:5}     4      180.00      {:9.4}    2 ; {tag}",
                ai, aj, ak, al, kd
            );
        }
    }
    impropers.len()
}

/// Emit `[ pairs ]` (1-4 nonbonded pairs) and `[ dihedrals ]` (funct 3 Ryckaert-Bellemans),
/// overriding matched quartets with QC-fitted `dihedral_fits` when supplied.
pub fn write_pairs_and_dihedrals_section(
    itp: &mut String,
    slice: &[Atom],
    bonds_local: &[(usize, usize, u8, bool)],
    dihedral_fits: &[DihedralTorsionFit],
) -> (usize, usize) {
    let n = slice.len();
    let mut adj: Vec<Vec<(usize, u8, bool)>> = vec![Vec::new(); n];
    let mut bonded_set: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut angle_13_set: BTreeSet<(usize, usize)> = BTreeSet::new();

    for &(u, v, order, arom) in bonds_local {
        if u < n && v < n {
            adj[u].push((v, order, arom));
            adj[v].push((u, order, arom));
            bonded_set.insert((u.min(v), u.max(v)));
        }
    }
    for nbrs in &adj {
        for i in 0..nbrs.len() {
            for j in (i + 1)..nbrs.len() {
                let a = nbrs[i].0;
                let b = nbrs[j].0;
                angle_13_set.insert((a.min(b), a.max(b)));
            }
        }
    }

    // Map user/QC-supplied dihedral fits by canonical 1-based quartet key
    let mut fit_map: HashMap<(usize, usize, usize, usize), &DihedralTorsionFit> = HashMap::new();
    for fit in dihedral_fits {
        fit_map.insert((fit.ai, fit.aj, fit.ak, fit.al), fit);
        fit_map.insert((fit.al, fit.ak, fit.aj, fit.ai), fit);
    }

    type DihedralKey = (usize, usize, usize, usize);
    type DihedralVal = ([f64; 6], &'static str);
    let mut pairs_14: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut dihedrals: BTreeMap<DihedralKey, DihedralVal> = BTreeMap::new();

    for &(j, k, order_jk, arom_jk) in bonds_local {
        if j >= n || k >= n {
            continue;
        }
        let is_conjugated_jk = arom_jk || order_jk >= 2 || (slice[j].aromatic && slice[k].aromatic);
        let is_inter_ring_single = !arom_jk && order_jk == 1 && slice[j].aromatic && slice[k].aromatic;

        for &(i, _, _) in &adj[j] {
            if i == k {
                continue;
            }
            for &(l, _, _) in &adj[k] {
                if l == j || l == i {
                    continue;
                }
                let p_key = (i.min(l), i.max(l));
                if !bonded_set.contains(&p_key) && !angle_13_set.contains(&p_key) {
                    pairs_14.insert(p_key);
                }
                let (ai, aj, ak, al) = if (i, j, k, l) <= (l, k, j, i) {
                    (i + 1, j + 1, k + 1, l + 1)
                } else {
                    (l + 1, k + 1, j + 1, i + 1)
                };
                if let Some(fit) = fit_map.get(&(ai, aj, ak, al)) {
                    dihedrals.insert((ai, aj, ak, al), (fit.rb_coeffs_kj_mol, "qc_pes_rb_fit"));
                } else {
                    dihedrals.entry((ai, aj, ak, al)).or_insert_with(|| {
                        // GAFF2/OPV physically calibrated RB defaults (kJ/mol):
                        // - Aromatic/double bond ring torsion: planar barrier (~15.1 kJ/mol -> C0=15.167, C2=-15.167)
                        // - Inter-ring conjugated single bond (D-A / thiophene-thiophene): moderate planarizing barrier
                        // - Aliphatic sp3-sp3 chain: standard 3-fold staggered barrier
                        if arom_jk || order_jk >= 2 {
                            ([15.167, 0.0, -15.167, 0.0, 0.0, 0.0], "gaff2_arom_planar")
                        } else if is_inter_ring_single || is_conjugated_jk {
                            ([7.531, 0.0, -7.531, 0.0, 0.0, 0.0], "gaff2_conj_interring")
                        } else {
                            ([0.6508, 1.9525, 0.0, -2.6033, 0.0, 0.0], "gaff2_aliphatic_sp3")
                        }
                    });
                }
            }
        }
    }

    if !pairs_14.is_empty() {
        itp.push_str("\n[ pairs ]\n;  ai    aj funct\n");
        for &(u, v) in &pairs_14 {
            let _ = writeln!(itp, "{:5} {:5}     1", u + 1, v + 1);
        }
    }

    if !dihedrals.is_empty() {
        itp.push_str(
            "\n[ dihedrals ]\n;  ai    aj    ak    al funct       C0        C1        C2        C3        C4        C5\n",
        );
        for (&(ai, aj, ak, al), &(c, tag)) in &dihedrals {
            let _ = writeln!(
                itp,
                "{:5} {:5} {:5} {:5}     3 {:9.4} {:9.4} {:9.4} {:9.4} {:9.4} {:9.4} ; {tag}",
                ai, aj, ak, al, c[0], c[1], c[2], c[3], c[4], c[5]
            );
        }
    }

    (pairs_14.len(), dihedrals.len())
}

/// Locate a `CalChem` CLI binary (`v0.8.0+` / `v0.9.0`) via `CALCHEM_BIN` env var or `PATH`.
/// Strictly zero hardcoded drive paths (Red Line 2).
pub fn find_calchem_cli_binary() -> Option<PathBuf> {
    if let Ok(raw) = std::env::var("CALCHEM_BIN") {
        let p = PathBuf::from(raw.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    let candidates = if cfg!(windows) {
        ["calchem_cli.exe", "calchem.exe"]
    } else {
        ["calchem_cli", "calchem"]
    };
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in &candidates {
                let cand = dir.join(name);
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }
    None
}

/// Execute live `CalChem` CLI (`--task energy` or `--task coupling`) on the current molecule
/// and produce an `opv.qc_couplings.v1` JSON artifact (plus optional `.fchk` for WaveCraft).
pub fn run_calchem_cli_couplings(
    mol: &Molecule,
    out_dir: &Path,
    req: &CalchemCliRequest,
) -> Result<OpvQcCouplingsV1> {
    if mol.atoms.is_empty() {
        return Err(CoreError::InvalidOp("当前分子为空，无法执行 CalChem 参数化".into()));
    }
    let bin = find_calchem_cli_binary().ok_or_else(|| {
        CoreError::External(
            "未在 PATH 或 CALCHEM_BIN 环境变量中检测到 calchem_cli/calchem 可执行文件".into(),
        )
    })?;
    std::fs::create_dir_all(out_dir)?;

    let xyz_path = out_dir.join("calchem_input.xyz");
    std::fs::write(&xyz_path, io::write_xyz(mol))?;
    let fchk_path = out_dir.join("calchem_wavefunction.fchk");

    let mut cmd = Command::new(&bin);
    if let Some(split) = req.frag_split {
        cmd.args(["--task", "coupling", "--frag-split", &split.to_string()]);
    } else {
        cmd.args(["--task", "charges"]);
    }
    let method = if req.multiplicity > 1 { "uks" } else { "rks" };
    cmd.args([
        "--method",
        method,
        "--xc",
        &req.xc,
        "--basis",
        &req.basis,
        "--charge",
        &req.charge.to_string(),
        "--mult",
        &req.multiplicity.to_string(),
        "--json",
    ]);
    if req.gpu {
        cmd.arg("--gpu");
    }
    if req.write_fchk {
        cmd.arg("--write-fchk").arg(&fchk_path);
    }
    cmd.arg(&xyz_path);

    let out = cmd.output()?;
    let (stdout, stderr, status) = if !out.status.success()
        && req.frag_split.is_none()
        && String::from_utf8_lossy(&out.stderr)
            .to_ascii_lowercase()
            .contains("task")
    {
        // Graceful fallback for older calchem_cli builds without `--task charges`
        let mut fb = Command::new(&bin);
        let method = if req.multiplicity > 1 { "uks" } else { "rks" };
        fb.args([
            "--task",
            "energy",
            "--method",
            method,
            "--xc",
            &req.xc,
            "--basis",
            &req.basis,
            "--charge",
            &req.charge.to_string(),
            "--mult",
            &req.multiplicity.to_string(),
            "--json",
        ]);
        if req.gpu {
            fb.arg("--gpu");
        }
        if req.write_fchk {
            fb.arg("--write-fchk").arg(&fchk_path);
        }
        fb.arg(&xyz_path);
        let fb_out = fb.output()?;
        (
            String::from_utf8_lossy(&fb_out.stdout).to_string(),
            String::from_utf8_lossy(&fb_out.stderr).to_string(),
            fb_out.status,
        )
    } else {
        (
            String::from_utf8_lossy(&out.stdout).to_string(),
            String::from_utf8_lossy(&out.stderr).to_string(),
            out.status,
        )
    };
    if !status.success() {
        return Err(CoreError::External(format!(
            "CalChem CLI 运行失败 (exit={:?}): {}",
            status.code(),
            stderr.trim()
        )));
    }

    // Parse JSON payload from stdout (skip any non-JSON preamble lines if present)
    let json_start = stdout.find('{').ok_or_else(|| {
        CoreError::Parse(format!("CalChem CLI 输出未包含有效 JSON: {}", stdout.trim()))
    })?;
    let parsed: Value = serde_json::from_str(&stdout[json_start..])
        .map_err(|e| CoreError::Parse(format!("解析 CalChem JSON 失败: {e}")))?;

    const HARTREE_TO_EV: f64 = 27.211_386_245_988;
    let total_energy_hartree = parsed["total_energy_hartree"]
        .as_f64()
        .or_else(|| parsed["energy_hartree"].as_f64())
        .or_else(|| parsed["scf"]["total_energy_hartree"].as_f64());

    let homo_ev = parsed["homo_ev"]
        .as_f64()
        .or_else(|| parsed["homo_hartree"].as_f64().map(|v| v * HARTREE_TO_EV))
        .or_else(|| {
            parsed["scf"]["homo_hartree"]
                .as_f64()
                .map(|v| v * HARTREE_TO_EV)
        });
    let lumo_ev = parsed["lumo_ev"]
        .as_f64()
        .or_else(|| parsed["lumo_hartree"].as_f64().map(|v| v * HARTREE_TO_EV))
        .or_else(|| {
            parsed["scf"]["lumo_hartree"]
                .as_f64()
                .map(|v| v * HARTREE_TO_EV)
        });
    let gap_ev = parsed["gap_ev"].as_f64().or(match (homo_ev, lumo_ev) {
        (Some(h), Some(l)) => Some(l - h),
        _ => None,
    });
    let dipole_debye = parsed["dipole_debye"]
        .as_f64()
        .or_else(|| parsed["dipole_magnitude_debye"].as_f64())
        .or_else(|| parsed["properties"]["dipole_debye"].as_f64());

    let ts = &parsed["task_settings"];
    let (charge_model, raw_charges): (&str, Vec<f64>) = if let Some(arr) = parsed["resp_charges"]
        .as_array()
        .or_else(|| ts["resp_charges"].as_array())
        .or_else(|| parsed["esp_charges"].as_array())
        .or_else(|| ts["mk_esp_charges"].as_array())
        .or_else(|| parsed["mk_esp_charges"].as_array())
    {
        ("esp", arr.iter().filter_map(Value::as_f64).collect())
    } else if let Some(arr) = parsed["cm5_charges"]
        .as_array()
        .or_else(|| ts["cm5_charges"].as_array())
    {
        ("cm5", arr.iter().filter_map(Value::as_f64).collect())
    } else if let Some(arr) = parsed["hirshfeld_charges"]
        .as_array()
        .or_else(|| ts["hirshfeld_charges"].as_array())
    {
        ("hirshfeld", arr.iter().filter_map(Value::as_f64).collect())
    } else if let Some(arr) = parsed["mulliken_charges"]
        .as_array()
        .or_else(|| ts["mulliken_charges"].as_array())
        .or_else(|| parsed["atomic_charges"].as_array())
        .or_else(|| parsed["properties"]["mulliken_charges"].as_array())
    {
        ("mulliken", arr.iter().filter_map(Value::as_f64).collect())
    } else {
        ("gaff2_template", Vec::new())
    };

    let atomic_charges = if raw_charges.len() == mol.atoms.len() {
        normalize_atomic_charges(&raw_charges, req.charge)
    } else {
        Vec::new()
    };

    let v_hole_mev = parsed["v_hole_mev"]
        .as_f64()
        .or_else(|| parsed["coupling"]["v_hole_mev"].as_f64());
    let v_electron_mev = parsed["v_electron_mev"]
        .as_f64()
        .or_else(|| parsed["coupling"]["v_electron_mev"].as_f64());

    let engine_version = parsed["version"]
        .as_str()
        .or_else(|| parsed["calchem_version"].as_str())
        .unwrap_or("cli")
        .to_string();

    let result = OpvQcCouplingsV1 {
        schema: OPV_QC_COUPLINGS_SCHEMA.to_string(),
        molecule_name: mol.name.clone(),
        engine: "CalChem".to_string(),
        engine_version,
        method: format!("{}/{}", req.xc.to_uppercase(), req.basis),
        charge_model: charge_model.to_string(),
        atomic_charges,
        dihedral_fits: Vec::new(),
        total_energy_hartree,
        homo_ev,
        lumo_ev,
        gap_ev,
        dipole_debye,
        lambda_hole_ev: None,
        lambda_electron_ev: None,
        v_hole_mev,
        v_electron_mev,
        fchk_path: if req.write_fchk && fchk_path.is_file() {
            Some(fchk_path.to_string_lossy().to_string())
        } else {
            None
        },
        notes: Some(format!("Generated live via {}", bin.display())),
    };

    let out_json = out_dir.join("qc_couplings.json");
    std::fs::write(
        &out_json,
        serde_json::to_vec_pretty(&result).map_err(|e| CoreError::Parse(e.to_string()))?,
    )?;
    Ok(result)
}

/// Generate HPC job submission script (`slurm` / `pbs` / `lsf`) and standalone SHA-256 provenance
/// verification script for `hpc-quantchem-workflow` / `hpc-web-copilot` integration.
pub fn generate_hpc_submission_files(
    scheduler: &str,
    job_name: &str,
    engine: &str,
    thin_film_3dc: bool,
) -> (String, String) {
    let sched = scheduler.trim().to_ascii_lowercase();
    let run_cmd = if engine == "gromacs" {
        "gmx grompp -f md.mdp -c frame.gro -p system.top -o topol.tpr -maxwarn 2\ngmx mdrun -deffnm topol -nb gpu -pme gpu -bonded gpu -update gpu"
    } else if thin_film_3dc {
        "dynamol run-bundle bundle.json --device cuda --fast --3dc"
    } else {
        "dynamol run-bundle bundle.json --device cuda --fast"
    };

    let header = match sched.as_str() {
        "pbs" => format!(
            "#!/bin/bash\n#PBS -N {job_name}\n#PBS -l select=1:ncpus=8:ngpus=1:mem=32gb\n#PBS -l walltime=24:00:00\n#PBS -j oe\ncd \"$PBS_O_WORKDIR\"\n"
        ),
        "lsf" => format!(
            "#!/bin/bash\n#BSUB -J {job_name}\n#BSUB -n 8\n#BSUB -gpu \"num=1:mode=exclusive_process\"\n#BSUB -W 24:00\n#BSUB -o %J.out\n"
        ),
        _ => format!(
            "#!/bin/bash\n#SBATCH --job-name={job_name}\n#SBATCH --nodes=1\n#SBATCH --ntasks=1\n#SBATCH --cpus-per-task=8\n#SBATCH --gres=gpu:1\n#SBATCH --mem=32G\n#SBATCH --time=24:00:00\n#SBATCH --output=%x_%j.log\n"
        ),
    };

    let submit_sh = format!(
        "{header}\nset -euo pipefail\npython3 verify_provenance.py\n{run_cmd}\npython3 verify_provenance.py --post-run\n"
    );

    let verify_py = r#"#!/usr/bin/env python3
"""Zero-dependency SHA-256 provenance verifier for dynamol.run_bundle.v1 (MolForge -> HPC)."""
import hashlib
import json
import pathlib
import sys


def sha256_file(path: pathlib.Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main() -> int:
    root = pathlib.Path(__file__).resolve().parent
    bundle_path = root / "bundle.json"
    if not bundle_path.is_file():
        print("ERROR: bundle.json not found", file=sys.stderr)
        return 1
    bundle = json.loads(bundle_path.read_text(encoding="utf-8"))
    chain = bundle.get("sha256_chain", {})
    itp_rel = bundle.get("itp", "")
    mdp_rel = bundle.get("mdp", "md.mdp")
    checks = [
        ("forcefield_itp_sha256", root / itp_rel),
        ("mdp_sha256", root / mdp_rel),
    ]
    for key, fpath in checks:
        expected = chain.get(key)
        if expected and fpath.is_file():
            actual = sha256_file(fpath)
            if actual != expected:
                print(f"ERROR: SHA-256 mismatch for {fpath.name}: {actual} != {expected}", file=sys.stderr)
                return 2
            print(f"[OK] {fpath.name} verified ({actual[:12]}...)")
    print("[OK] Provenance integrity verified.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
"#
    .to_string();

    (submit_sh, verify_py)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rb_dihedral_fitter_recovers_exact_cosine_barrier() {
        // V(phi) = 10.0 * (1 - cos(2*phi)) = 20.0 - 20.0 * cos^2(psi)
        let pts: Vec<(f64, f64)> = (0..12)
            .map(|i| {
                let deg = (i as f64) * 30.0;
                let e_kj = 10.0 * (1.0 - (2.0 * deg.to_radians()).cos());
                (deg, e_kj)
            })
            .collect();
        let (coeffs, rmse) = fit_rb_dihedral_from_pes(&pts, false).expect("fit should succeed");
        assert!(rmse < 1e-4, "rmse too large: {rmse}");
        assert!((coeffs[0] - 20.0).abs() < 1e-2, "C0={}", coeffs[0]);
        assert!((coeffs[2] + 20.0).abs() < 1e-2, "C2={}", coeffs[2]);
    }

    #[test]
    fn external_itp_parser_validates_sobtop_and_rejects_abs_include() {
        let good = "; Generated by Sobtop\n[ atomtypes ]\nca 6 12.011 0.0 A 0.33997 0.35982\n[ moleculetype ]\nPM6 3\n[ atoms ]\n1 ca 1 PM6 C1 1 -0.100 12.011\n2 ca 1 PM6 C2 2 0.100 12.011\n[ bonds ]\n1 2 1 0.140 380000\n[ dihedrals ]\n1 2 1 2 3 15.0 0.0 -15.0 0.0 0.0 0.0\n";
        let sum = parse_external_itp(good).expect("valid itp");
        assert_eq!(sum.moleculetype_name, "PM6");
        assert_eq!(sum.source_hint, "Sobtop");
        assert_eq!(sum.atom_count, 2);
        assert!(sum.net_charge.abs() < 1e-9);

        let bad = format!("#include \"{}:/ff/evil.itp\"\n[ moleculetype ]\nX 3\n", 'C');
        assert!(parse_external_itp(&bad).is_err());
    }

    #[test]
    fn charge_normalization_enforces_exact_integer_neutrality() {
        let q = normalize_atomic_charges(&[-0.123, 0.456, -0.331], 0);
        let sum: f64 = q.iter().sum();
        assert!(sum.abs() < 1e-12);
    }

    #[test]
    fn gaff2_bond_and_angle_tables_cover_opv_heterocycles() {
        let (b_cc, k_cc) = gaff2_bond_params("ca", "ca", 2, true, 0.14);
        assert!((b_cc - 0.13986).abs() < 1e-4 && k_cc > 280_000.0);

        let (b_cs, _) = gaff2_bond_params("ss", "cc", 1, true, 0.17);
        assert!((b_cs - 0.17538).abs() < 1e-4);

        let (b_cn, k_cn) = gaff2_bond_params("n1", "c1", 3, false, 0.116);
        assert!((b_cn - 0.11643).abs() < 1e-4 && k_cn > 600_000.0);

        let (th_thio, _) = gaff2_angle_params("cc", "ss", "cc", 100.0);
        assert!((th_thio - 90.36).abs() < 1e-2);

        let (th_btd, _) = gaff2_angle_params("nc", "ss", "nc", 105.0);
        assert!((th_btd - 98.16).abs() < 1e-2);

        let (th_cn, _) = gaff2_angle_params("ca", "c1", "n1", 178.0);
        assert!((th_cn - 179.52).abs() < 1e-2);
    }

    #[test]
    fn improper_dihedrals_enforce_sp2_planarity() {
        let atoms = vec![
            Atom::new(1, 6, [0.0, 0.0, 0.0], [0.0, 0.0]),
            Atom::new(2, 6, [1.4, 0.0, 0.0], [1.4, 0.0]),
            Atom::new(3, 6, [-0.7, 1.2, 0.0], [-0.7, 1.2]),
            Atom::new(4, 8, [-0.7, -1.2, 0.0], [-0.7, -1.2]),
        ];
        let types = vec!["c", "ca", "ca", "o"];
        let bonds = vec![(0, 1, 1, false), (0, 2, 1, false), (0, 3, 2, false)];
        let mut itp = String::new();
        let count = write_improper_dihedrals_section(&mut itp, &atoms, &types, &bonds);
        assert_eq!(count, 1);
        assert!(itp.contains("[ dihedrals ] ; impropers"));
        assert!(itp.contains("gaff2_imp_carbonyl_sp2"));
        assert!(itp.contains("43.9320"));
    }
}
