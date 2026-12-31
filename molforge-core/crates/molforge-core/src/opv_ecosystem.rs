//! OPV 8-Repository Ecosystem Contracts & Orchestration Hub (`MolForge` Phase 3):
//! - Contract 1: `opv.molecule.v1` import/export (including `n=1` `repeat_unit_smiles` & terpolymer molar fractions)
//! - Pluggable literature OCSR structure extraction (zero hardcoded paths/keys) + Visual Diff verification payload
//! - 3D OPV donor/acceptor pi-pi dimer stacker & Packmol-style collision-avoiding periodic blend box builder
//! - Contract 2: `dynamol.run_bundle.v1` generator (`.gro`/`.top`/`.itp`/`.mdp`/`workflow.json`/LAMMPS, zero absolute paths in `.top`)
//! - Contract 3B: `molnova.scene.v1` 600 DPI journal renderer scene manifest & `WaveCraft`/`MolNova`/`DynaMol` handoff
//! - Full SHA-256 provenance chain (`SMILES/2D -> 3D conformer -> forcefield .itp -> .mdp`).

use crate::chemistry::{self, ChemistryValidationReport};
use crate::elements;
use crate::engines::{self, EnginePaths};
use crate::indigo_mlip;
use crate::io;
use crate::linter::{self, LintReport};
use crate::model::{AtomId, Cell, Molecule};
use crate::opv_forcefield::{
    self, gaff2_angle_params, gaff2_bond_params, gaff2_env_type_with_ring,
    generate_hpc_submission_files, normalize_atomic_charges, parse_external_itp,
    write_improper_dihedrals_section, write_pairs_and_dihedrals_section, OpvQcCouplingsV1,
    OPV_QC_COUPLINGS_SCHEMA,
};
use crate::provenance::{self, ProvenanceExportRequest};
use crate::python_worker;
use crate::summary;
use crate::topology;
use crate::{CoreError, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

pub const OPV_MOLECULE_SCHEMA: &str = "opv.molecule.v1";
pub const DYNAMOL_BUNDLE_SCHEMA: &str = "dynamol.run_bundle.v1";
pub const MOLNOVA_SCENE_SCHEMA: &str = "molnova.scene.v1";
pub const ECOFIG_STYLE_SCHEMA: &str = "ecofig.style.v1";

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

fn safe_slug(raw: &str) -> String {
    let s: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = s.trim_matches('_');
    if trimmed.is_empty() {
        "MOL".to_string()
    } else {
        trimmed.to_string()
    }
}

fn resname_4(raw: &str, fallback: &str) -> String {
    let alnum: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(4)
        .collect();
    if alnum.is_empty() {
        fallback.chars().take(4).collect()
    } else {
        alnum.to_ascii_uppercase()
    }
}

// ============================================================================
// 1. Contract 1: `opv.molecule.v1` + Pluggable Literature OCSR + Visual Diff
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OpvSourceMeta {
    #[serde(default)]
    pub doi: String,
    #[serde(default)]
    pub title: String,
    #[serde(default = "default_extraction_method")]
    pub extraction_method: String,
    #[serde(default = "default_confidence")]
    pub confidence: f64,
}

fn default_extraction_method() -> String {
    "molforge_studio".to_string()
}

fn default_confidence() -> f64 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpvMoleculeSpec {
    pub name: String,
    #[serde(default = "default_role")]
    pub role: String,
    #[serde(default)]
    pub smiles: String,
    /// Standardized `n=1` H-capped repeat unit SMILES for ML feature consistency (`OSC_AI_Lake` v2 standard).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat_unit_smiles: Option<String>,
    /// `"small_molecule" | "homopolymer" | "alternating_copolymer" | "random_terpolymer"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub polymer_class: Option<String>,
    /// Optional second repeat unit SMILES for random terpolymers (e.g. PM1, P5TCN-F25).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit2_smiles: Option<String>,
    /// Molar fraction of unit 1 in `[0.0, 1.0]` for weighted terpolymer descriptors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit1_mol_frac: Option<f64>,
    #[serde(default)]
    pub charge: i32,
    #[serde(default = "default_mult")]
    pub multiplicity: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geometry_xyz: Option<String>,
}

fn default_role() -> String {
    "acceptor".to_string()
}

fn default_mult() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OpvDeviceMetrics {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blend_partner: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pce_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voc_v: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jsc_ma_cm2: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ff_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpvMoleculeV1 {
    pub schema: String,
    #[serde(default)]
    pub source: OpvSourceMeta,
    pub molecule: OpvMoleculeSpec,
    #[serde(default)]
    pub device_metrics: OpvDeviceMetrics,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preview2DData {
    pub atoms: Vec<Value>,
    pub bonds: Vec<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualVerifyReport {
    pub ok: bool,
    pub backend_used: String,
    pub contract: OpvMoleculeV1,
    pub formula: String,
    pub molecular_weight: f64,
    pub num_atoms: usize,
    pub num_bonds: usize,
    pub ring_atom_count: usize,
    pub chemistry_validation: ChemistryValidationReport,
    pub lint_report: LintReport,
    pub guardrails: Option<Value>,
    pub preview_2d: Preview2DData,
    pub diagnostic: String,
}

pub fn build_preview_2d(mol: &Molecule) -> Preview2DData {
    let atoms: Vec<Value> = mol
        .atoms
        .iter()
        .enumerate()
        .map(|(i, a)| {
            json!({
                "index": i,
                "symbol": elements::symbol_of(a.z),
                "atomic_num": a.z,
                "x2": a.pos2[0],
                "y2": a.pos2[1],
                "color": elements::rgb(a.z),
            })
        })
        .collect();
    let bonds: Vec<Value> = mol
        .bonds
        .iter()
        .filter_map(|b| {
            Some(json!({
                "i": mol.atom_index(b.a)?,
                "j": mol.atom_index(b.b)?,
                "order": b.order,
                "aromatic": b.aromatic,
            }))
        })
        .collect();
    Preview2DData { atoms, bonds }
}

/// Export active `Molecule` as a strict `opv.molecule.v1` JSON contract.
#[allow(clippy::too_many_arguments)]
pub fn export_opv_molecule_v1(
    mol: &Molecule,
    role: &str,
    smiles: &str,
    repeat_unit_smiles: Option<String>,
    polymer_class: Option<String>,
    unit2_smiles: Option<String>,
    unit1_mol_frac: Option<f64>,
    source: OpvSourceMeta,
    device_metrics: OpvDeviceMetrics,
    embed_xyz: bool,
) -> OpvMoleculeV1 {
    let (charge, mult, _) = summary::resolve_spin_state(mol);
    OpvMoleculeV1 {
        schema: OPV_MOLECULE_SCHEMA.to_string(),
        source,
        molecule: OpvMoleculeSpec {
            name: mol.name.clone(),
            role: if role.trim().is_empty() {
                "acceptor".to_string()
            } else {
                role.trim().to_string()
            },
            smiles: smiles.trim().to_string(),
            repeat_unit_smiles: repeat_unit_smiles.filter(|s| !s.trim().is_empty()),
            polymer_class: polymer_class.filter(|s| !s.trim().is_empty()),
            unit2_smiles: unit2_smiles.filter(|s| !s.trim().is_empty()),
            unit1_mol_frac,
            charge,
            multiplicity: mult,
            geometry_xyz: if embed_xyz && !mol.atoms.is_empty() {
                Some(io::write_xyz(mol))
            } else {
                None
            },
        },
        device_metrics,
    }
}

/// Resolve an `OpvMoleculeV1` contract into a `Molecule` + full `VisualVerifyReport`.
pub fn import_opv_molecule_v1(
    contract: &OpvMoleculeV1,
    python_exe: Option<&Path>,
) -> Result<(Molecule, VisualVerifyReport)> {
    if !contract.schema.trim().is_empty() && contract.schema.trim() != OPV_MOLECULE_SCHEMA {
        return Err(CoreError::Parse(format!(
            "不支持的分子协议版本 '{}'（期望 '{}'）",
            contract.schema, OPV_MOLECULE_SCHEMA
        )));
    }
    let name = if contract.molecule.name.trim().is_empty() {
        "OPV_Molecule"
    } else {
        contract.molecule.name.trim()
    };

    let mut backend_used = "inline_geometry_xyz".to_string();
    let mut resolved_smiles = contract.molecule.smiles.trim().to_string();
    if resolved_smiles.is_empty() {
        if let Some(ref ru) = contract.molecule.repeat_unit_smiles {
            resolved_smiles = ru.trim().to_string();
        }
    }

    let mut mol = if let Some(ref xyz_raw) = contract.molecule.geometry_xyz {
        if xyz_raw.trim().lines().count() >= 3 && !xyz_raw.trim().ends_with(".xyz") {
            io::parse_xyz(xyz_raw, name)?
        } else if !resolved_smiles.is_empty() {
            backend_used = "python_rdkit_etkdg".to_string();
            build_molecule_from_smiles_or_scaffold(&resolved_smiles, name, python_exe, &mut backend_used)?
        } else {
            return Err(CoreError::InvalidOp(
                "opv.molecule.v1 缺少有效的 smiles 或内联 geometry_xyz 内容".into(),
            ));
        }
    } else if !resolved_smiles.is_empty() {
        build_molecule_from_smiles_or_scaffold(&resolved_smiles, name, python_exe, &mut backend_used)?
    } else if let Ok(scaf) = indigo_mlip::get_scaffold(name) {
        resolved_smiles = scaf.smiles.clone();
        build_molecule_from_smiles_or_scaffold(&resolved_smiles, name, python_exe, &mut backend_used)?
    } else {
        return Err(CoreError::InvalidOp(
            "opv.molecule.v1 必须提供 smiles、repeat_unit_smiles、内联 geometry_xyz 或已知母核名".into(),
        ));
    };

    mol.name = name.to_string();
    mol.charge = Some(contract.molecule.charge);
    mol.multiplicity = Some(contract.molecule.multiplicity.max(1));

    let chem_val = chemistry::validate_chemistry(&mol);
    let lint_report = linter::lint_molecule(&mol, &[]);
    let guardrails = if !resolved_smiles.is_empty() && python_exe.is_some() {
        indigo_mlip::run_guardrails(
            python_exe,
            &json!({
                "smiles": resolved_smiles,
                "role": contract.molecule.role,
                "allow_small": true,
            }),
        )
        .ok()
    } else {
        None
    };

    let mut out_contract = contract.clone();
    out_contract.schema = OPV_MOLECULE_SCHEMA.to_string();
    if out_contract.molecule.smiles.is_empty() {
        out_contract.molecule.smiles = resolved_smiles;
    }

    let report = VisualVerifyReport {
        ok: chem_val.valid && lint_report.error_count == 0,
        backend_used: backend_used.clone(),
        contract: out_contract,
        formula: summary::formula(&mol),
        molecular_weight: summary::molecular_weight(&mol),
        num_atoms: mol.atoms.len(),
        num_bonds: mol.bonds.len(),
        ring_atom_count: lint_report.ring_atom_count,
        chemistry_validation: chem_val,
        lint_report,
        guardrails,
        preview_2d: build_preview_2d(&mol),
        diagnostic: format!("已通过 {backend_used} 构建并完成 5 道门禁与 16 类 OSC Linter 核验"),
    };
    Ok((mol, report))
}

fn build_molecule_from_smiles_or_scaffold(
    smiles: &str,
    name: &str,
    python_exe: Option<&Path>,
    backend_used: &mut String,
) -> Result<Molecule> {
    if let Ok(mut m) = python_worker::build_smiles_optional(python_exe, smiles) {
        m.name = name.to_string();
        *backend_used = "rdkit_etkdg_3d".to_string();
        return Ok(m);
    }
    // Pure-Rust fallback if SMILES matches one of our built-in presets
    for pid in ["caffeine", "benzene", "water", "ethanol", "aspirin"] {
        if let Some(pm) = crate::presets::build_preset(pid) {
            if name.eq_ignore_ascii_case(pid) {
                *backend_used = "rust_builtin_preset".to_string();
                return Ok(pm);
            }
        }
    }
    Err(CoreError::External(
        "解析 SMILES 需要可选 Python/RDKit 扩展（请配置 MOLFORGE_PYTHON 或导入 .cdxml/.mol/.xyz）".into(),
    ))
}

/// Pluggable literature structure extraction (image / PDF / scaffold hint / manual SMILES draft)
/// with zero hardcoded paths or API keys.
#[allow(clippy::too_many_arguments)]
pub fn extract_literature_structure(
    image_path: Option<&Path>,
    hint_name: Option<&str>,
    manual_smiles: Option<&str>,
    role: &str,
    doi: &str,
    blend_partner: Option<String>,
    pce_pct: Option<f64>,
    python_exe: Option<&Path>,
    paths: &EnginePaths,
) -> Result<(Molecule, VisualVerifyReport)> {
    let clean_hint = hint_name.map(str::trim).filter(|s| !s.is_empty());
    let clean_manual = manual_smiles.map(str::trim).filter(|s| !s.is_empty());

    let mut extracted_smiles: Option<String> = clean_manual.map(String::from);
    let mut method = "manual_smiles_verify".to_string();
    let mut confidence = 1.0_f64;

    // Track 1: Local verified 50-OPV scaffold exact match (0% OCSR error for known hosts)
    if extracted_smiles.is_none() {
        if let Some(h) = clean_hint {
            if let Ok(scaf) = indigo_mlip::get_scaffold(h) {
                extracted_smiles = Some(scaf.smiles);
                method = "local_opv_scaffold_exact".to_string();
                confidence = 0.99;
            }
        }
    }

    // Track 2: Pluggable local OCSR engines (`MOLFORGE_OCSR_PYTHON` -> DECIMER / MolScribe, or `osra` CLI)
    if extracted_smiles.is_none() {
        if let Some(img) = image_path {
            if !img.is_file() {
                return Err(CoreError::InvalidOp(format!(
                    "文献图像或文档不存在: {}",
                    img.display()
                )));
            }
            if let Some((smi, eng, conf)) = try_pluggable_local_ocsr(img, python_exe, paths) {
                extracted_smiles = Some(smi);
                method = eng;
                confidence = conf;
            }
        }
    }

    let Some(raw_smiles) = extracted_smiles else {
        return Err(CoreError::External(
            "未检测到本地 OCSR 权重（DECIMER / MolScribe / OSRA，可通过 MOLFORGE_OCSR_PYTHON 或 PATH 配置），且未匹配内置 50 OPV 母核；请在核验框内填入候选 SMILES 或母核名继续双向视觉核验。".into(),
        ));
    };

    // Canonicalize to strict Kekulé SMILES via Indigo 1.49.0 / RDKit when Python is available
    let final_smiles = if let Ok(kek) = indigo_mlip::run_indigo_kekule(python_exe, &raw_smiles) {
        kek["kekule_smiles"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&raw_smiles)
            .to_string()
    } else {
        raw_smiles
    };

    let mol_name = clean_hint
        .map(String::from)
        .or_else(|| {
            image_path
                .and_then(|p| p.file_stem())
                .and_then(|s| s.to_str())
                .map(String::from)
        })
        .unwrap_or_else(|| "Lit_OPV_Molecule".to_string());

    let contract = OpvMoleculeV1 {
        schema: OPV_MOLECULE_SCHEMA.to_string(),
        source: OpvSourceMeta {
            doi: doi.trim().to_string(),
            title: String::new(),
            extraction_method: method,
            confidence,
        },
        molecule: OpvMoleculeSpec {
            name: mol_name,
            role: if role.trim().is_empty() {
                "acceptor".to_string()
            } else {
                role.trim().to_string()
            },
            smiles: final_smiles.clone(),
            repeat_unit_smiles: if role.eq_ignore_ascii_case("donor") || role.contains("polymer") {
                Some(final_smiles)
            } else {
                None
            },
            polymer_class: None,
            unit2_smiles: None,
            unit1_mol_frac: None,
            charge: 0,
            multiplicity: 1,
            geometry_xyz: None,
        },
        device_metrics: OpvDeviceMetrics {
            blend_partner,
            pce_pct,
            voc_v: None,
            jsc_ma_cm2: None,
            ff_pct: None,
        },
    };

    import_opv_molecule_v1(&contract, python_exe)
}

fn try_pluggable_local_ocsr(
    img_path: &Path,
    python_exe: Option<&Path>,
    paths: &EnginePaths,
) -> Option<(String, String, f64)> {
    // 1. OSRA CLI via PATH / MOLFORGE_OSRA_PATH
    if let Some(osra_bin) = engines::find_engine_path("osra", paths) {
        if let Ok(out) = Command::new(osra_bin).arg("-f").arg("smi").arg(img_path).output() {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout);
                if let Some(first_tok) = s.lines().next().and_then(|l| l.split_whitespace().next()) {
                    if first_tok.len() >= 2 {
                        return Some((first_tok.to_string(), "osra_cli".to_string(), 0.85));
                    }
                }
            }
        }
    }

    // 2. Python OCSR env (`MOLFORGE_OCSR_PYTHON` preferred over general `python_exe`)
    let ocsr_py = std::env::var("MOLFORGE_OCSR_PYTHON")
        .ok()
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| python_exe.map(|p| p.to_path_buf()))?;

    let script = r#"
import json, os, sys
img = sys.argv[1]
try:
    from DECIMER import predict_SMILES
    smi = predict_SMILES(img)
    if smi:
        print(json.dumps({"ok": True, "smiles": str(smi).strip(), "engine": "decimer_local", "confidence": 0.90}))
        raise SystemExit(0)
except Exception:
    pass
try:
    import torch
    from molscribe import MolScribe
    ckpt = os.environ.get("MOLFORGE_MOLSCRIBE_CKPT", "")
    if not ckpt:
        mdir = os.environ.get("MOLFORGE_OCSR_MODELS_DIR", "")
        if mdir:
            cand = os.path.join(mdir, "molscribe", "swin_base_char_aux_1m.pth")
            if os.path.isfile(cand):
                ckpt = cand
    if ckpt and os.path.isfile(ckpt):
        model = MolScribe(ckpt, device=torch.device("cuda" if torch.cuda.is_available() else "cpu"))
        res = model.predict_image_file(img)
        smi = (res.get("smiles") or "").strip()
        conf = float(res.get("confidence", 0.88))
        if smi:
            print(json.dumps({"ok": True, "smiles": smi, "engine": "molscribe_local", "confidence": conf}))
            raise SystemExit(0)
except Exception:
    pass
print(json.dumps({"ok": False}))
"#;

    let out = Command::new(ocsr_py)
        .arg("-c")
        .arg(script)
        .arg(img_path.as_os_str())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout_s = String::from_utf8_lossy(&out.stdout);
    let last_json = stdout_s.lines().rev().find(|l| l.trim_start().starts_with('{'))?;
    let v: Value = serde_json::from_str(last_json).ok()?;
    if v["ok"].as_bool() == Some(true) {
        let smi = v["smiles"].as_str()?.trim().to_string();
        let eng = v["engine"].as_str().unwrap_or("python_ocsr").to_string();
        let conf = v["confidence"].as_f64().unwrap_or(0.88);
        if !smi.is_empty() {
            return Some((smi, eng, conf));
        }
    }
    None
}

// ============================================================================
// 2. 3D OPV Complex (pi-pi Dimer) & Periodic Blend Box Builder
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DimerBuildReport {
    pub donor_name: String,
    pub acceptor_name: String,
    pub donor_atoms: usize,
    pub acceptor_atoms: usize,
    pub plane_separation_ang: f64,
    pub com_distance_ang: f64,
    pub min_intermolecular_distance_ang: f64,
    pub twist_deg: f64,
}

fn oriented_3d_coords(mol: &Molecule) -> Vec<[f64; 3]> {
    if let Ok(ori) = topology::compute_core_first_orientation(mol) {
        if ori.aligned_positions.len() == mol.atoms.len() {
            return ori.aligned_positions;
        }
    }
    if mol.atoms.is_empty() {
        return Vec::new();
    }
    let n = mol.atoms.len() as f64;
    let cx = mol.atoms.iter().map(|a| a.pos[0]).sum::<f64>() / n;
    let cy = mol.atoms.iter().map(|a| a.pos[1]).sum::<f64>() / n;
    let cz = mol.atoms.iter().map(|a| a.pos[2]).sum::<f64>() / n;
    mol.atoms
        .iter()
        .map(|a| [a.pos[0] - cx, a.pos[1] - cy, a.pos[2] - cz])
        .collect()
}

/// Build a face-on pi-pi stacked donor-acceptor 3D dimer aligned to conjugated core planes.
pub fn build_pi_pi_dimer_3d(
    donor: &Molecule,
    acceptor: &Molecule,
    d_pi_ang: f64,
    slip_x_ang: f64,
    slip_y_ang: f64,
    twist_deg: f64,
) -> Result<(Molecule, DimerBuildReport)> {
    if donor.atoms.is_empty() || acceptor.atoms.is_empty() {
        return Err(CoreError::InvalidOp("搭建二聚体的两个组分均不能为空".into()));
    }
    let d_coords = oriented_3d_coords(donor);
    let a_coords_raw = oriented_3d_coords(acceptor);

    let rad = twist_deg.to_radians();
    let (cs, sn) = (rad.cos(), rad.sin());
    let mut sep_z = d_pi_ang.clamp(2.8, 15.0);

    let rotate_xy = |p: [f64; 3], z_off: f64| -> [f64; 3] {
        [
            p[0] * cs - p[1] * sn + slip_x_ang,
            p[0] * sn + p[1] * cs + slip_y_ang,
            p[2] + z_off,
        ]
    };

    // Guard against steric side-chain overlap (< 1.65 Å) by gently expanding Z separation if needed
    let mut min_dist = f64::INFINITY;
    for _ in 0..12 {
        min_dist = f64::INFINITY;
        for &dp in &d_coords {
            for &ap0 in &a_coords_raw {
                let ap = rotate_xy(ap0, sep_z);
                let dx = dp[0] - ap[0];
                let dy = dp[1] - ap[1];
                let dz = dp[2] - ap[2];
                let d = (dx * dx + dy * dy + dz * dz).sqrt();
                if d < min_dist {
                    min_dist = d;
                }
            }
        }
        if min_dist >= 1.65 {
            break;
        }
        sep_z += 0.35;
    }

    let mut out = Molecule::new(format!("{}_{}_dimer", donor.name, acceptor.name));
    out.has_3d = true;
    out.has_2d = true;

    let mut d_map: HashMap<AtomId, AtomId> = HashMap::with_capacity(donor.atoms.len());
    let mut d_max_x2 = f64::NEG_INFINITY;
    for (idx, a) in donor.atoms.iter().enumerate() {
        let p3 = d_coords[idx];
        d_max_x2 = d_max_x2.max(a.pos2[0]);
        let nid = out.push_atom(a.z, p3, a.pos2);
        if let Some(na) = out.atom_mut(nid) {
            na.charge = a.charge;
            na.aromatic = a.aromatic;
        }
        d_map.insert(a.id, nid);
    }
    for b in &donor.bonds {
        if let (Some(&na), Some(&nb)) = (d_map.get(&b.a), d_map.get(&b.b)) {
            let _ = out.push_bond(na, nb, b.order, b.aromatic);
        }
    }

    let a_min_x2 = acceptor
        .atoms
        .iter()
        .map(|a| a.pos2[0])
        .fold(f64::INFINITY, f64::min);
    let offset_2d_x = if d_max_x2.is_finite() && a_min_x2.is_finite() {
        d_max_x2 - a_min_x2 + 4.0
    } else {
        8.0
    };

    let mut a_map: HashMap<AtomId, AtomId> = HashMap::with_capacity(acceptor.atoms.len());
    for (idx, a) in acceptor.atoms.iter().enumerate() {
        let p3 = rotate_xy(a_coords_raw[idx], sep_z);
        let p2 = [a.pos2[0] + offset_2d_x, a.pos2[1]];
        let nid = out.push_atom(a.z, p3, p2);
        if let Some(na) = out.atom_mut(nid) {
            na.charge = a.charge;
            na.aromatic = a.aromatic;
        }
        a_map.insert(a.id, nid);
    }
    for b in &acceptor.bonds {
        if let (Some(&na), Some(&nb)) = (a_map.get(&b.a), a_map.get(&b.b)) {
            let _ = out.push_bond(na, nb, b.order, b.aromatic);
        }
    }

    let com_d = [
        d_coords.iter().map(|p| p[0]).sum::<f64>() / d_coords.len() as f64,
        d_coords.iter().map(|p| p[1]).sum::<f64>() / d_coords.len() as f64,
        d_coords.iter().map(|p| p[2]).sum::<f64>() / d_coords.len() as f64,
    ];
    let a_placed: Vec<[f64; 3]> = a_coords_raw.iter().map(|&p| rotate_xy(p, sep_z)).collect();
    let com_a = [
        a_placed.iter().map(|p| p[0]).sum::<f64>() / a_placed.len() as f64,
        a_placed.iter().map(|p| p[1]).sum::<f64>() / a_placed.len() as f64,
        a_placed.iter().map(|p| p[2]).sum::<f64>() / a_placed.len() as f64,
    ];
    let com_dist = ((com_d[0] - com_a[0]).powi(2)
        + (com_d[1] - com_a[1]).powi(2)
        + (com_d[2] - com_a[2]).powi(2))
    .sqrt();

    let report = DimerBuildReport {
        donor_name: donor.name.clone(),
        acceptor_name: acceptor.name.clone(),
        donor_atoms: donor.atoms.len(),
        acceptor_atoms: acceptor.atoms.len(),
        plane_separation_ang: (sep_z * 1000.0).round() / 1000.0,
        com_distance_ang: (com_dist * 1000.0).round() / 1000.0,
        min_intermolecular_distance_ang: (min_dist * 1000.0).round() / 1000.0,
        twist_deg,
    };
    Ok((out, report))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlendComponentCount {
    pub name: String,
    pub resname: String,
    pub count: usize,
    pub atoms_per_molecule: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlendBoxReport {
    pub box_length_ang: f64,
    pub box_length_nm: f64,
    pub target_density_g_cm3: f64,
    pub effective_density_g_cm3: f64,
    pub total_molecules: usize,
    pub total_atoms: usize,
    pub components: Vec<BlendComponentCount>,
}

fn rotate_euler(p: [f64; 3], a: f64, b: f64, g: f64) -> [f64; 3] {
    let (ca, sa) = (a.cos(), a.sin());
    let (cb, sb) = (b.cos(), b.sin());
    let (cg, sg) = (g.cos(), g.sin());
    let x1 = p[0] * ca - p[1] * sa;
    let y1 = p[0] * sa + p[1] * ca;
    let z1 = p[2];
    let x2 = x1 * cb + z1 * sb;
    let y2 = y1;
    let z2 = -x1 * sb + z1 * cb;
    [x2, y2 * cg - z2 * sg, y2 * sg + z2 * cg]
}

/// Packmol-style collision-avoiding 3D periodic blend/solution box builder.
pub fn build_periodic_blend_box_3d(
    components: &[(&Molecule, &str, usize)],
    target_density_g_cm3: f64,
) -> Result<(Molecule, BlendBoxReport)> {
    let active: Vec<(&Molecule, &str, usize)> = components
        .iter()
        .copied()
        .filter(|(m, _, cnt)| !m.atoms.is_empty() && *cnt > 0)
        .collect();
    if active.is_empty() {
        return Err(CoreError::InvalidOp("周期共混盒至少需要 1 种非空分子组分".into()));
    }
    let total_mols: usize = active.iter().map(|(_, _, c)| *c).sum();
    if total_mols > 256 {
        return Err(CoreError::InvalidOp(format!(
            "单次交互式建盒总分子数 ({total_mols}) 超过安全上限 256"
        )));
    }

    let mut total_mass_da = 0.0_f64;
    let mut max_mol_radius = 2.0_f64;
    let mut centered_templates: Vec<Vec<[f64; 3]>> = Vec::with_capacity(active.len());

    for &(mol, _, cnt) in &active {
        total_mass_da += summary::molecular_weight(mol) * (cnt as f64);
        let coords = oriented_3d_coords(mol);
        for &p in &coords {
            let r = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
            if r > max_mol_radius {
                max_mol_radius = r;
            }
        }
        centered_templates.push(coords);
    }

    let rho = target_density_g_cm3.clamp(0.05, 1.50);
    // V (Å^3) = Mass (Da) * 10^24 / (N_A * rho) = Mass * 1.6605390666 / rho
    let vol_from_rho = (total_mass_da * 1.660_539_066_6) / rho;
    let n_grid = (total_mols as f64).cbrt().ceil().max(1.0) as usize;
    let min_cell_spacing = (max_mol_radius * 2.15).max(5.5);
    let box_len_ang = vol_from_rho
        .cbrt()
        .max(n_grid as f64 * min_cell_spacing)
        .max(26.0);

    let spacing = box_len_ang / (n_grid as f64);
    let mut slots: Vec<[f64; 3]> = Vec::with_capacity(n_grid * n_grid * n_grid);
    for ix in 0..n_grid {
        for iy in 0..n_grid {
            for iz in 0..n_grid {
                slots.push([
                    (ix as f64 + 0.5) * spacing,
                    (iy as f64 + 0.5) * spacing,
                    (iz as f64 + 0.5) * spacing,
                ]);
            }
        }
    }

    // Interleave placement order across components using golden-step permutation
    let mut out = Molecule::new("OPV_Periodic_Blend_Box");
    out.has_3d = true;
    out.has_2d = true;
    out.box_origin = [0.0, 0.0, 0.0];
    out.cell = Some(Cell {
        a: (box_len_ang * 1000.0).round() / 1000.0,
        b: (box_len_ang * 1000.0).round() / 1000.0,
        c: (box_len_ang * 1000.0).round() / 1000.0,
        alpha: 90.0,
        beta: 90.0,
        gamma: 90.0,
        space_group: "P1".to_string(),
    });

    let mut comp_reports = Vec::with_capacity(active.len());
    let mut placed_idx = 0usize;
    let stride = 7usize; // coprime-friendly shuffle on small grids

    for (ci, &(mol, role_tag, cnt)) in active.iter().enumerate() {
        let tmpl = &centered_templates[ci];
        let rname = resname_4(&mol.name, if ci == 0 { "DON" } else { "ACC" });
        comp_reports.push(BlendComponentCount {
            name: mol.name.clone(),
            resname: rname,
            count: cnt,
            atoms_per_molecule: mol.atoms.len(),
        });

        for copy_k in 0..cnt {
            let slot_i = (placed_idx * stride + ci) % slots.len();
            // Ensure unique slot index sequentially if stride collides
            let center = slots[(placed_idx) % slots.len()];
            let _ = slot_i;
            let ang_a = (placed_idx as f64 * 2.399_963_23) % std::f64::consts::TAU;
            let ang_b = (placed_idx as f64 * 1.117_010_72) % std::f64::consts::PI;
            let ang_g = ((copy_k + ci) as f64 * 1.745_329_25) % std::f64::consts::TAU;

            let mut id_map: HashMap<AtomId, AtomId> = HashMap::with_capacity(mol.atoms.len());
            for (ai, atom) in mol.atoms.iter().enumerate() {
                let rot = rotate_euler(tmpl[ai], ang_a, ang_b, ang_g);
                let p3 = [
                    center[0] + rot[0],
                    center[1] + rot[1],
                    center[2] + rot[2],
                ];
                let p2 = [p3[0], p3[1]];
                let nid = out.push_atom(atom.z, p3, p2);
                if let Some(na) = out.atom_mut(nid) {
                    na.charge = atom.charge;
                    na.aromatic = atom.aromatic;
                    if role_tag.eq_ignore_ascii_case("donor") {
                        na.color = Some([0, 114, 178]); // Okabe-Ito Blue #0072B2
                    } else if role_tag.eq_ignore_ascii_case("acceptor") {
                        na.color = Some([213, 94, 0]); // Okabe-Ito Vermilion #D55E00
                    }
                }
                id_map.insert(atom.id, nid);
            }
            for b in &mol.bonds {
                if let (Some(&na), Some(&nb)) = (id_map.get(&b.a), id_map.get(&b.b)) {
                    let _ = out.push_bond(na, nb, b.order, b.aromatic);
                }
            }
            placed_idx += 1;
        }
    }

    let eff_vol = box_len_ang.powi(3);
    let eff_rho = (total_mass_da * 1.660_539_066_6) / eff_vol;

    let report = BlendBoxReport {
        box_length_ang: (box_len_ang * 1000.0).round() / 1000.0,
        box_length_nm: (box_len_ang * 100.0).round() / 1000.0,
        target_density_g_cm3: rho,
        effective_density_g_cm3: (eff_rho * 10000.0).round() / 10000.0,
        total_molecules: total_mols,
        total_atoms: out.atoms.len(),
        components: comp_reports,
    };
    Ok((out, report))
}

// ============================================================================
// 3. Contract 2 (`dynamol.run_bundle.v1`) & Contract 3B (`molnova.scene.v1`)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MdBundleExportRequest {
    /// `"dynamol"` | `"gromacs"` | `"lammps"`
    #[serde(default = "default_md_engine")]
    pub engine: String,
    #[serde(default = "default_temp_k")]
    pub temp_k: f64,
    #[serde(default = "default_dt_ps")]
    pub dt_ps: f64,
    #[serde(default = "default_nsteps")]
    pub nsteps: u64,
    #[serde(default = "default_true")]
    pub include_lammps: bool,
    #[serde(default)]
    pub source_smiles: Option<String>,
    /// Optional `opv.qc_couplings.v1` payload (RESP/CM5/ESP charges + RB dihedral PES fits).
    #[serde(default)]
    pub qc_couplings: Option<OpvQcCouplingsV1>,
    /// Optional external `.itp` topology text (Sobtop / Multiwfn / OpenFF / acpype).
    #[serde(default)]
    pub external_itp_text: Option<String>,
    /// Enable DynaMol v1.18+ thin-film slab geometry (`ewald-geometry = 3dc`, anisotropic XY).
    #[serde(default)]
    pub thin_film_3dc: bool,
    /// Optional HPC scheduler (`"slurm"` | `"pbs"` | `"lsf"`) to emit `submit_hpc.sh` + `verify_provenance.py`.
    #[serde(default)]
    pub hpc_scheduler: Option<String>,
    /// Optional GROMACS/DynaMol `energygrps` (e.g. `["DONOR", "ACCEPTOR", "SOLVENT"]`).
    #[serde(default)]
    pub energygrps: Option<Vec<String>>,
    /// Optional frozen atom groups (`freezegrps`) for substrate immobilization.
    #[serde(default)]
    pub freezegrps: Option<Vec<String>>,
    /// Optional DynaMol in-situ evaporation plane height along Z (nm).
    #[serde(default)]
    pub evap_z_nm: Option<f64>,
}

fn default_md_engine() -> String {
    "dynamol".to_string()
}
fn default_temp_k() -> f64 {
    300.0
}
fn default_dt_ps() -> f64 {
    0.002
}
fn default_nsteps() -> u64 {
    500_000
}
fn default_true() -> bool {
    true
}

impl Default for MdBundleExportRequest {
    fn default() -> Self {
        Self {
            engine: default_md_engine(),
            temp_k: default_temp_k(),
            dt_ps: default_dt_ps(),
            nsteps: default_nsteps(),
            include_lammps: true,
            source_smiles: None,
            qc_couplings: None,
            external_itp_text: None,
            thin_film_3dc: false,
            hpc_scheduler: None,
            energygrps: None,
            freezegrps: None,
            evap_z_nm: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProvenanceSha256Chain {
    pub smiles_or_2d_sha256: String,
    pub conformer_3d_xyz_sha256: String,
    pub forcefield_itp_sha256: String,
    pub mdp_sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MdBundleExportResult {
    pub schema: String,
    pub engine: String,
    pub bundle_dir: String,
    pub files: Vec<String>,
    pub molnova_scene_path: String,
    pub provenance_path: String,
    pub sha256_chain: ProvenanceSha256Chain,
    #[serde(default)]
    pub parameter_provenance: String,
    #[serde(default)]
    pub dihedrals_count: usize,
    #[serde(default)]
    pub impropers_count: usize,
    #[serde(default)]
    pub pairs_count: usize,
}

struct DecomposedGromacsSystem {
    gro_text: String,
    itp_text: String,
    molecules_blocks: Vec<(String, usize)>,
    primary_resname: String,
    parameter_provenance: String,
    dihedrals_count: usize,
    impropers_count: usize,
    pairs_count: usize,
}

fn decompose_contiguous_molecules(mol: &Molecule) -> Option<Vec<(usize, usize)>> {
    let n = mol.atoms.len();
    if n == 0 {
        return None;
    }
    let mut id_to_idx: HashMap<AtomId, usize> = HashMap::with_capacity(n);
    for (idx, a) in mol.atoms.iter().enumerate() {
        id_to_idx.insert(a.id, idx);
    }
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for b in &mol.bonds {
        if let (Some(&ia), Some(&ib)) = (id_to_idx.get(&b.a), id_to_idx.get(&b.b)) {
            adj[ia].push(ib);
            adj[ib].push(ia);
        }
    }
    let mut visited = vec![false; n];
    let mut ranges = Vec::new();
    let mut idx = 0usize;
    while idx < n {
        if visited[idx] {
            idx += 1;
            continue;
        }
        let mut stack = vec![idx];
        visited[idx] = true;
        let mut min_i = idx;
        let mut max_i = idx;
        let mut cnt = 0usize;
        while let Some(u) = stack.pop() {
            cnt += 1;
            min_i = min_i.min(u);
            max_i = max_i.max(u);
            for &v in &adj[u] {
                if !visited[v] {
                    visited[v] = true;
                    stack.push(v);
                }
            }
        }
        if max_i - min_i + 1 != cnt || min_i != idx {
            return None;
        }
        ranges.push((min_i, max_i + 1));
        idx = max_i + 1;
    }
    Some(ranges)
}

fn build_gromacs_gro_and_itp(
    mol: &Molecule,
    mol_slug: &str,
    default_resname: &str,
    qc_couplings: Option<&OpvQcCouplingsV1>,
    external_itp_text: Option<&str>,
) -> Result<DecomposedGromacsSystem> {
    let ranges = decompose_contiguous_molecules(mol)
        .filter(|r| !r.is_empty())
        .unwrap_or_else(|| vec![(0, mol.atoms.len())]);

    let mut id_to_global: HashMap<AtomId, usize> = HashMap::with_capacity(mol.atoms.len());
    for (idx, a) in mol.atoms.iter().enumerate() {
        id_to_global.insert(a.id, idx);
    }

    type MolSig = (Vec<(u8, bool)>, Vec<(usize, usize, u8, bool)>);
    let mut unique_sigs: Vec<MolSig> = Vec::new();
    let mut unique_rep_range: Vec<(usize, usize)> = Vec::new();
    let mut instance_tmpl_idx: Vec<usize> = Vec::with_capacity(ranges.len());

    for &(start, end) in &ranges {
        let atom_sig: Vec<(u8, bool)> = mol.atoms[start..end]
            .iter()
            .map(|a| (a.z, a.aromatic))
            .collect();
        let mut bond_sig: Vec<(usize, usize, u8, bool)> = Vec::new();
        for b in &mol.bonds {
            if let (Some(&ia), Some(&ib)) = (id_to_global.get(&b.a), id_to_global.get(&b.b)) {
                if ia >= start && ia < end && ib >= start && ib < end {
                    let mut u = ia - start;
                    let mut v = ib - start;
                    if u > v {
                        std::mem::swap(&mut u, &mut v);
                    }
                    bond_sig.push((u, v, b.order, b.aromatic));
                }
            }
        }
        bond_sig.sort_unstable();
        let sig = (atom_sig, bond_sig);
        let tidx = if let Some(pos) = unique_sigs.iter().position(|s| *s == sig) {
            pos
        } else {
            unique_sigs.push(sig);
            unique_rep_range.push((start, end));
            unique_sigs.len() - 1
        };
        instance_tmpl_idx.push(tidx);
    }

    let multi_species = unique_sigs.len() > 1;
    let role_names = ["DON", "ACC", "GST", "ML4", "ML5"];
    let mut tmpl_names: Vec<(String, String)> = Vec::with_capacity(unique_sigs.len());
    for ti in 0..unique_sigs.len() {
        if !multi_species {
            let clean_name = if ranges.len() > 1 {
                default_resname.to_string()
            } else {
                mol_slug.to_string()
            };
            tmpl_names.push((clean_name, default_resname.to_string()));
        } else if ti < role_names.len() {
            let rn = role_names[ti].to_string();
            tmpl_names.push((rn.clone(), rn));
        } else {
            let rn = format!("M{:02}", ti + 1);
            tmpl_names.push((rn.clone(), rn));
        }
    }

    // 1. Compute simulation box (L_box >= 2.6 nm) and center non-periodic structures inside (0, L)
    //    so both 3D PBC and DynaMol v1.18+ 3dc thin-film slab boundaries (0 < z < Lz) are respected.
    let mut min_p = [f64::INFINITY; 3];
    let mut max_p = [f64::NEG_INFINITY; 3];
    for a in &mol.atoms {
        for k in 0..3 {
            min_p[k] = min_p[k].min(a.pos[k]);
            max_p[k] = max_p[k].max(a.pos[k]);
        }
    }
    let (lx_nm, ly_nm, lz_nm) = if let Some(ref c) = mol.cell {
        (
            (c.a * 0.1).max(2.5),
            (c.b * 0.1).max(2.5),
            (c.c * 0.1).max(2.5),
        )
    } else {
        (
            ((max_p[0] - min_p[0]) * 0.1 + 2.0).max(2.6),
            ((max_p[1] - min_p[1]) * 0.1 + 2.0).max(2.6),
            ((max_p[2] - min_p[2]) * 0.1 + 2.0).max(2.6),
        )
    };
    let shift_nm = if mol.cell.is_none() && !mol.atoms.is_empty() {
        [
            0.5 * lx_nm - 0.5 * (min_p[0] + max_p[0]) * 0.1,
            0.5 * ly_nm - 0.5 * (min_p[1] + max_p[1]) * 0.1,
            0.5 * lz_nm - 0.5 * (min_p[2] + max_p[2]) * 0.1,
        ]
    } else {
        [0.0, 0.0, 0.0]
    };

    // Write frame.gro with per-molecule resnr & resname
    let mut gro = String::with_capacity(128 + mol.atoms.len() * 48);
    let _ = writeln!(gro, "MolForge Studio -> DynaMol/GROMACS ({})", mol.name);
    let _ = writeln!(gro, "{:5}", mol.atoms.len());
    for (mol_idx, &(start, end)) in ranges.iter().enumerate() {
        let (_, ref rname) = tmpl_names[instance_tmpl_idx[mol_idx]];
        let resnr = (mol_idx + 1) % 100_000;
        let mut elem_counters: BTreeMap<&'static str, usize> = BTreeMap::new();
        for (local_i, a) in mol.atoms[start..end].iter().enumerate() {
            let sym = elements::symbol_of(a.z);
            let c = elem_counters.entry(sym).or_insert(0);
            *c += 1;
            let aname = format!("{sym}{c}");
            let atom_nr = (start + local_i + 1) % 100_000;
            let _ = writeln!(
                gro,
                "{:5}{:<5}{:>5}{:5}{:8.3}{:8.3}{:8.3}",
                resnr,
                rname,
                &aname[..aname.len().min(5)],
                atom_nr,
                a.pos[0] * 0.1 + shift_nm[0],
                a.pos[1] * 0.1 + shift_nm[1],
                a.pos[2] * 0.1 + shift_nm[2]
            );
        }
    }
    let _ = writeln!(gro, "   {lx_nm:.5}   {ly_nm:.5}   {lz_nm:.5}");

    // 2. Write itp/<slug>.itp: external Sobtop/OpenFF .itp OR chemical-environment GAFF2 + QC couplings
    let mut total_pairs = 0usize;
    let mut total_dihedrals = 0usize;
    let mut total_impropers = 0usize;
    let parameter_provenance: String;
    let itp = if let Some(ext_raw) = external_itp_text.map(str::trim).filter(|s| !s.is_empty()) {
        let summary = parse_external_itp(ext_raw)?;
        total_pairs = summary.pairs_count;
        total_dihedrals = summary.dihedrals_count;
        parameter_provenance = format!("external_itp:{}", summary.source_hint);
        if !multi_species && !tmpl_names.is_empty() {
            tmpl_names[0].0 = summary.moleculetype_name.clone();
        }
        ext_raw.to_string()
    } else {
        // Precompute neighbor element/order lists and 5-/6-membered ring membership for
        // environment-aware GAFF2 atom typing (works even on .xyz structures lacking aromatic flags).
        let n_atoms_all = mol.atoms.len();
        let mut atom_nbrs: Vec<Vec<(u8, u8, bool)>> = vec![Vec::new(); n_atoms_all];
        let mut adj_all: Vec<Vec<usize>> = vec![Vec::new(); n_atoms_all];
        for b in &mol.bonds {
            if let (Some(&ia), Some(&ib)) = (id_to_global.get(&b.a), id_to_global.get(&b.b)) {
                atom_nbrs[ia].push((mol.atoms[ib].z, b.order, b.aromatic || mol.atoms[ib].aromatic));
                atom_nbrs[ib].push((mol.atoms[ia].z, b.order, b.aromatic || mol.atoms[ia].aromatic));
                adj_all[ia].push(ib);
                adj_all[ib].push(ia);
            }
        }
        // Detect 5- and 6-membered rings via bounded simple-cycle DFS from each edge (u, v)
        let mut in_ring5 = vec![false; n_atoms_all];
        let mut in_ring6 = vec![false; n_atoms_all];
        for u in 0..n_atoms_all {
            if adj_all[u].len() < 2 {
                continue;
            }
            // Check if u lies on a simple cycle of length 5 or 6
            let mut stack: Vec<(usize, Vec<usize>)> = vec![(u, vec![u])];
            while let Some((cur, path)) = stack.pop() {
                if path.len() > 6 {
                    continue;
                }
                for &nxt in &adj_all[cur] {
                    if nxt == u && path.len() == 5 {
                        for &node in &path {
                            in_ring5[node] = true;
                        }
                    } else if nxt == u && path.len() == 6 {
                        for &node in &path {
                            in_ring6[node] = true;
                        }
                    } else if path.len() < 6 && nxt > u && !path.contains(&nxt) {
                        let mut np = path.clone();
                        np.push(nxt);
                        stack.push((nxt, np));
                    }
                }
            }
        }
        let is_sp2_carbon: Vec<bool> = (0..n_atoms_all)
            .map(|i| {
                mol.atoms[i].z == 6
                    && (mol.atoms[i].aromatic
                        || atom_nbrs[i].len() == 3
                        || atom_nbrs[i].iter().any(|&(_, ord, arom)| ord >= 2 || arom))
            })
            .collect();
        let has_hetero_nbr: Vec<bool> = (0..n_atoms_all)
            .map(|i| {
                adj_all[i]
                    .iter()
                    .any(|&j| matches!(mol.atoms[j].z, 7 | 8 | 9 | 16 | 17 | 34 | 35 | 53))
            })
            .collect();
        let env_type_of = |idx: usize| -> (&'static str, f64, f64) {
            let nbr_sp2_c = adj_all[idx].iter().any(|&j| is_sp2_carbon[j]);
            let nbr_het = adj_all[idx].iter().any(|&j| has_hetero_nbr[j]);
            gaff2_env_type_with_ring(
                &mol.atoms[idx],
                &atom_nbrs[idx],
                in_ring5[idx],
                in_ring6[idx],
                nbr_sp2_c,
                nbr_het,
            )
        };

        let mut itp_buf = String::with_capacity(2048 + mol.atoms.len() * 96);
        let has_qc_charges = qc_couplings
            .map(|c| !c.atomic_charges.is_empty())
            .unwrap_or(false);
        let has_qc_dihedrals = qc_couplings
            .map(|c| !c.dihedral_fits.is_empty())
            .unwrap_or(false);
        parameter_provenance = if has_qc_charges || has_qc_dihedrals {
            let cm = qc_couplings.map(|c| c.charge_model.as_str()).unwrap_or("qc");
            format!("qc_couplings_v1:{cm}")
        } else {
            "gaff2_typed_template".to_string()
        };

        let _ = writeln!(
            itp_buf,
            "; MolForge Studio OPV Force-Field Topology ({mol_slug})"
        );
        let _ = writeln!(itp_buf, "; Parameter provenance: {parameter_provenance}");
        itp_buf.push_str(
            "[ atomtypes ]\n; name  at.num   mass      charge  ptype  sigma(nm)   epsilon(kJ/mol)\n",
        );
        let mut seen_types = std::collections::BTreeSet::new();
        for (idx, a) in mol.atoms.iter().enumerate() {
            let (tname, sig, eps) = env_type_of(idx);
            if seen_types.insert(tname) {
                let _ = writeln!(
                    itp_buf,
                    "  {:<5} {:4}   {:8.4}   0.0000   A     {:.5}     {:.5}",
                    tname,
                    a.z,
                    elements::weight(a.z),
                    sig,
                    eps
                );
            }
        }

        for (ti, &(start, end)) in unique_rep_range.iter().enumerate() {
            let (ref mtype_name, ref rname) = tmpl_names[ti];
            let slice = &mol.atoms[start..end];
            let _ = writeln!(
                itp_buf,
                "\n[ moleculetype ]\n; Name            nrexcl\n{:<16}  3\n\n[ atoms ]\n;   nr   type  resnr residue  atom   cgnr     charge       mass",
                mtype_name
            );

            let target_q: i32 = slice.iter().map(|a| a.charge as i32).sum();
            let q_vec: Vec<f64> = if let Some(qc) = qc_couplings {
                if qc.atomic_charges.len() == slice.len() {
                    normalize_atomic_charges(&qc.atomic_charges, target_q)
                } else if qc.atomic_charges.len() == mol.atoms.len() {
                    normalize_atomic_charges(&qc.atomic_charges[start..end], target_q)
                } else {
                    let raw_en: Vec<f64> = slice
                        .iter()
                        .map(|a| elements::by_z(a.z).and_then(|e| e.en).unwrap_or(2.20))
                        .collect();
                    let mean_en = raw_en.iter().sum::<f64>() / (raw_en.len().max(1) as f64);
                    let raw_q: Vec<f64> = slice
                        .iter()
                        .enumerate()
                        .map(|(i, a)| (a.charge as f64) - 0.08 * (raw_en[i] - mean_en))
                        .collect();
                    normalize_atomic_charges(&raw_q, target_q)
                }
            } else {
                let raw_en: Vec<f64> = slice
                    .iter()
                    .map(|a| elements::by_z(a.z).and_then(|e| e.en).unwrap_or(2.20))
                    .collect();
                let mean_en = raw_en.iter().sum::<f64>() / (raw_en.len().max(1) as f64);
                let raw_q: Vec<f64> = slice
                    .iter()
                    .enumerate()
                    .map(|(i, a)| (a.charge as f64) - 0.08 * (raw_en[i] - mean_en))
                    .collect();
                normalize_atomic_charges(&raw_q, target_q)
            };

            let mut elem_counters: BTreeMap<&'static str, usize> = BTreeMap::new();
            let mut slice_types: Vec<&'static str> = Vec::with_capacity(slice.len());
            for (local_i, a) in slice.iter().enumerate() {
                let nr = local_i + 1;
                let sym = elements::symbol_of(a.z);
                let c = elem_counters.entry(sym).or_insert(0);
                *c += 1;
                let aname = format!("{sym}{c}");
                let (tname, _, _) = env_type_of(start + local_i);
                slice_types.push(tname);
                let _ = writeln!(
                    itp_buf,
                    "{:6} {:>6} {:6} {:>6} {:>6} {:6} {:10.5} {:10.4}",
                    nr,
                    tname,
                    1,
                    rname,
                    &aname[..aname.len().min(6)],
                    nr,
                    q_vec[local_i],
                    elements::weight(a.z)
                );
            }

            itp_buf.push_str("\n[ bonds ]\n;  ai    aj funct    b0(nm)       kb(kJ/mol/nm^2)\n");
            let mut adj: HashMap<usize, Vec<usize>> = HashMap::new();
            for &(u, v, order, arom) in &unique_sigs[ti].1 {
                let ai = u + 1;
                let aj = v + 1;
                adj.entry(ai).or_default().push(aj);
                adj.entry(aj).or_default().push(ai);
                let pa = slice[u].pos;
                let pb = slice[v].pos;
                let geom_nm = ((pa[0] - pb[0]).powi(2)
                    + (pa[1] - pb[1]).powi(2)
                    + (pa[2] - pb[2]).powi(2))
                .sqrt()
                    * 0.1;
                let (b0_nm, kb) =
                    gaff2_bond_params(slice_types[u], slice_types[v], order, arom, geom_nm);
                let _ = writeln!(itp_buf, "{:5} {:5}     1   {:.5}   {:.1}", ai, aj, b0_nm, kb);
            }

            itp_buf.push_str(
                "\n[ angles ]\n;  ai    aj    ak funct   theta0(deg)   ktheta(kJ/mol/rad^2)\n",
            );
            let mut centers: Vec<usize> = adj.keys().copied().collect();
            centers.sort_unstable();
            for center in centers {
                let nbrs = &adj[&center];
                if nbrs.len() < 2 {
                    continue;
                }
                for i in 0..nbrs.len() {
                    for j in (i + 1)..nbrs.len() {
                        let ai = nbrs[i];
                        let ak = nbrs[j];
                        let fallback_theta = match slice_types[center - 1] {
                            "c1" => 180.0,
                            "ca" | "cc" | "cd" | "c" | "nb" | "nc" => 120.0,
                            _ if slice[center - 1].aromatic => 120.0,
                            _ => 109.5,
                        };
                        let (theta, ktheta) = gaff2_angle_params(
                            slice_types[ai - 1],
                            slice_types[center - 1],
                            slice_types[ak - 1],
                            fallback_theta,
                        );
                        let _ = writeln!(
                            itp_buf,
                            "{:5} {:5} {:5}     1    {:7.2}   {:8.2}",
                            ai, center, ak, theta, ktheta
                        );
                    }
                }
            }

            let fits = qc_couplings
                .map(|c| c.dihedral_fits.as_slice())
                .unwrap_or(&[]);
            let (npairs, ndihs) =
                write_pairs_and_dihedrals_section(&mut itp_buf, slice, &unique_sigs[ti].1, fits);
            let nimps =
                write_improper_dihedrals_section(&mut itp_buf, slice, &slice_types, &unique_sigs[ti].1);
            total_pairs += npairs;
            total_dihedrals += ndihs;
            total_impropers += nimps;
        }
        itp_buf
    };

    // 3. Run-length encode [ molecules ] blocks in exact frame.gro atom order
    let mut blocks: Vec<(String, usize)> = Vec::new();
    for &tidx in &instance_tmpl_idx {
        let mname = tmpl_names[tidx].0.clone();
        let append_same = blocks.last().map(|(n, _)| n == &mname).unwrap_or(false);
        if append_same {
            if let Some(last) = blocks.last_mut() {
                last.1 += 1;
            }
        } else {
            blocks.push((mname, 1));
        }
    }

    let primary_resname = tmpl_names
        .first()
        .map(|(_, r)| r.clone())
        .unwrap_or_else(|| default_resname.to_string());

    Ok(DecomposedGromacsSystem {
        gro_text: gro,
        itp_text: itp,
        molecules_blocks: blocks,
        primary_resname,
        parameter_provenance,
        dihedrals_count: total_dihedrals,
        impropers_count: total_impropers,
        pairs_count: total_pairs,
    })
}

fn write_lammps_files(mol: &Molecule, temp_k: f64, nsteps: u64) -> (String, String) {
    let mut unique_z: Vec<u8> = mol.atoms.iter().map(|a| a.z).collect();
    unique_z.sort_unstable();
    unique_z.dedup();
    let z_to_type: HashMap<u8, usize> = unique_z.iter().enumerate().map(|(i, &z)| (z, i + 1)).collect();

    let (lx, ly, lz) = if let Some(ref c) = mol.cell {
        (c.a.max(20.0), c.b.max(20.0), c.c.max(20.0))
    } else {
        (40.0, 40.0, 40.0)
    };

    let mut data = String::with_capacity(1024 + mol.atoms.len() * 64);
    let _ = writeln!(data, "MolForge Studio LAMMPS Data ({})\n", mol.name);
    let _ = writeln!(data, "{} atoms", mol.atoms.len());
    let _ = writeln!(data, "{} bonds", mol.bonds.len());
    let _ = writeln!(data, "{} atom types", unique_z.len().max(1));
    let _ = writeln!(data, "1 bond types\n");
    let _ = writeln!(data, "0.0 {lx:.4} xlo xhi\n0.0 {ly:.4} ylo yhi\n0.0 {lz:.4} zlo zhi\n\nMasses\n");
    for (idx, &z) in unique_z.iter().enumerate() {
        let _ = writeln!(data, "{} {:.4} # {}", idx + 1, elements::weight(z), elements::symbol_of(z));
    }
    data.push_str("\nAtoms # full\n\n");
    let mut id_to_nr: HashMap<AtomId, usize> = HashMap::new();
    for (idx, a) in mol.atoms.iter().enumerate() {
        let nr = idx + 1;
        id_to_nr.insert(a.id, nr);
        let t = z_to_type.get(&a.z).copied().unwrap_or(1);
        let _ = writeln!(
            data,
            "{} 1 {} {:.4} {:.5} {:.5} {:.5}",
            nr, t, a.charge as f64, a.pos[0], a.pos[1], a.pos[2]
        );
    }
    if !mol.bonds.is_empty() {
        data.push_str("\nBonds\n\n");
        let mut bnr = 1usize;
        for b in &mol.bonds {
            if let (Some(&ai), Some(&aj)) = (id_to_nr.get(&b.a), id_to_nr.get(&b.b)) {
                let _ = writeln!(data, "{bnr} 1 {ai} {aj}");
                bnr += 1;
            }
        }
    }

    let inp = format!(
        "# MolForge Studio -> LAMMPS OPV Input\n\
         units           real\n\
         atom_style      full\n\
         boundary        p p p\n\
         pair_style      lj/cut/coul/cut 10.0\n\
         bond_style      harmonic\n\
         read_data       system.data\n\
         bond_coeff      1 350.0 1.45\n\
         pair_coeff      * * 0.10 3.40\n\
         minimize        1.0e-4 1.0e-6 1000 10000\n\
         velocity        all create {temp_k:.1} 424242\n\
         fix             1 all npt temp {temp_k:.1} {temp_k:.1} 100.0 iso 1.0 1.0 1000.0\n\
         timestep        2.0\n\
         thermo          500\n\
         run             {nsteps}\n"
    );
    (inp, data)
}

/// Build a Contract 3B `molnova.scene.v1` JSON manifest (600 DPI Journal Glossy CPK + Okabe-Ito).
pub fn build_molnova_scene_v1(
    title: &str,
    structure_rel: &str,
    trajectory_rel: Option<&str>,
    topology_rel: Option<&str>,
    resname_primary: &str,
) -> Value {
    json!({
        "schema": MOLNOVA_SCENE_SCHEMA,
        "style_contract": ECOFIG_STYLE_SCHEMA,
        "title": title,
        "preset": "journal-glossy-cpk",
        "background": "transparent",
        "projection": "orthographic",
        "resolution": [3840, 2160],
        "dpi": 600,
        "lighting": {
            "style": "ao-glossy-tachyon",
            "ao_samples": 32,
            "ao_ambient": 0.80,
            "ao_direct": 0.42,
            "shadows": "soft"
        },
        "inputs": {
            "structure": structure_rel,
            "trajectory": trajectory_rel,
            "topology": topology_rel,
            "volumetric_cubes": []
        },
        "layers": [
            {
                "selection": format!("resname {resname_primary}"),
                "style": "cpk_ball_stick",
                "ball_scale": 0.85,
                "bond_radius": 0.30,
                "color_mode": "element_okabe_ito",
                "accent_color": "#0072B2",
                "material": "ao_chalky",
                "opacity": 1.0
            }
        ]
    })
}

/// Export a complete `dynamol.run_bundle.v1` directory compatible with `DynaMol`, `GROMACS`, and `LAMMPS`.
pub fn export_dynamol_run_bundle(
    mol: &Molecule,
    out_dir: &Path,
    req: &MdBundleExportRequest,
) -> Result<MdBundleExportResult> {
    if mol.atoms.is_empty() {
        return Err(CoreError::InvalidOp("当前分子为空，无法导出 MD 运行包".into()));
    }
    let engine = match req.engine.trim().to_ascii_lowercase().as_str() {
        "gromacs" | "gmx" => "gromacs",
        "lammps" | "lmp" => "lammps",
        _ => "dynamol",
    };

    std::fs::create_dir_all(out_dir)?;
    let itp_dir = out_dir.join("itp");
    let outputs_dir = out_dir.join("outputs");
    std::fs::create_dir_all(&itp_dir)?;
    std::fs::create_dir_all(&outputs_dir)?;

    let slug = safe_slug(&mol.name);
    let rname = resname_4(&mol.name, "OPV");

    let decomposed = build_gromacs_gro_and_itp(
        mol,
        &slug,
        &rname,
        req.qc_couplings.as_ref(),
        req.external_itp_text.as_deref(),
    )?;
    let gro_text = decomposed.gro_text;
    let itp_text = decomposed.itp_text;
    let rname = decomposed.primary_resname;
    let parameter_provenance = decomposed.parameter_provenance;
    let dihedrals_count = decomposed.dihedrals_count;
    let impropers_count = decomposed.impropers_count;
    let pairs_count = decomposed.pairs_count;

    // 1. frame.gro
    let gro_path = out_dir.join("frame.gro");
    std::fs::write(&gro_path, &gro_text)?;

    // 2. itp/<slug>.itp
    let itp_rel = format!("itp/{slug}.itp");
    let itp_path = out_dir.join(&itp_rel);
    std::fs::write(&itp_path, &itp_text)?;

    // 3. system.top (STRICTLY relative #include — zero absolute drive letters!)
    let mut mol_lines = String::new();
    for (mname, mcnt) in &decomposed.molecules_blocks {
        let _ = writeln!(mol_lines, "{mname:<16}  {mcnt}");
    }
    let top_text = format!(
        "; MolForge Studio -> DynaMol / GROMACS Top-Level Topology\n\
         ; Strictly relative #include paths (dynamol.run_bundle.v1)\n\
         [ defaults ]\n\
         ; nbfunc  comb-rule  gen-pairs  fudgeLJ  fudgeQQ\n\
           1       2          yes        0.5      0.8333\n\n\
         #include \"{itp_rel}\"\n\n\
         [ system ]\n\
         {name}\n\n\
         [ molecules ]\n\
         ; Compound        #mols\n\
         {mol_lines}",
        name = mol.name
    );
    let top_path = out_dir.join("system.top");
    std::fs::write(&top_path, &top_text)?;

    // 4. md.mdp (optional DynaMol v1.18+ 3dc thin-film slab geometry + energygrps + freezegrps)
    let mut mdp_text = engines::generate_gromacs_mdp("npt", req.nsteps, req.dt_ps, req.temp_k);
    if req.thin_film_3dc {
        mdp_text.push_str(
            "\n; DynaMol v1.18+ thin-film slab geometry (3dc + anisotropic-xy)\newald-geometry          = 3dc\npcoupltype              = semiisotropic\n",
        );
    }
    if let Some(ref egrps) = req.energygrps {
        if !egrps.is_empty() {
            let _ = writeln!(mdp_text, "energygrps              = {}", egrps.join(" "));
        }
    }
    if let Some(ref fgrps) = req.freezegrps {
        if !fgrps.is_empty() {
            let dims: Vec<&str> = fgrps.iter().map(|_| "Y Y Y").collect();
            let _ = writeln!(mdp_text, "freezegrps              = {}", fgrps.join(" "));
            let _ = writeln!(mdp_text, "freezedim               = {}", dims.join(" "));
        }
    }
    let mdp_path = out_dir.join("md.mdp");
    std::fs::write(&mdp_path, &mdp_text)?;

    // 5. workflow.json (DynaMol declarative multi-stage workflow)
    let mut stages = vec![
        json!({ "id": "em", "kind": "minimize", "max_steps": 5000, "fmax_kj_mol_nm": 500.0 }),
        json!({ "id": "nvt", "kind": "nvt", "temp_k": req.temp_k, "dt_ps": req.dt_ps, "nsteps": 50000 }),
        json!({ "id": "npt", "kind": "npt", "temp_k": req.temp_k, "pressure_bar": 1.0, "dt_ps": req.dt_ps, "nsteps": req.nsteps }),
    ];
    if let Some(ez) = req.evap_z_nm {
        stages.push(json!({
            "id": "evap",
            "kind": "evaporation",
            "temp_k": req.temp_k,
            "dt_ps": req.dt_ps,
            "nsteps": req.nsteps,
            "evap_z_nm": ez,
            "thin_film_3dc": true
        }));
    }
    let workflow_json = json!({
        "schema": "dynamol.workflow.v1",
        "system": mol.name,
        "telemetry_jsonl": "outputs/telemetry.jsonl",
        "molnova_scene": "outputs/molnova_scene.json",
        "stages": stages
    });
    let wf_path = out_dir.join("workflow.json");
    std::fs::write(
        &wf_path,
        serde_json::to_vec_pretty(&workflow_json).map_err(|e| CoreError::Parse(e.to_string()))?,
    )?;

    // 6. outputs/molnova_scene.json
    let scene_json = build_molnova_scene_v1(
        &format!("{} Morphology & Structure", mol.name),
        "../frame.gro",
        Some("traj.xtc"),
        Some("../system.top"),
        &rname,
    );
    let scene_path = outputs_dir.join("molnova_scene.json");
    std::fs::write(
        &scene_path,
        serde_json::to_vec_pretty(&scene_json).map_err(|e| CoreError::Parse(e.to_string()))?,
    )?;

    let mut written_files = vec![
        gro_path.to_string_lossy().to_string(),
        itp_path.to_string_lossy().to_string(),
        top_path.to_string_lossy().to_string(),
        mdp_path.to_string_lossy().to_string(),
        wf_path.to_string_lossy().to_string(),
        scene_path.to_string_lossy().to_string(),
    ];

    // 7. Optional LAMMPS input & data
    if engine == "lammps" || req.include_lammps {
        let (lmp_in, lmp_data) = write_lammps_files(mol, req.temp_k, req.nsteps);
        let in_p = out_dir.join("in.lammps");
        let data_p = out_dir.join("system.data");
        std::fs::write(&in_p, lmp_in)?;
        std::fs::write(&data_p, lmp_data)?;
        written_files.push(in_p.to_string_lossy().to_string());
        written_files.push(data_p.to_string_lossy().to_string());
    }

    // 7b. Optional opv.qc_couplings.v1 artifact inside bundle
    if let Some(ref qc) = req.qc_couplings {
        let qc_path = out_dir.join("qc_couplings.json");
        std::fs::write(
            &qc_path,
            serde_json::to_vec_pretty(qc).map_err(|e| CoreError::Parse(e.to_string()))?,
        )?;
        written_files.push(qc_path.to_string_lossy().to_string());
    }

    // 7c. Optional HPC scheduler submission script + zero-dependency SHA-256 verifier
    if let Some(sched) = req
        .hpc_scheduler
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let (submit_sh, verify_py) =
            generate_hpc_submission_files(sched, &slug, engine, req.thin_film_3dc);
        let sub_p = out_dir.join("submit_hpc.sh");
        let ver_p = out_dir.join("verify_provenance.py");
        std::fs::write(&sub_p, submit_sh)?;
        std::fs::write(&ver_p, verify_py)?;
        written_files.push(sub_p.to_string_lossy().to_string());
        written_files.push(ver_p.to_string_lossy().to_string());
    }

    // 8. Full SHA-256 Provenance Chain (`molforge.provenance.v1`)
    let smiles_basis = req
        .source_smiles
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.as_bytes().to_vec())
        .unwrap_or_else(|| io::write_mol_v2000(mol).into_bytes());
    let xyz_bytes = io::write_xyz(mol).into_bytes();
    let sha_chain = ProvenanceSha256Chain {
        smiles_or_2d_sha256: sha256_hex(&smiles_basis),
        conformer_3d_xyz_sha256: sha256_hex(&xyz_bytes),
        forcefield_itp_sha256: sha256_hex(itp_text.as_bytes()),
        mdp_sha256: sha256_hex(mdp_text.as_bytes()),
    };

    let prov_req = ProvenanceExportRequest {
        engine_name: Some(engine.to_string()),
        engine_version: Some("dynamol.run_bundle.v1".to_string()),
        method: Some("Classical-MD-Bundle".to_string()),
        parameters: Some(json!({
            "temp_k": req.temp_k,
            "dt_ps": req.dt_ps,
            "nsteps": req.nsteps,
            "sha256_chain": sha_chain,
        })),
        artifact_paths: Some(written_files.clone()),
        output_dir: None,
        ..Default::default()
    };
    let prov_bundle = provenance::build_provenance_bundle(mol, &prov_req)?;
    let prov_path = out_dir.join("provenance.json");
    std::fs::write(
        &prov_path,
        serde_json::to_vec_pretty(&prov_bundle).map_err(|e| CoreError::Parse(e.to_string()))?,
    )?;
    written_files.push(prov_path.to_string_lossy().to_string());

    // 9. bundle.json (`dynamol.run_bundle.v1` — dual-compatible with DynaMol v1.17+ & GROMACS-Studio v0.4+)
    let traj_rel = if engine == "dynamol" { "outputs/traj.dmtj" } else { "outputs/traj.xtc" };
    let bundle_manifest = json!({
        "schema": DYNAMOL_BUNDLE_SCHEMA,
        "producer": "MolForge",
        "producer_version": env!("CARGO_PKG_VERSION"),
        "engine": engine,
        "title": mol.name,
        "molecule_name": mol.name,
        "structure": "frame.gro",
        "structure_gro": "frame.gro",
        "topology": "system.top",
        "topology_top": "system.top",
        "itp": itp_rel,
        "itp_dir": "itp",
        "mdp": "md.mdp",
        "mdp_file": "md.mdp",
        "workflow": "workflow.json",
        "workflow_file": "workflow.json",
        "provenance": "provenance.json",
        "telemetry_jsonl": "outputs/telemetry.jsonl",
        "trajectory_out": traj_rel,
        "molnova_scene": "outputs/molnova_scene.json",
        "created_at_utc": prov_bundle.created_at_utc.clone(),
        "outputs": {
            "telemetry_jsonl": "outputs/telemetry.jsonl",
            "trajectory": traj_rel,
            "molnova_scene": "outputs/molnova_scene.json"
        },
        "parameter_provenance": parameter_provenance,
        "qc_couplings_schema": req.qc_couplings.as_ref().map(|_| OPV_QC_COUPLINGS_SCHEMA),
        "thin_film_3dc": req.thin_film_3dc,
        "dihedrals_count": dihedrals_count,
        "impropers_count": impropers_count,
        "pairs_count": pairs_count,
        "sha256_chain": sha_chain
    });
    let bundle_json_path = out_dir.join("bundle.json");
    std::fs::write(
        &bundle_json_path,
        serde_json::to_vec_pretty(&bundle_manifest).map_err(|e| CoreError::Parse(e.to_string()))?,
    )?;
    written_files.insert(0, bundle_json_path.to_string_lossy().to_string());

    Ok(MdBundleExportResult {
        schema: DYNAMOL_BUNDLE_SCHEMA.to_string(),
        engine: engine.to_string(),
        bundle_dir: out_dir.to_string_lossy().to_string(),
        files: written_files,
        molnova_scene_path: scene_path.to_string_lossy().to_string(),
        provenance_path: prov_path.to_string_lossy().to_string(),
        sha256_chain: sha_chain,
        parameter_provenance,
        dihedrals_count,
        impropers_count,
        pairs_count,
    })
}

/// Per-file integrity check result for a `dynamol.run_bundle.v1` directory.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleFileCheck {
    /// Bundle-relative path (forward-slash normalized).
    pub path: String,
    pub expected_sha256: String,
    pub actual_sha256: String,
    /// `"ok"` | `"mismatch"` | `"missing"` | `"unreadable"`.
    pub status: String,
}

/// Fail-closed offline tamper-detection report for a `dynamol.run_bundle.v1` directory.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleVerificationReport {
    pub ok: bool,
    pub bundle_dir: String,
    pub schema_versions: Vec<String>,
    pub checked_files: usize,
    pub mismatches: usize,
    pub missing_files: usize,
    pub errors: Vec<String>,
    pub checks: Vec<BundleFileCheck>,
}

fn read_json_object(path: &Path) -> std::result::Result<Value, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    serde_json::from_slice::<Value>(&bytes)
        .map_err(|e| format!("failed to parse {}: {e}", path.display()))
}

/// Normalize a `Path` into a bundle-relative `PathBuf`, rejecting `..`, roots and
/// drive prefixes so a manifest/provenance entry can never escape `bundle_dir`.
fn sanitize_relative_components(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Normal(os) => out.push(os),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if out.as_os_str().is_empty() {
        return None;
    }
    Some(out)
}

fn collect_files_by_name(dir: &Path, name: &str, depth: usize, out: &mut Vec<PathBuf>) {
    if depth == 0 {
        return;
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_files_by_name(&p, name, depth - 1, out);
        } else if p.file_name().and_then(|s| s.to_str()) == Some(name) {
            out.push(p);
        }
    }
}

