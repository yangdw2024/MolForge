//! Standard Scientific Job Provenance Bundle (`molforge.provenance.v1`).
//!
//! Describes structure + input parameters + engine version + output metrics +
//! associated artifacts (`.log` / `.fchk` / `.cube` / `.xtc`) in one verifiable
//! JSON manifest so `MolNova`, `WaveCraft`, and `gaussian-dsh-plugin` can open
//! MolForge outputs with zero format glue.

use crate::chemistry::{validate_chemistry, ChemistryValidationReport};
use crate::io;
use crate::model::Molecule;
use crate::summary;
use crate::{CoreError, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub const PROVENANCE_SCHEMA_VERSION: &str = "molforge.provenance.v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProvenanceStructure {
    pub name: String,
    pub formula: String,
    pub num_atoms: usize,
    pub num_bonds: usize,
    pub charge: i32,
    pub multiplicity: u32,
    pub has_3d: bool,
    pub xyz_sha256: String,
    pub xyz: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProvenanceEngine {
    pub name: String,
    pub version: String,
    pub executable: Option<String>,
    pub method: Option<String>,
    pub basis: Option<String>,
    pub keywords: Option<String>,
    pub parameters: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProvenanceMetrics {
    pub energy_hartree: Option<f64>,
    pub homo_ev: Option<f64>,
    pub lumo_ev: Option<f64>,
    pub gap_ev: Option<f64>,
    pub dipole_debye: Option<f64>,
    pub mpp_angstrom: Option<f64>,
    pub sdp_angstrom: Option<f64>,
    pub converged: Option<bool>,
    pub extra: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProvenanceArtifact {
    pub role: String,
    pub path: String,
    pub format: String,
    pub size_bytes: Option<u64>,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProvenanceHandoff {
    pub molnova: Value,
    pub wavecraft: Value,
    pub gaussian_dsh_plugin: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProvenanceBundle {
    pub schema_version: String,
    pub bundle_id: String,
    pub created_at_utc: String,
    pub molforge_version: String,
    pub structure: ProvenanceStructure,
    pub chemistry_validation: ChemistryValidationReport,
    pub engine: ProvenanceEngine,
    pub metrics: ProvenanceMetrics,
    pub artifacts: Vec<ProvenanceArtifact>,
    pub handoff: ProvenanceHandoff,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProvenanceExportRequest {
    pub engine_name: Option<String>,
    pub engine_version: Option<String>,
    pub executable: Option<String>,
    pub method: Option<String>,
    pub basis: Option<String>,
    pub keywords: Option<String>,
    pub parameters: Option<Value>,
    pub metrics: Option<ProvenanceMetrics>,
    pub artifact_paths: Option<Vec<String>>,
    pub output_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProvenanceExportResult {
    pub ok: bool,
    pub bundle: ProvenanceBundle,
    pub manifest_path: Option<String>,
    pub structure_xyz_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProvenanceValidationResult {
    pub valid: bool,
    pub schema_version: Option<String>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

fn utc_timestamp_iso() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("unix:{secs}")
}

fn classify_artifact(path: &str) -> (&'static str, String) {
    let lower = path.to_ascii_lowercase();
    let ext = Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let role = if lower.ends_with(".log") || lower.ends_with(".out") {
        "log"
    } else if lower.ends_with(".fchk") || lower.ends_with(".fch") || lower.ends_with(".chk") {
        "checkpoint"
    } else if lower.ends_with(".cub") || lower.ends_with(".cube") {
        "cube"
    } else if lower.ends_with(".xtc") || lower.ends_with(".trr") || lower.ends_with(".dcd") {
        "trajectory"
    } else if lower.ends_with(".gjf") || lower.ends_with(".com") || lower.ends_with(".inp") || lower.ends_with(".mdp") {
        "input"
    } else if lower.ends_with(".mforge") || lower.ends_with(".zip") {
        "archive"
    } else if lower.ends_with(".xyz") || lower.ends_with(".pdb") || lower.ends_with(".mol2") || lower.ends_with(".sdf") || lower.ends_with(".gro") {
        "structure"
    } else {
        "other"
    };
    (role, ext)
}

fn hill_formula(mol: &Molecule) -> String {
    let mut counts: std::collections::BTreeMap<&'static str, usize> = std::collections::BTreeMap::new();
    for a in &mol.atoms {
        *counts.entry(a.symbol()).or_insert(0) += 1;
    }
    let mut out = String::new();
    let push_sym = |out: &mut String, sym: &str, c: usize| {
        out.push_str(sym);
        if c > 1 {
            out.push_str(&c.to_string());
        }
    };
    if let Some(c) = counts.remove("C") {
        push_sym(&mut out, "C", c);
        if let Some(h) = counts.remove("H") {
            push_sym(&mut out, "H", h);
        }
    }
    for (sym, c) in counts {
        push_sym(&mut out, sym, c);
    }
    out
}

/// Build an in-memory `molforge.provenance.v1` bundle from the active `Molecule` and optional job metadata.
pub fn build_provenance_bundle(mol: &Molecule, req: &ProvenanceExportRequest) -> Result<ProvenanceBundle> {
    if mol.atoms.is_empty() {
        return Err(CoreError::InvalidOp("cannot build provenance bundle for empty molecule".into()));
    }
    let xyz = io::write_xyz(mol);
    let xyz_sha256 = sha256_hex(xyz.as_bytes());
    let formula = hill_formula(mol);
    let chem_val = validate_chemistry(mol);
    let planarity = summary::compute_planarity(mol).ok();

    let mut metrics = req.metrics.clone().unwrap_or_default();
    if metrics.mpp_angstrom.is_none() {
        metrics.mpp_angstrom = planarity.as_ref().map(|p| p.mpp_angstrom);
    }
    if metrics.sdp_angstrom.is_none() {
        metrics.sdp_angstrom = planarity.as_ref().map(|p| p.sdp_angstrom);
    }
    if metrics.extra.is_null() {
        metrics.extra = json!({});
    }

    let mut artifacts = Vec::new();
    let mut primary_structure: Option<String> = None;
    let mut primary_trajectory: Option<String> = None;
    let mut primary_fchk: Option<String> = None;
    let mut primary_cube: Option<String> = None;
    let mut primary_log: Option<String> = None;

    if let Some(paths) = &req.artifact_paths {
        for raw_p in paths {
            let trimmed = raw_p.trim();
            if trimmed.is_empty() {
                continue;
            }
            let (role, fmt) = classify_artifact(trimmed);
            let p = Path::new(trimmed);
            let (size_bytes, sha256) = match std::fs::read(p) {
                Ok(bytes) => (Some(bytes.len() as u64), Some(sha256_hex(&bytes))),
                Err(_) => (None, None),
            };
            match role {
                "structure" if primary_structure.is_none() => primary_structure = Some(trimmed.to_string()),
                "trajectory" if primary_trajectory.is_none() => primary_trajectory = Some(trimmed.to_string()),
                "checkpoint" if primary_fchk.is_none() => primary_fchk = Some(trimmed.to_string()),
                "cube" if primary_cube.is_none() => primary_cube = Some(trimmed.to_string()),
                "log" if primary_log.is_none() => primary_log = Some(trimmed.to_string()),
                _ => {}
            }
            artifacts.push(ProvenanceArtifact {
                role: role.to_string(),
                path: trimmed.to_string(),
                format: fmt,
                size_bytes,
                sha256,
            });
        }
    }

    let bundle_id = format!("mf-prov-{}", &xyz_sha256[..12]);
    let handoff = ProvenanceHandoff {
        molnova: json!({
            "compatible": true,
            "structure_format": "xyz",
            "structure_path": primary_structure,
            "trajectory_path": primary_trajectory,
        }),
        wavecraft: json!({
            "compatible": primary_fchk.is_some() || primary_cube.is_some(),
            "checkpoint_path": primary_fchk,
            "cube_path": primary_cube,
        }),
        gaussian_dsh_plugin: json!({
            "compatible": true,
            "log_path": primary_log,
            "checkpoint_path": primary_fchk,
            "charge": chem_val.charge,
            "multiplicity": chem_val.multiplicity,
        }),
    };

    Ok(ProvenanceBundle {
        schema_version: PROVENANCE_SCHEMA_VERSION.to_string(),
        bundle_id,
        created_at_utc: utc_timestamp_iso(),
        molforge_version: env!("CARGO_PKG_VERSION").to_string(),
        structure: ProvenanceStructure {
            name: mol.name.clone(),
            formula,
            num_atoms: mol.atoms.len(),
            num_bonds: mol.bonds.len(),
            charge: chem_val.charge,
            multiplicity: chem_val.multiplicity,
            has_3d: mol.has_3d,
            xyz_sha256,
            xyz,
        },
        chemistry_validation: chem_val,
        engine: ProvenanceEngine {
            name: req.engine_name.clone().unwrap_or_else(|| "molforge-core".to_string()),
            version: req
                .engine_version
                .clone()
                .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string()),
            executable: req.executable.clone(),
            method: req.method.clone(),
            basis: req.basis.clone(),
            keywords: req.keywords.clone(),
            parameters: req.parameters.clone().unwrap_or_else(|| json!({})),
        },
        metrics,
        artifacts,
        handoff,
    })
}

/// Export a provenance bundle to `output_dir` (writing `<slug>.provenance.json` and `<slug>.xyz`).
pub fn export_provenance_bundle(
    mol: &Molecule,
    req: &ProvenanceExportRequest,
) -> Result<ProvenanceExportResult> {
    let mut bundle = build_provenance_bundle(mol, req)?;
    let (manifest_path, structure_xyz_path) = if let Some(dir) = req
        .output_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let out_dir = Path::new(dir);
        std::fs::create_dir_all(out_dir)?;
        let slug: String = mol
            .name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        let slug = if slug.is_empty() { "molecule".to_string() } else { slug };
        let xyz_file = out_dir.join(format!("{slug}.xyz"));
        std::fs::write(&xyz_file, &bundle.structure.xyz)?;
        bundle.artifacts.insert(
            0,
            ProvenanceArtifact {
                role: "structure".to_string(),
                path: xyz_file.display().to_string(),
                format: "xyz".to_string(),
                size_bytes: Some(bundle.structure.xyz.len() as u64),
                sha256: Some(bundle.structure.xyz_sha256.clone()),
            },
        );
        let manifest_file = out_dir.join(format!("{slug}.provenance.json"));
        let json_text = serde_json::to_string_pretty(&bundle)
            .map_err(|e| CoreError::Parse(format!("serialize provenance bundle failed: {e}")))?;
        std::fs::write(&manifest_file, json_text)?;
        (
            Some(manifest_file.display().to_string()),
            Some(xyz_file.display().to_string()),
        )
    } else {
        (None, None)
    };

    Ok(ProvenanceExportResult {
        ok: true,
        bundle,
        manifest_path,
        structure_xyz_path,
    })
}

/// Validate a JSON payload against the `molforge.provenance.v1` contract.
pub fn validate_provenance_bundle(val: &Value) -> ProvenanceValidationResult {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    let schema_ver = val
        .get("schema_version")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    if schema_ver.as_deref() != Some(PROVENANCE_SCHEMA_VERSION) {
        errors.push(format!(
            "schema_version must be '{PROVENANCE_SCHEMA_VERSION}', got {:?}",
            schema_ver
        ));
    }

    for req_key in [
        "bundle_id",
        "created_at_utc",
        "molforge_version",
        "structure",
        "engine",
        "metrics",
        "artifacts",
        "handoff",
    ] {
        if val.get(req_key).is_none() {
            errors.push(format!("missing required top-level field '{req_key}'"));
        }
    }

    if let Some(st) = val.get("structure") {
        let sha = st.get("xyz_sha256").and_then(|v| v.as_str()).unwrap_or("");
        if sha.len() != 64 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
            errors.push("structure.xyz_sha256 must be a 64-character hex SHA-256 digest".into());
        }
        if st.get("num_atoms").and_then(|v| v.as_u64()).unwrap_or(0) == 0 {
            errors.push("structure.num_atoms must be >= 1".into());
        }
    }

    if let Some(arr) = val.get("artifacts").and_then(|v| v.as_array()) {
        for (i, item) in arr.iter().enumerate() {
            if item.get("role").and_then(|v| v.as_str()).is_none()
                || item.get("path").and_then(|v| v.as_str()).is_none()
            {
                errors.push(format!("artifacts[{i}] missing required 'role' or 'path'"));
            }
            if item.get("sha256").and_then(|v| v.as_str()).is_none() {
                warnings.push(format!("artifacts[{i}] has no sha256 digest (file may not exist locally)"));
            }
        }
    }

    ProvenanceValidationResult {
        valid: errors.is_empty(),
        schema_version: schema_ver,
        errors,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::build_preset;

    #[test]
    fn provenance_bundle_builds_and_validates() {
        let mol = build_preset("benzene").unwrap();
        let req = ProvenanceExportRequest {
            engine_name: Some("gaussian".into()),
            engine_version: Some("g16-C.01".into()),
            method: Some("B3LYP".into()),
            basis: Some("6-31G(d)".into()),
            artifact_paths: Some(vec!["sample.log".into(), "sample.fchk".into()]),
            ..Default::default()
        };
        let bundle = build_provenance_bundle(&mol, &req).unwrap();
        assert_eq!(bundle.schema_version, PROVENANCE_SCHEMA_VERSION);
        assert_eq!(bundle.structure.num_atoms, mol.atoms.len());
        assert!(bundle.chemistry_validation.valid);
        assert_eq!(bundle.handoff.wavecraft["compatible"], json!(true));
        let val = serde_json::to_value(&bundle).unwrap();
        let check = validate_provenance_bundle(&val);
        assert!(check.valid, "validation errors: {:?}", check.errors);
    }
}
