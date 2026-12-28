//! Optional zero-hardcoding bridge between MolForge Studio and `OSC_AI_Lake` / `OSC_Molecules_Hub`.
//!
//! Discovery strictly uses environment variables (`OSC_LAKE_DIR`, `OSC_HUB_DIR`) or explicit
//! runtime overrides — ZERO hardcoded machine drive paths (GATE-02).
//! When unconfigured (e.g. clean-room CI or fresh install), degrades gracefully to a small
//! built-in published OPV reference catalog so the UI never fails.

use crate::opv_ecosystem::{import_opv_molecule_v1, OpvMoleculeV1, VisualVerifyReport};
use crate::{CoreError, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LakeMoleculeSummary {
    pub mol_id: String,
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub inchikey: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub is_polymer: bool,
    #[serde(default)]
    pub polymer_class: String,
    #[serde(default)]
    pub formula: String,
    #[serde(default)]
    pub mw: Option<f64>,
    #[serde(default)]
    pub heavy_atoms: usize,
    #[serde(default)]
    pub confidence_tier: String,
    #[serde(default)]
    pub smiles: String,
    #[serde(default)]
    pub repeat_unit_smiles: String,
    #[serde(default)]
    pub has_xyz_3d: bool,
    #[serde(default)]
    pub opv_v1_relpath: String,
    #[serde(default)]
    pub l3_xtb: Value,
    #[serde(default)]
    pub device_count: usize,
    #[serde(default)]
    pub doi_count: usize,
    #[serde(default)]
    pub best_pce_pct: Option<f64>,
    #[serde(default)]
    pub median_pce_pct: Option<f64>,
    #[serde(default)]
    pub best_doi: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct HubCatalogFile {
    #[serde(default)]
    pub total_molecules: usize,
    #[serde(default)]
    pub items: Vec<LakeMoleculeSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LakeStatus {
    pub configured: bool,
    pub mode: String,
    pub hub_molecules: usize,
    pub screening_ready: bool,
    pub screening_meta: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LakeSearchResult {
    pub configured: bool,
    pub mode: String,
    pub total_hub: usize,
    pub matched: usize,
    pub items: Vec<LakeMoleculeSummary>,
}

pub fn resolve_lake_dir() -> Option<PathBuf> {
    std::env::var("OSC_LAKE_DIR")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
}

pub fn resolve_hub_dir(lake_dir: Option<&Path>) -> Option<PathBuf> {
    if let Ok(raw) = std::env::var("OSC_HUB_DIR") {
        let p = PathBuf::from(raw.trim());
        if !raw.trim().is_empty() && p.is_dir() {
            return Some(p);
        }
    }
    if let Some(ld) = lake_dir {
        if let Some(parent) = ld.parent() {
            let sibling = parent.join("OSC_Molecules_Hub");
            if sibling.is_dir() {
                return Some(sibling);
            }
        }
        let nested = ld.join("OSC_Molecules_Hub");
        if nested.is_dir() {
            return Some(nested);
        }
    }
    None
}

fn builtin_starter_catalog() -> Vec<LakeMoleculeSummary> {
    vec![
        LakeMoleculeSummary {
            mol_id: "STARTER_PM6".into(),
            name: "PM6".into(),
            aliases: vec!["PBDB-TF".into(), "PBDB-T-2F".into()],
            inchikey: "WQNCEGHHWIRIPY-UHFFFAOYSA-N".into(),
            role: "donor".into(),
            is_polymer: true,
            polymer_class: "alternating_copolymer".into(),
            formula: "C70H82F2O2S8".into(),
            mw: Some(1249.96),
            heavy_atoms: 82,
            confidence_tier: "TIER_A".into(),
            smiles: "CCCCC(CC)Cc1sc(-c2c3cc(-c4ccc(-c5sc(-c6ccc(C)s6)c6c(=O)c7sc(CC(CC)CCCC)cc7c(=O)c56)s4)sc3c(-c3ccc(F)c(CC(CC)CCCC)s3)c3sc(C)cc23)cc1F".into(),
            repeat_unit_smiles: "CCCCC(CC)Cc1sc(-c2c3cc(-c4ccc(-c5sc(-c6ccc(C)s6)c6c(=O)c7sc(CC(CC)CCCC)cc7c(=O)c56)s4)sc3c(-c3ccc(F)c(CC(CC)CCCC)s3)c3sc(C)cc23)cc1F".into(),
            has_xyz_3d: false,
            opv_v1_relpath: String::new(),
            l3_xtb: json!({"HOMO_eV": -9.873, "LUMO_eV": -8.296, "gap_eV": 1.578, "dipole_D": 2.859}),
            device_count: 6761,
            doi_count: 900,
            best_pce_pct: Some(20.5),
            median_pce_pct: Some(16.8),
            best_doi: "10.1016/j.joule.2019.01.004".into(),
        },
        LakeMoleculeSummary {
            mol_id: "STARTER_Y6".into(),
            name: "Y6".into(),
            aliases: vec!["BTP-4F".into(), "BTPTT-4F".into()],
            inchikey: "XJRVXAOYOOOQLU-LAGONYLDSA-N".into(),
            role: "acceptor".into(),
            is_polymer: false,
            polymer_class: "small_molecule".into(),
            formula: "C82H86F4N8O2S5".into(),
            mw: Some(1451.97),
            heavy_atoms: 101,
            confidence_tier: "TIER_A".into(),
            smiles: "CCCCCCCCCCCc1c(/C=C2\\C(=O)c3cc(F)c(F)cc3C2=C(C#N)C#N)sc2c1sc1c3nsnc3c3c4sc(CCCCCCCCCCC)c(/C=C5\\C(=O)c6cc(F)c(F)cc6C5=C(C#N)C#N)c4n(CC(CC)CCCC)c3c2n1CC(CC)CCCC".into(),
            repeat_unit_smiles: String::new(),
            has_xyz_3d: false,
            opv_v1_relpath: String::new(),
            l3_xtb: json!({"HOMO_eV": -10.192, "LUMO_eV": -9.575, "gap_eV": 0.617, "dipole_D": 5.972}),
            device_count: 2563,
            doi_count: 500,
            best_pce_pct: Some(18.5),
            median_pce_pct: Some(15.7),
            best_doi: "10.1016/j.joule.2019.01.004".into(),
        },
        LakeMoleculeSummary {
            mol_id: "STARTER_IT4F".into(),
            name: "IT-4F".into(),
            aliases: vec!["ITIC-4F".into()],
            inchikey: String::new(),
            role: "acceptor".into(),
            is_polymer: false,
            polymer_class: "small_molecule".into(),
            formula: "C94H78F4N4O2S4".into(),
            mw: Some(1499.93),
            heavy_atoms: 108,
            confidence_tier: "TIER_A".into(),
            smiles: "CCCCCCc1ccc(C2(c3ccc(CCCCCC)cc3)c3cc4c(cc3-c3sc(/C=C5\\C(=O)c6cc(F)c(F)cc6C5=C(C#N)C#N)cc32)C(c2ccc(CCCCCC)cc2)(c2ccc(CCCCCC)cc2)c2cc(/C=C3\\C(=O)c5cc(F)c(F)cc5C3=C(C#N)C#N)sc2-4)cc1".into(),
            repeat_unit_smiles: String::new(),
            has_xyz_3d: false,
            opv_v1_relpath: String::new(),
            l3_xtb: json!({}),
            device_count: 350,
            doi_count: 110,
            best_pce_pct: Some(14.7),
            median_pce_pct: Some(13.0),
            best_doi: "10.1021/jacs.7b02677".into(),
        },
    ]
}

fn read_hub_catalog(hub_dir: &Path) -> Result<HubCatalogFile> {
    let cat_path = hub_dir.join("opv_v1_catalog.json");
    let raw = std::fs::read_to_string(&cat_path).map_err(CoreError::Io)?;
    serde_json::from_str(&raw)
        .map_err(|e| CoreError::Parse(format!("invalid opv_v1_catalog.json: {e}")))
}

pub fn get_lake_status() -> LakeStatus {
    let lake_dir = resolve_lake_dir();
    let hub_dir = resolve_hub_dir(lake_dir.as_deref());

    let (hub_count, configured) = match hub_dir.as_deref().and_then(|h| read_hub_catalog(h).ok()) {
        Some(cat) => (cat.items.len(), true),
        None => (builtin_starter_catalog().len(), false),
    };

    let screening_meta = lake_dir
        .as_deref()
        .map(|ld| {
            ld.join("05_models_benchmarks")
                .join("artifacts")
                .join("osc_screening_meta_v3.json")
        })
        .filter(|p| p.is_file())
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str::<Value>(&s).ok());

    let screening_ready = screening_meta.is_some();
    LakeStatus {
        configured,
        mode: if configured {
            "local_osc_lake".to_string()
        } else {
            "clean_room_starter".to_string()
        },
        hub_molecules: hub_count,
        screening_ready,
        screening_meta,
    }
}

pub fn search_lake_molecules(query: &str, role: &str, limit: usize) -> LakeSearchResult {
    let lake_dir = resolve_lake_dir();
    let hub_dir = resolve_hub_dir(lake_dir.as_deref());
    let (configured, items) = match hub_dir.as_deref().and_then(|h| read_hub_catalog(h).ok()) {
        Some(cat) => (true, cat.items),
        None => (false, builtin_starter_catalog()),
    };

    let total_hub = items.len();
    let q = query.trim().to_ascii_lowercase();
    let role_l = role.trim().to_ascii_lowercase();

    let mut matched: Vec<LakeMoleculeSummary> = items
        .into_iter()
        .filter(|it| {
            if !role_l.is_empty() && role_l != "all" && it.role.to_ascii_lowercase() != role_l {
                return false;
            }
            if q.is_empty() {
                return true;
            }
            it.mol_id.to_ascii_lowercase().contains(&q)
                || it.name.to_ascii_lowercase().contains(&q)
                || it.inchikey.to_ascii_lowercase().contains(&q)
                || it.formula.to_ascii_lowercase().contains(&q)
                || it.smiles.to_ascii_lowercase().contains(&q)
                || it
                    .aliases
                    .iter()
                    .any(|a| a.to_ascii_lowercase().contains(&q))
        })
        .collect();

    matched.sort_by(|a, b| {
        b.device_count
            .cmp(&a.device_count)
            .then_with(|| {
                b.best_pce_pct
                    .unwrap_or(0.0)
                    .partial_cmp(&a.best_pce_pct.unwrap_or(0.0))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });

    let matched_count = matched.len();
    let cap = limit.clamp(1, 200);
    matched.truncate(cap);

    LakeSearchResult {
        configured,
        mode: if configured {
            "local_osc_lake".to_string()
        } else {
            "clean_room_starter".to_string()
        },
        total_hub,
        matched: matched_count,
        items: matched,
    }
}

pub fn load_lake_molecule(
    identifier: &str,
    python_exe: Option<&Path>,
) -> Result<(crate::model::Molecule, VisualVerifyReport, OpvMoleculeV1)> {
    let q = identifier.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Err(CoreError::InvalidOp("identifier required".into()));
    }

    let lake_dir = resolve_lake_dir();
    let hub_dir = resolve_hub_dir(lake_dir.as_deref());

    let contract: OpvMoleculeV1 = if let Some(hdir) = hub_dir.as_deref() {
        let cat = read_hub_catalog(hdir)?;
        let hit = cat
            .items
            .into_iter()
            .find(|it| {
                it.mol_id.to_ascii_lowercase() == q
                    || it.name.to_ascii_lowercase() == q
                    || it.inchikey.to_ascii_lowercase() == q
                    || it.aliases.iter().any(|a| a.to_ascii_lowercase() == q)
            })
            .ok_or_else(|| CoreError::InvalidOp(format!("molecule not found in Hub: {identifier}")))?;

        let rel = hit.opv_v1_relpath.trim();
        if !rel.is_empty() && !rel.contains("..") && !Path::new(rel).is_absolute() {
            let full = hdir.join(rel);
            if full.is_file() {
                let raw = std::fs::read_to_string(&full).map_err(CoreError::Io)?;
                serde_json::from_str(&raw)
                    .map_err(|e| CoreError::Parse(format!("invalid opv.molecule.v1 file: {e}")))?
            } else {
                summary_to_contract(&hit)
            }
        } else {
            summary_to_contract(&hit)
        }
    } else {
        let hit = builtin_starter_catalog()
            .into_iter()
            .find(|it| {
                it.mol_id.to_ascii_lowercase() == q
                    || it.name.to_ascii_lowercase() == q
                    || it.aliases.iter().any(|a| a.to_ascii_lowercase() == q)
            })
            .ok_or_else(|| {
                CoreError::InvalidOp(format!(
                    "molecule not found in starter catalog (set OSC_LAKE_DIR for full 608-molecule Hub): {identifier}"
                ))
            })?;
        summary_to_contract(&hit)
    };

    let (mol, report) = import_opv_molecule_v1(&contract, python_exe)?;
    Ok((mol, report, contract))
}

fn summary_to_contract(hit: &LakeMoleculeSummary) -> OpvMoleculeV1 {
    OpvMoleculeV1 {
        schema: crate::opv_ecosystem::OPV_MOLECULE_SCHEMA.to_string(),
        source: crate::opv_ecosystem::OpvSourceMeta {
            doi: hit.best_doi.clone(),
            title: String::new(),
            extraction_method: "osc_ai_lake:catalog".to_string(),
            confidence: 0.98,
        },
        molecule: crate::opv_ecosystem::OpvMoleculeSpec {
            name: hit.name.clone(),
            role: hit.role.clone(),
            smiles: hit.smiles.clone(),
            repeat_unit_smiles: if hit.repeat_unit_smiles.is_empty() {
                None
            } else {
                Some(hit.repeat_unit_smiles.clone())
            },
            polymer_class: if hit.polymer_class.is_empty() {
                None
            } else {
                Some(hit.polymer_class.clone())
            },
            unit2_smiles: None,
            unit1_mol_frac: None,
            charge: 0,
            multiplicity: 1,
            geometry_xyz: None,
        },
        device_metrics: crate::opv_ecosystem::OpvDeviceMetrics {
            blend_partner: None,
            pce_pct: hit.best_pce_pct,
            voc_v: None,
            jsc_ma_cm2: None,
            ff_pct: None,
        },
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct LakeScreenRequest {
    pub donor: String,
    pub acceptor: String,
    #[serde(default)]
    pub third: String,
    #[serde(default = "default_system_type")]
    pub system_type: String,
    #[serde(default = "default_solvent")]
    pub solvent: String,
    #[serde(default)]
    pub additive: String,
    #[serde(default = "default_top_k")]
    pub top_k: usize,
}

fn default_system_type() -> String {
    "binary".to_string()
}

fn default_solvent() -> String {
    "CF".to_string()
}

fn default_top_k() -> usize {
    5
}

pub fn run_lake_screening(req: &LakeScreenRequest, python_exe: Option<&Path>) -> Result<Value> {
    let lake_dir = resolve_lake_dir().ok_or_else(|| {
        CoreError::External(
            "OSC_LAKE_DIR environment variable is not set; set OSC_LAKE_DIR to enable local Gold v3 screening."
                .to_string(),
        )
    })?;
    let py: PathBuf = std::env::var("OSC_LAKE_PYTHON")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| python_exe.map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("python"));

    let sys_type = match req.system_type.trim().to_ascii_lowercase().as_str() {
        "ternary" => "ternary",
        _ => "binary",
    };
    let top_k = req.top_k.clamp(1, 20).to_string();

    let mut cmd = Command::new(&py);
    cmd.env("PYTHONPATH", &lake_dir)
        .env("OSC_LAKE_DIR", &lake_dir)
        .args([
            "-m",
            "osc_lake.cli",
            "screen",
            "--donor",
            req.donor.trim(),
            "--acceptor",
            req.acceptor.trim(),
            "--system-type",
            sys_type,
            "--solvent",
            req.solvent.trim(),
            "--top-k",
            &top_k,
        ]);
    if !req.third.trim().is_empty() {
        cmd.args(["--third", req.third.trim()]);
    }
    if !req.additive.trim().is_empty() {
        cmd.args(["--additive", req.additive.trim()]);
    }

    let output = cmd.output().map_err(|e| {
        CoreError::External(format!(
            "failed to invoke osc_lake screener ({}): {e}",
            py.display()
        ))
    })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(CoreError::External(format!(
            "osc_lake screening failed: {}",
            stderr.trim()
        )));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str(stdout.trim())
        .map_err(|e| CoreError::Parse(format!("invalid osc.screening.v1 JSON output: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starter_catalog_search_works_without_env() {
        let items = builtin_starter_catalog();
        assert!(items.len() >= 3);
        assert_eq!(items[0].name, "PM6");
        let c = summary_to_contract(&items[0]);
        assert_eq!(c.schema, crate::opv_ecosystem::OPV_MOLECULE_SCHEMA);
        assert_eq!(c.molecule.role, "donor");
    }
}