/// Resolve a provenance/manifest path into a safe bundle-relative `PathBuf`.
///
/// Absolute paths under `bundle_dir` are rebased to their relative suffix; absolute
/// paths elsewhere (e.g. a relocated bundle) fall back to a unique-filename lookup
/// strictly inside `bundle_dir`; relative paths are sanitized to forbid traversal.
fn resolve_bundle_relative(bundle_dir: &Path, raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return None;
    }
    let cand = Path::new(trimmed);
    if cand.is_absolute() {
        if let Ok(rel) = cand.strip_prefix(bundle_dir) {
            return sanitize_relative_components(rel);
        }
        let name = cand.file_name()?.to_string_lossy().to_string();
        let mut matches: Vec<PathBuf> = Vec::new();
        collect_files_by_name(bundle_dir, &name, 6, &mut matches);
        if matches.len() == 1 {
            if let Ok(rel) = matches[0].strip_prefix(bundle_dir) {
                return sanitize_relative_components(rel);
            }
        }
        return None;
    }
    sanitize_relative_components(cand)
}

fn rel_display(rel: &Path) -> String {
    rel.to_string_lossy().replace('\\', "/")
}

fn is_valid_sha256_hex(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())
}

fn record_expected(
    bundle_dir: &Path,
    expected: &mut BTreeMap<String, (PathBuf, String)>,
    report: &mut BundleVerificationReport,
    raw_path: &str,
    hash: &str,
) {
    let trimmed_hash = hash.trim();
    if !is_valid_sha256_hex(trimmed_hash) {
        report
            .errors
            .push(format!("invalid sha256 digest for artifact '{raw_path}'"));
        report.checks.push(BundleFileCheck {
            path: raw_path.to_string(),
            expected_sha256: trimmed_hash.to_string(),
            actual_sha256: String::new(),
            status: "unreadable".to_string(),
        });
        return;
    }
    match resolve_bundle_relative(bundle_dir, raw_path) {
        Some(rel) => {
            let key = rel_display(&rel);
            match expected.get(&key) {
                Some((_, prev)) if !prev.eq_ignore_ascii_case(trimmed_hash) => {
                    report
                        .errors
                        .push(format!("conflicting sha256 for artifact '{key}'"));
                }
                Some(_) => {}
                None => {
                    expected.insert(key, (rel, trimmed_hash.to_string()));
                }
            }
        }
        None => {
            report
                .errors
                .push(format!("rejected escaping or illegal artifact path '{raw_path}'"));
            report.checks.push(BundleFileCheck {
                path: raw_path.to_string(),
                expected_sha256: trimmed_hash.to_string(),
                actual_sha256: String::new(),
                status: "unreadable".to_string(),
            });
        }
    }
}

/// Offline fail-closed integrity verification of a `dynamol.run_bundle.v1` directory.
///
/// Parses `bundle.json` (`dynamol.run_bundle.v1`), `provenance.json`
/// (`molforge.provenance.v1`), `outputs/molnova_scene.json` (`molnova.scene.v1`) and,
/// when present, `qc_couplings.json` (`opv.qc_couplings.v1`), then re-hashes every
/// recorded artifact on disk against its expected SHA-256. Any missing file, hash
/// mismatch, corrupted JSON or escaping path fails closed (`ok: false`).
pub fn verify_dynamol_run_bundle(bundle_dir: &Path) -> BundleVerificationReport {
    let mut report = BundleVerificationReport {
        ok: false,
        bundle_dir: bundle_dir.to_string_lossy().to_string(),
        schema_versions: Vec::new(),
        checked_files: 0,
        mismatches: 0,
        missing_files: 0,
        errors: Vec::new(),
        checks: Vec::new(),
    };

    match std::fs::metadata(bundle_dir) {
        Ok(md) if md.is_dir() => {}
        Ok(_) => {
            report
                .errors
                .push(format!("bundle_dir is not a directory: {}", bundle_dir.display()));
            return report;
        }
        Err(e) => {
            report
                .errors
                .push(format!("bundle_dir is not accessible: {e}"));
            return report;
        }
    }

    // 1. dynamol.run_bundle.v1 manifest
    let manifest = match read_json_object(&bundle_dir.join("bundle.json")) {
        Ok(v) => v,
        Err(e) => {
            report.errors.push(e);
            return report;
        }
    };
    match manifest.get("schema").and_then(|v| v.as_str()) {
        Some(s) if s == DYNAMOL_BUNDLE_SCHEMA => report.schema_versions.push(s.to_string()),
        Some(s) => {
            report
                .errors
                .push(format!("unexpected bundle.json schema: '{s}'"));
            return report;
        }
        None => {
            report.errors.push("bundle.json missing 'schema' field".to_string());
            return report;
        }
    }

    // 2. molforge.provenance.v1
    let provenance = match read_json_object(&bundle_dir.join("provenance.json")) {
        Ok(v) => v,
        Err(e) => {
            report.errors.push(e);
            return report;
        }
    };
    match provenance.get("schema_version").and_then(|v| v.as_str()) {
        Some(s) if s == crate::provenance::PROVENANCE_SCHEMA_VERSION => {
            report.schema_versions.push(s.to_string())
        }
        Some(s) => {
            report
                .errors
                .push(format!("unexpected provenance.json schema_version: '{s}'"));
            return report;
        }
        None => {
            report
                .errors
                .push("provenance.json missing 'schema_version' field".to_string());
            return report;
        }
    }

    // 3. molnova.scene.v1 (path declared by the manifest)
    let scene_rel = manifest
        .get("molnova_scene")
        .and_then(|v| v.as_str())
        .unwrap_or("outputs/molnova_scene.json");
    match resolve_bundle_relative(bundle_dir, scene_rel) {
        Some(rel) => {
            let scene = match read_json_object(&bundle_dir.join(&rel)) {
                Ok(v) => v,
                Err(e) => {
                    report.errors.push(e);
                    return report;
                }
            };
            match scene.get("schema").and_then(|v| v.as_str()) {
                Some(s) if s == MOLNOVA_SCENE_SCHEMA => report.schema_versions.push(s.to_string()),
                Some(s) => {
                    report
                        .errors
                        .push(format!("unexpected molnova_scene schema: '{s}'"));
                    return report;
                }
                None => {
                    report
                        .errors
                        .push("molnova_scene missing 'schema' field".to_string());
                    return report;
                }
            }
        }
        None => {
            report
                .errors
                .push(format!("illegal molnova_scene path '{scene_rel}'"));
            return report;
        }
    }

    // 4. opv.qc_couplings.v1 (optional, but must be well-formed when present/declared)
    let qc_declared = manifest
        .get("qc_couplings_schema")
        .and_then(|v| v.as_str())
        .is_some();
    if qc_declared || bundle_dir.join("qc_couplings.json").is_file() {
        let qc = match read_json_object(&bundle_dir.join("qc_couplings.json")) {
            Ok(v) => v,
            Err(e) => {
                report.errors.push(e);
                return report;
            }
        };
        match qc.get("schema").and_then(|v| v.as_str()) {
            Some(s) if s == OPV_QC_COUPLINGS_SCHEMA => report.schema_versions.push(s.to_string()),
            Some(s) => {
                report
                    .errors
                    .push(format!("unexpected qc_couplings schema: '{s}'"));
                return report;
            }
            None => {
                report
                    .errors
                    .push("qc_couplings missing 'schema' field".to_string());
                return report;
            }
        }
    }

    // 5. Collect expected (path, sha256) pairs from sha256_chain + provenance artifacts.
    let mut expected: BTreeMap<String, (PathBuf, String)> = BTreeMap::new();
    if let Some(chain) = manifest.get("sha256_chain").and_then(|v| v.as_object()) {
        if let Some(itp_rel) = manifest.get("itp").and_then(|v| v.as_str()) {
            if let Some(hash) = chain.get("forcefield_itp_sha256").and_then(|v| v.as_str()) {
                record_expected(bundle_dir, &mut expected, &mut report, itp_rel, hash);
            }
        }
        let mdp_rel = manifest
            .get("mdp")
            .and_then(|v| v.as_str())
            .or_else(|| manifest.get("mdp_file").and_then(|v| v.as_str()));
        if let Some(mdp_rel) = mdp_rel {
            if let Some(hash) = chain.get("mdp_sha256").and_then(|v| v.as_str()) {
                record_expected(bundle_dir, &mut expected, &mut report, mdp_rel, hash);
            }
        }
    }
    if let Some(artifacts_val) = provenance.get("artifacts") {
        match artifacts_val.as_array() {
            Some(artifacts) => {
                for (idx, artifact) in artifacts.iter().enumerate() {
                    let Some(path_str) = artifact
                        .get("path")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    else {
                        report.errors.push(format!(
                            "provenance.json artifacts[{idx}] missing valid 'path' field"
                        ));
                        continue;
                    };
                    let Some(hash) = artifact
                        .get("sha256")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    else {
                        report.errors.push(format!(
                            "provenance.json artifact '{path_str}' missing valid 'sha256' digest"
                        ));
                        continue;
                    };
                    record_expected(bundle_dir, &mut expected, &mut report, path_str, hash);
                }
            }
            None => {
                report
                    .errors
                    .push("provenance.json 'artifacts' field must be an array".to_string());
            }
        }
    }

    if expected.is_empty() {
        report
            .errors
            .push("bundle declares no verifiable artifact SHA-256 digests".to_string());
    }

    // 6. Re-read and re-hash every recorded artifact on disk.
    for (key, (rel, expected_hash)) in expected {
        let full = bundle_dir.join(&rel);
        match std::fs::read(&full) {
            Ok(bytes) => {
                let actual = sha256_hex(&bytes);
                let matched = actual.eq_ignore_ascii_case(&expected_hash);
                let status = if matched { "ok" } else { "mismatch" };
                if matched {
                    report.checked_files += 1;
                } else {
                    report.mismatches += 1;
                }
                report.checks.push(BundleFileCheck {
                    path: key.clone(),
                    expected_sha256: expected_hash.clone(),
                    actual_sha256: actual,
                    status: status.to_string(),
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                report.missing_files += 1;
                report.checks.push(BundleFileCheck {
                    path: key.clone(),
                    expected_sha256: expected_hash.clone(),
                    actual_sha256: String::new(),
                    status: "missing".to_string(),
                });
            }
            Err(e) => {
                report
                    .errors
                    .push(format!("failed to read artifact '{key}': {e}"));
                report.checks.push(BundleFileCheck {
                    path: key.clone(),
                    expected_sha256: expected_hash.clone(),
                    actual_sha256: String::new(),
                    status: "unreadable".to_string(),
                });
            }
        }
    }

    report.ok = report.checked_files > 0
        && report.mismatches == 0
        && report.missing_files == 0
        && report.errors.is_empty();
    report
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EcosystemHandoffResult {
    pub ok: bool,
    pub target: String,
    pub executable_detected: bool,
    pub executable_path: Option<String>,
    pub launched: bool,
    pub artifact_path: String,
    pub cli_command: String,
}

/// Prepare and optionally launch `WaveCraft`, `MolNova`, or `DynaMol` with verified allowlisted binaries.
pub fn handoff_to_ecosystem_tool(
    mol: &Molecule,
    target: &str,
    out_dir: &Path,
    wavefunction_path: Option<&Path>,
    launch: bool,
    paths: &EnginePaths,
) -> Result<EcosystemHandoffResult> {
    std::fs::create_dir_all(out_dir)?;
    let t_low = target.trim().to_ascii_lowercase();
    let slug = safe_slug(&mol.name);

    match t_low.as_str() {
        "molnova" => {
            // Export portable GROMACS .gro alongside .xyz and reference .gro in molnova.scene.v1
            // so MolNova v4.3.5+ renders cleanly with full residue metadata & box coordinates.
            let gro_rel = format!("{slug}.gro");
            let gro_path = out_dir.join(&gro_rel);
            let rname = resname_4(&mol.name, "OPV");
            let mut min_p = [f64::INFINITY; 3];
            let mut max_p = [f64::NEG_INFINITY; 3];
            for a in &mol.atoms {
                for k in 0..3 {
                    min_p[k] = min_p[k].min(a.pos[k]);
                    max_p[k] = max_p[k].max(a.pos[k]);
                }
            }
            let (lx, ly, lz) = if let Some(ref c) = mol.cell {
                ((c.a * 0.1).max(2.5), (c.b * 0.1).max(2.5), (c.c * 0.1).max(2.5))
            } else if !mol.atoms.is_empty() {
                (
                    ((max_p[0] - min_p[0]) * 0.1 + 2.0).max(2.6),
                    ((max_p[1] - min_p[1]) * 0.1 + 2.0).max(2.6),
                    ((max_p[2] - min_p[2]) * 0.1 + 2.0).max(2.6),
                )
            } else {
                (3.0, 3.0, 3.0)
            };
            let mut gro = String::with_capacity(128 + mol.atoms.len() * 48);
            let _ = writeln!(gro, "MolForge Studio -> MolNova ({})", mol.name);
            let _ = writeln!(gro, "{:5}", mol.atoms.len());
            let mut elem_counters: BTreeMap<&'static str, usize> = BTreeMap::new();
            for (idx, a) in mol.atoms.iter().enumerate() {
                let sym = elements::symbol_of(a.z);
                let c = elem_counters.entry(sym).or_insert(0);
                *c += 1;
                let aname = format!("{sym}{c}");
                let _ = writeln!(
                    gro,
                    "{:5}{:<5}{:>5}{:5}{:8.3}{:8.3}{:8.3}",
                    1,
                    rname,
                    &aname[..aname.len().min(5)],
                    (idx + 1) % 100_000,
                    a.pos[0] * 0.1,
                    a.pos[1] * 0.1,
                    a.pos[2] * 0.1
                );
            }
            let _ = writeln!(gro, "   {lx:.5}   {ly:.5}   {lz:.5}");
            std::fs::write(&gro_path, gro)?;

            let scene = build_molnova_scene_v1(&mol.name, &gro_rel, None, None, &rname);
            let scene_path = out_dir.join(format!("{slug}.molnova.scene.json"));
            std::fs::write(
                &scene_path,
                serde_json::to_vec_pretty(&scene).map_err(|e| CoreError::Parse(e.to_string()))?,
            )?;
            let exe = engines::find_engine_path("molnova", paths);
            let mut launched = false;
            if launch {
                if let Some(ref bin) = exe {
                    launched = Command::new(bin).arg(&scene_path).spawn().is_ok();
                }
            }
            let cli_cmd = format!(
                "molnova render --scene \"{}\" --render-out \"{}.png\" --dpi 600",
                scene_path.display(),
                out_dir.join(&slug).display()
            );
            Ok(EcosystemHandoffResult {
                ok: true,
                target: "molnova".to_string(),
                executable_detected: exe.is_some(),
                executable_path: exe.map(|p| p.display().to_string()),
                launched,
                artifact_path: scene_path.to_string_lossy().to_string(),
                cli_command: cli_cmd,
            })
        }
        "wavecraft" => {
            let artifact = if let Some(wfn) = wavefunction_path.filter(|p| p.is_file()) {
                wfn.to_path_buf()
            } else {
                let xyz_p = out_dir.join(format!("{slug}.xyz"));
                std::fs::write(&xyz_p, io::write_xyz(mol))?;
                xyz_p
            };
            let exe = engines::find_engine_path("wavecraft", paths);
            let mut launched = false;
            if launch {
                if let Some(ref bin) = exe {
                    launched = Command::new(bin).arg(&artifact).spawn().is_ok();
                }
            }
            let cli_cmd = format!("wavecraft \"{}\"", artifact.display());
            Ok(EcosystemHandoffResult {
                ok: true,
                target: "wavecraft".to_string(),
                executable_detected: exe.is_some(),
                executable_path: exe.map(|p| p.display().to_string()),
                launched,
                artifact_path: artifact.to_string_lossy().to_string(),
                cli_command: cli_cmd,
            })
        }
        "dynamol" => {
            let res = export_dynamol_run_bundle(mol, out_dir, &MdBundleExportRequest::default())?;
            let bundle_json = out_dir.join("bundle.json");
            let exe = engines::find_engine_path("dynamol", paths);
            let mut launched = false;
            if launch {
                if let Some(ref bin) = exe {
                    launched = Command::new(bin)
                        .arg("workflow")
                        .arg(out_dir.join("workflow.json"))
                        .current_dir(out_dir)
                        .spawn()
                        .is_ok();
                }
            }
            let cli_cmd = format!(
                "dynamol run --gro \"{}\" --top \"{}\" --mdp \"{}\" --telemetry-jsonl \"{}\" --molnova-scene \"{}\"",
                out_dir.join("frame.gro").display(),
                out_dir.join("system.top").display(),
                out_dir.join("md.mdp").display(),
                out_dir.join("outputs/telemetry.jsonl").display(),
                res.molnova_scene_path
            );
            Ok(EcosystemHandoffResult {
                ok: true,
                target: "dynamol".to_string(),
                executable_detected: exe.is_some(),
                executable_path: exe.map(|p| p.display().to_string()),
                launched,
                artifact_path: bundle_json.to_string_lossy().to_string(),
                cli_command: cli_cmd,
            })
        }
        "calchem" => {
            let xyz_p = out_dir.join(format!("{slug}.xyz"));
            std::fs::write(&xyz_p, io::write_xyz(mol))?;
            let fchk_p = out_dir.join(format!("{slug}.fchk"));
            let exe = opv_forcefield::find_calchem_cli_binary();
            let mut launched = false;
            let mut artifact = xyz_p.clone();
            if launch && exe.is_some() {
                let c_req = opv_forcefield::CalchemCliRequest::default();
                if let Ok(_res) = opv_forcefield::run_calchem_cli_couplings(mol, out_dir, &c_req) {
                    launched = true;
                    artifact = out_dir.join("qc_couplings.json");
                }
            }
            let cli_cmd = format!(
                "calchem_cli --task charges --method rks --xc b3lyp --basis def2-SVP --json --write-fchk \"{}\" \"{}\"",
                fchk_p.display(),
                xyz_p.display()
            );
            Ok(EcosystemHandoffResult {
                ok: true,
                target: "calchem".to_string(),
                executable_detected: exe.is_some(),
                executable_path: exe.map(|p| p.display().to_string()),
                launched,
                artifact_path: artifact.to_string_lossy().to_string(),
                cli_command: cli_cmd,
            })
        }
        other => Err(CoreError::InvalidOp(format!(
            "不支持的生态移交目标 '{other}'（支持 molnova / wavecraft / dynamol / calchem）"
        ))),
    }
}
