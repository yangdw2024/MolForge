//! Native file IO for XYZ, PDB (including CRYST1 & CONECT), V2000 MOL,
//! QC input files (GJF, ORCA, REST), and `.mforge` v1.1 ZIP archives.

use crate::elements;
use crate::model::{Cell, Molecule};
use crate::{CoreError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

/// Fast O(N) spatial-hash bond perception using covalent radii.
pub fn infer_bonds_spatial(mol: &mut Molecule) {
    if mol.atoms.len() < 2 {
        return;
    }
    const CELL_SIZE: f64 = 2.8;
    let mut grid: HashMap<(i32, i32, i32), Vec<usize>> = HashMap::with_capacity(mol.atoms.len());
    for (idx, a) in mol.atoms.iter().enumerate() {
        // Skip non-finite coordinates (NaN/±inf): they cannot form a meaningful
        // bond and would otherwise collapse onto one cell or saturate i32 casts.
        if !a.pos.iter().all(|v| v.is_finite()) {
            continue;
        }
        let key = (
            (a.pos[0] / CELL_SIZE).floor() as i32,
            (a.pos[1] / CELL_SIZE).floor() as i32,
            (a.pos[2] / CELL_SIZE).floor() as i32,
        );
        grid.entry(key).or_default().push(idx);
    }

    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for (idx, a) in mol.atoms.iter().enumerate() {
        if !a.pos.iter().all(|v| v.is_finite()) {
            continue;
        }
        let gx = (a.pos[0] / CELL_SIZE).floor() as i32;
        let gy = (a.pos[1] / CELL_SIZE).floor() as i32;
        let gz = (a.pos[2] / CELL_SIZE).floor() as i32;
        let r_a = elements::covalent(a.z);

        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    // saturating_add guards finite-but-huge coordinates whose
                    // f64->i32 cast saturates at i32::MAX (would overflow `gx + 1`).
                    let key = (
                        gx.saturating_add(dx),
                        gy.saturating_add(dy),
                        gz.saturating_add(dz),
                    );
                    if let Some(bucket) = grid.get(&key) {
                        for &jdx in bucket {
                            if jdx <= idx {
                                continue;
                            }
                            let b = &mol.atoms[jdx];
                            // Skip H-H bonds unless both are H in H2
                            if a.z == 1 && b.z == 1 && mol.atoms.len() > 2 {
                                continue;
                            }
                            let cutoff = (r_a + elements::covalent(b.z)) * 1.22;
                            let ddx = a.pos[0] - b.pos[0];
                            let ddy = a.pos[1] - b.pos[1];
                            let ddz = a.pos[2] - b.pos[2];
                            let d2 = ddx * ddx + ddy * ddy + ddz * ddz;
                            if d2 > 0.16 && d2 <= cutoff * cutoff {
                                pairs.push((idx, jdx));
                            }
                        }
                    }
                }
            }
        }
    }

    for (ia, ib) in pairs {
        let aid = mol.atoms[ia].id;
        let bid = mol.atoms[ib].id;
        let bond = mol.alloc_bond(aid, bid, 1, false);
        mol.bonds.push(bond);
    }
}

pub fn parse_xyz(text: &str, name: &str) -> Result<Molecule> {
    let mut lines = text.lines();
    let count_line = lines
        .next()
        .ok_or_else(|| CoreError::Parse("empty XYZ file".into()))?;
    let n: usize = count_line
        .trim()
        .parse()
        .map_err(|_| CoreError::Parse(format!("invalid XYZ atom count: {count_line}")))?;
    let comment = lines.next().unwrap_or("").trim();

    let mut mol = Molecule::new(if name.is_empty() && !comment.is_empty() {
        comment
    } else if name.is_empty() {
        "XYZ Molecule"
    } else {
        name
    });

    for line in lines.take(n) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 4 {
            continue;
        }
        let z = if let Ok(num) = parts[0].parse::<u8>() {
            num
        } else {
            elements::by_symbol(parts[0])
                .map(|e| e.z)
                .ok_or_else(|| CoreError::UnknownElement(parts[0].to_string()))?
        };
        let x: f64 = parts[1]
            .parse()
            .map_err(|_| CoreError::Parse(format!("invalid x: {}", parts[1])))?;
        let y: f64 = parts[2]
            .parse()
            .map_err(|_| CoreError::Parse(format!("invalid y: {}", parts[2])))?;
        let zc: f64 = parts[3]
            .parse()
            .map_err(|_| CoreError::Parse(format!("invalid z: {}", parts[3])))?;
        let atom = mol.alloc_atom(z, [x, y, zc], [x, y]);
        mol.atoms.push(atom);
    }
    mol.reindex();
    mol.has_3d = true;
    if mol.atoms.len() <= 50_000 {
        infer_bonds_spatial(&mut mol);
    }
    Ok(mol)
}

pub fn write_xyz(mol: &Molecule) -> String {
    let mut out = String::with_capacity(mol.atoms.len() * 48 + 64);
    out.push_str(&format!("{}\n{}\n", mol.atoms.len(), mol.name));
    for a in &mol.atoms {
        out.push_str(&format!(
            "{:<3} {:>12.6} {:>12.6} {:>12.6}\n",
            elements::symbol_of(a.z),
            a.pos[0],
            a.pos[1],
            a.pos[2]
        ));
    }
    out
}

pub fn parse_pdb(text: &str, name: &str) -> Result<Molecule> {
    let mut mol = Molecule::new(if name.is_empty() { "PDB Structure" } else { name });
    let mut serial_to_id: HashMap<u32, u32> = HashMap::new();
    let mut conect_pairs: Vec<(u32, u32)> = Vec::new();

    for line in text.lines() {
        if line.starts_with("CRYST1") && line.len() >= 54 {
            let a = line[6..15].trim().parse::<f64>().ok();
            let b = line[15..24].trim().parse::<f64>().ok();
            let c = line[24..33].trim().parse::<f64>().ok();
            let alpha = line[33..40].trim().parse::<f64>().ok();
            let beta = line[40..47].trim().parse::<f64>().ok();
            let gamma = line[47..54].trim().parse::<f64>().ok();
            if let (Some(a), Some(b), Some(c), Some(alpha), Some(beta), Some(gamma)) =
                (a, b, c, alpha, beta, gamma)
            {
                let sg = if line.len() >= 66 {
                    line[55..66].trim().to_string()
                } else {
                    "P 1".to_string()
                };
                let cell = Cell {
                    a,
                    b,
                    c,
                    alpha,
                    beta,
                    gamma,
                    space_group: sg,
                };
                if cell.is_valid() {
                    mol.cell = Some(cell);
                }
            }
        } else if (line.starts_with("ATOM  ") || line.starts_with("HETATM")) && line.len() >= 54 {
            let serial: u32 = line[6..11].trim().parse().unwrap_or(0);
            let x: f64 = line[30..38]
                .trim()
                .parse()
                .map_err(|_| CoreError::Parse("invalid PDB x".into()))?;
            let y: f64 = line[38..46]
                .trim()
                .parse()
                .map_err(|_| CoreError::Parse("invalid PDB y".into()))?;
            let zc: f64 = line[46..54]
                .trim()
                .parse()
                .map_err(|_| CoreError::Parse("invalid PDB z".into()))?;

            let elem_raw = if line.len() >= 78 {
                line[76..78].trim()
            } else {
                ""
            };
            let z = if !elem_raw.is_empty() {
                elements::by_symbol(elem_raw).map(|e| e.z).unwrap_or(6)
            } else {
                let aname = line[12..16].trim().trim_start_matches(|c: char| c.is_ascii_digit());
                let two: String = aname.chars().take(2).collect();
                let one: String = aname.chars().take(1).collect();
                elements::by_symbol(&one)
                    .or_else(|| elements::by_symbol(&two))
                    .map(|e| e.z)
                    .unwrap_or(6)
            };

            let atom = mol.alloc_atom(z, [x, y, zc], [x, y]);
            if serial > 0 {
                serial_to_id.insert(serial, atom.id);
            }
            mol.atoms.push(atom);
        } else if let Some(rest) = line.strip_prefix("CONECT") {
            let nums: Vec<u32> = rest
                .split_whitespace()
                .filter_map(|s| s.parse::<u32>().ok())
                .collect();
            if let Some(&src) = nums.first() {
                for &dst in &nums[1..] {
                    if src < dst {
                        conect_pairs.push((src, dst));
                    }
                }
            }
        }
    }

    mol.reindex();
    mol.has_3d = true;
    for (s1, s2) in conect_pairs {
        if let (Some(&id1), Some(&id2)) = (serial_to_id.get(&s1), serial_to_id.get(&s2)) {
            if mol.bond_between(id1, id2).is_none() {
                let b = mol.alloc_bond(id1, id2, 1, false);
                mol.bonds.push(b);
            }
        }
    }
    if mol.bonds.is_empty() && mol.atoms.len() <= 80_000 {
        infer_bonds_spatial(&mut mol);
    }
    Ok(mol)
}

pub fn write_pdb(mol: &Molecule) -> String {
    let mut out = String::with_capacity(mol.atoms.len() * 82 + 128);
    if let Some(c) = &mol.cell {
        out.push_str(&format!(
            "CRYST1{:9.3}{:9.3}{:9.3}{:7.2}{:7.2}{:7.2} {:<11}1\n",
            c.a, c.b, c.c, c.alpha, c.beta, c.gamma, c.space_group
        ));
    }
    for (idx, a) in mol.atoms.iter().enumerate() {
        let sym = elements::symbol_of(a.z);
        out.push_str(&format!(
            "HETATM{:5} {:<4} MOL A   1    {:8.3}{:8.3}{:8.3}  1.00  0.00          {:>2}\n",
            (idx + 1) % 100_000,
            sym,
            a.pos[0],
            a.pos[1],
            a.pos[2],
            sym
        ));
    }
    out.push_str("END\n");
    out
}

pub fn parse_mol_v2000(text: &str, name: &str) -> Result<Molecule> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() < 4 {
        return Err(CoreError::Parse("MOL file too short".into()));
    }
    let mol_name = if !name.is_empty() {
        name
    } else if !lines[0].trim().is_empty() {
        lines[0].trim()
    } else {
        "MOL Molecule"
    };
    let counts = lines[3];
    let n_atoms: usize = counts
        .get(0..3)
        .and_then(|s| s.trim().parse().ok())
        .or_else(|| counts.split_whitespace().next()?.parse().ok())
        .ok_or_else(|| CoreError::Parse("invalid MOL atom count".into()))?;
    let n_bonds: usize = counts
        .get(3..6)
        .and_then(|s| s.trim().parse().ok())
        .or_else(|| counts.split_whitespace().nth(1)?.parse().ok())
        .unwrap_or(0);

    let mut mol = Molecule::new(mol_name);
    let mut ids = Vec::with_capacity(n_atoms);
    for line in lines.iter().skip(4).take(n_atoms) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 4 {
            return Err(CoreError::Parse("invalid MOL atom line".into()));
        }
        let x: f64 = parts[0].parse().unwrap_or(0.0);
        let y: f64 = parts[1].parse().unwrap_or(0.0);
        let zc: f64 = parts[2].parse().unwrap_or(0.0);
        let z = elements::by_symbol(parts[3]).map(|e| e.z).unwrap_or(6);
        let atom = mol.alloc_atom(z, [x, y, zc], [x, y]);
        ids.push(atom.id);
        mol.atoms.push(atom);
    }
    mol.reindex();
    mol.has_3d = mol.atoms.iter().any(|a| a.pos[2].abs() > 1e-4);
    mol.has_2d = true;

    for line in lines.iter().skip(4 + n_atoms).take(n_bonds) {
        let a1 = line.get(0..3).and_then(|s| s.trim().parse::<usize>().ok());
        let a2 = line.get(3..6).and_then(|s| s.trim().parse::<usize>().ok());
        let ord = line.get(6..9).and_then(|s| s.trim().parse::<u8>().ok());
        let (a1, a2, ord) = match (a1, a2, ord) {
            (Some(a), Some(b), Some(o)) => (a, b, o),
            _ => {
                let p: Vec<usize> = line
                    .split_whitespace()
                    .filter_map(|s| s.parse().ok())
                    .collect();
                if p.len() >= 3 {
                    (p[0], p[1], p[2] as u8)
                } else {
                    continue;
                }
            }
        };
        if a1 >= 1 && a2 >= 1 && a1 <= ids.len() && a2 <= ids.len() {
            let aromatic = ord == 4;
            let order = if aromatic { 1 } else { ord.clamp(1, 3) };
            let b = mol.alloc_bond(ids[a1 - 1], ids[a2 - 1], order, aromatic);
            mol.bonds.push(b);
        }
    }
    Ok(mol)
}

/// Split an MDL SDfile (`.sdf`) payload on `$$$$` record delimiters, omitting trailing
/// whitespace-only blocks. Single-record payloads without `$$$$` return a 1-element slice.
pub fn split_sdf_records(text: &str) -> Vec<&str> {
    let mut records: Vec<&str> = Vec::new();
    let mut start = 0usize;
    let mut offset = 0usize;
    for segment in text.split_inclusive('\n') {
        let line_trimmed = segment.trim_end_matches(&['\r', '\n'][..]).trim();
        if line_trimmed == "$$$$" {
            let chunk = &text[start..offset];
            if !chunk.trim().is_empty() {
                records.push(chunk);
            }
            start = offset + segment.len();
        }
        offset += segment.len();
    }
    if start < text.len() {
        let tail = &text[start..];
        let tail_trimmed = tail.trim();
        if !tail_trimmed.is_empty() && tail_trimmed != "$$$$" {
            records.push(tail);
        }
    }
    records
}

/// Parse every `$$$$`-delimited record in an `.sdf` payload independently so one
/// malformed entry never aborts subsequent molecules.
pub fn parse_sdf_records(text: &str, base_name: &str) -> Vec<Result<Molecule>> {
    split_sdf_records(text)
        .into_iter()
        .enumerate()
        .map(|(idx, chunk)| {
            let header_title = chunk.lines().next().map(str::trim).unwrap_or("");
            let rec_name = if !header_title.is_empty() {
                header_title.to_string()
            } else {
                format!("{base_name}#{}", idx + 1)
            };
            parse_mol_v2000(chunk, &rec_name)
        })
        .collect()
}

pub fn write_mol_v2000(mol: &Molecule) -> String {
    let mut out = String::new();
    out.push_str(&format!("{}\n  MolForge-Rust\n\n", mol.name));
    out.push_str(&format!(
        "{:3}{:3}  0  0  0  0  0  0  0  0999 V2000\n",
        mol.atoms.len(),
        mol.bonds.len()
    ));
    for a in &mol.atoms {
        out.push_str(&format!(
            "{:10.4}{:10.4}{:10.4} {:<3} 0  0  0  0  0  0  0  0  0  0  0  0\n",
            a.pos[0],
            a.pos[1],
            a.pos[2],
            elements::symbol_of(a.z)
        ));
    }
    for b in &mol.bonds {
        if let (Some(ia), Some(ib)) = (mol.atom_index(b.a), mol.atom_index(b.b)) {
            let ord = if b.aromatic { 4 } else { b.order };
            out.push_str(&format!("{:3}{:3}{:3}  0  0  0  0\n", ia + 1, ib + 1, ord));
        }
    }
    out.push_str("M  END\n");
    out
}

pub fn write_gjf(mol: &Molecule, method: &str, basis: &str, charge: i32, mult: u32, optimize: bool) -> String {
    let route = if optimize { format!("#p {method}/{basis} Opt") } else { format!("#p {method}/{basis}") };
    let mut out = format!("%nprocshared=4\n%mem=2GB\n{route}\n\n{}\n\n{charge} {mult}\n", mol.name);
    for a in &mol.atoms {
        out.push_str(&format!(
            "{:<3} {:>12.6} {:>12.6} {:>12.6}\n",
            elements::symbol_of(a.z),
            a.pos[0],
            a.pos[1],
            a.pos[2]
        ));
    }
    out.push('\n');
    out
}

pub fn write_orca_inp(mol: &Molecule, method: &str, basis: &str, charge: i32, mult: u32, optimize: bool) -> String {
    // 串行默认（本机无 MPI 时 %pal nprocs>1 会直接退出）；并行度由环境变量显式开启
    let nprocs: usize = std::env::var("MOLFORGE_ORCA_NPROCS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1);
    let pal = if nprocs > 1 { format!("%pal nprocs {nprocs} end\n") } else { String::new() };
    let route = if optimize { format!("! {method} {basis} Opt") } else { format!("! {method} {basis}") };
    let mut out = format!("{route}\n{pal}* xyz {charge} {mult}\n");
    for a in &mol.atoms {
        out.push_str(&format!(
            "{:<3} {:>12.6} {:>12.6} {:>12.6}\n",
            elements::symbol_of(a.z),
            a.pos[0],
            a.pos[1],
            a.pos[2]
        ));
    }
    out.push_str("*\n");
    out
}

pub fn write_xtb_input(mol: &Molecule, method: &str, charge: i32, mult: u32) -> String {
    let gfn = match method.to_ascii_lowercase().as_str() {
        "gfn1" | "gfn1-xtb" => "1",
        "gfnff" => "ff",
        _ => "2",
    };
    let uhf = mult.saturating_sub(1);
    let mut out = format!(
        "# xTB input generated by MolForge Studio\n# run: xtb input.xyz --gfn {gfn} --opt --chrg {charge} --uhf {uhf}\n"
    );
    out.push_str(&write_xyz(mol));
    out
}

pub fn write_rest_ctrl(mol: &Molecule, xc: &str, basis: &str, charge: i32, mult: u32) -> String {
    let mut geom = String::new();
    for a in &mol.atoms {
        geom.push_str(&format!(
            "  {:<3} {:>12.6} {:>12.6} {:>12.6}\n",
            elements::symbol_of(a.z),
            a.pos[0],
            a.pos[1],
            a.pos[2]
        ));
    }
    format!(
        "[ctrl]\nxc = \"{xc}\"\nbasis = \"{basis}\"\ncharge = {charge}\nspin = {mult}\n\n[geom]\nunit = \"angstrom\"\nposition = '''\n{geom}'''\n"
    )
}

#[derive(Serialize, Deserialize)]
struct MforgeManifest {
    format: String,
    version: String,
    name: String,
    document_id: String,
}

pub fn write_calchem_input(
    mol: &Molecule,
    method: &str,
    basis: &str,
    charge: i32,
    mult: u32,
    optimize: bool,
) -> String {
    let task = if optimize { "opt" } else { "sp" };
    let mut out = format!(
        "# CalChem Pure-Rust QC Input Card (generated by MolForge Studio)\n# cli: calchem {task} input.xyz --method {method} --basis {basis} --charge {charge} --mult {mult}\n"
    );
    out.push_str(&write_xyz(mol));
    out
}

pub fn write_pyscf_script(
    mol: &Molecule,
    method: &str,
    basis: &str,
    charge: i32,
    mult: u32,
    optimize: bool,
) -> String {
    let spin_2s = mult.saturating_sub(1);
    let is_hf = method.eq_ignore_ascii_case("hf") || method.eq_ignore_ascii_case("rhf") || method.eq_ignore_ascii_case("uhf");
    let mut atoms_py = String::new();
    for a in &mol.atoms {
        atoms_py.push_str(&format!(
            "    (\"{}\", ({:.6}, {:.6}, {:.6})),\n",
            elements::symbol_of(a.z),
            a.pos[0],
            a.pos[1],
            a.pos[2]
        ));
    }
    let solver_block = if is_hf {
        "mf = scf.RHF(mol) if mol.spin == 0 else scf.UHF(mol)".to_string()
    } else {
        format!(
            "mf = dft.RKS(mol) if mol.spin == 0 else dft.UKS(mol)\nmf.xc = \"{method}\""
        )
    };
    let opt_block = if optimize {
        "\nfrom pyscf.geomopt.geometric_solver import optimize\nmol_eq = optimize(mf)\nprint(\"Optimized coordinates (Angstrom):\\n\", mol_eq.atom_coords(unit=\"Angstrom\"))\n"
    } else {
        ""
    };
    format!(
        "#!/usr/bin/env python3\n\"\"\"PySCF calculation script generated by MolForge Studio ({name}).\"\"\"\nfrom pyscf import gto, scf, dft\n\nmol = gto.M(\n    atom=[\n{atoms_py}    ],\n    basis=\"{basis}\",\n    charge={charge},\n    spin={spin_2s},\n    unit=\"Angstrom\",\n)\n{solver_block}\nenergy = mf.kernel()\nprint(f\"FINAL_ENERGY_HARTREE={{energy:.10f}}\"){opt_block}",
        name = mol.name
    )
}

pub fn write_qchem_inp(
    mol: &Molecule,
    method: &str,
    basis: &str,
    charge: i32,
    mult: u32,
    optimize: bool,
) -> String {
    let jobtype = if optimize { "opt" } else { "sp" };
    let mut out = format!("$molecule\n{charge} {mult}\n");
    for a in &mol.atoms {
        out.push_str(&format!(
            "  {:<3} {:>12.6} {:>12.6} {:>12.6}\n",
            elements::symbol_of(a.z),
            a.pos[0],
            a.pos[1],
            a.pos[2]
        ));
    }
    out.push_str(&format!(
        "$end\n\n$rem\n  JOBTYPE        {jobtype}\n  METHOD         {method}\n  BASIS          {basis}\n  SYMMETRY       FALSE\n  SYM_IGNORE     TRUE\n$end\n"
    ));
    out
}

pub fn write_cp2k_inp(
    mol: &Molecule,
    method: &str,
    basis: &str,
    charge: i32,
    mult: u32,
    optimize: bool,
) -> String {
    let run_type = if optimize { "GEO_OPT" } else { "ENERGY_FORCE" };
    let xc_func = if method.eq_ignore_ascii_case("hf") { "PBE" } else { method };
    let cp2k_basis = if basis.trim().is_empty() { "DZVP-MOLOPT-SR-GTH" } else { basis };
    let (ax, by, cz) = if let Some(ref c) = mol.cell {
        (c.a.max(15.0), c.b.max(15.0), c.c.max(15.0))
    } else {
        (25.0, 25.0, 25.0)
    };
    let mut coords = String::new();
    for a in &mol.atoms {
        coords.push_str(&format!(
            "      {:<3} {:>12.6} {:>12.6} {:>12.6}\n",
            elements::symbol_of(a.z),
            a.pos[0],
            a.pos[1],
            a.pos[2]
        ));
    }
    format!(
        "&GLOBAL\n  PROJECT {proj}\n  RUN_TYPE {run_type}\n  PRINT_LEVEL MEDIUM\n&END GLOBAL\n&FORCE_EVAL\n  METHOD Quickstep\n  &DFT\n    CHARGE {charge}\n    MULTIPLICITY {mult}\n    BASIS_SET_FILE_NAME BASIS_MOLOPT\n    POTENTIAL_FILE_NAME GTH_POTENTIALS\n    &MGRID\n      CUTOFF 400\n      REL_CUTOFF 50\n    &END MGRID\n    &XC\n      &XC_FUNCTIONAL {xc_func}\n      &END XC_FUNCTIONAL\n    &END XC\n  &END DFT\n  &SUBSYS\n    &CELL\n      ABC {ax:.3} {by:.3} {cz:.3}\n    &END CELL\n    &COORD\n{coords}    &END COORD\n    &KIND C\n      BASIS_SET {cp2k_basis}\n      POTENTIAL GTH-PBE\n    &END KIND\n  &END SUBSYS\n&END FORCE_EVAL\n",
        proj = mol.name.replace(' ', "_")
    )
}

pub fn export_mforge_bytes(mol: &Molecule) -> Result<Vec<u8>> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut buf);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

        let manifest = MforgeManifest {
            format: "molforge-project".into(),
            version: "1.1".into(),
            name: mol.name.clone(),
            document_id: mol.document_id.clone(),
        };
        zip.start_file("manifest.json", opts)
            .map_err(|e| CoreError::External(e.to_string()))?;
        zip.write_all(
            serde_json::to_string_pretty(&manifest)
                .map_err(|e| CoreError::Parse(e.to_string()))?
                .as_bytes(),
        )?;

        zip.start_file("molecule.json", opts)
            .map_err(|e| CoreError::External(e.to_string()))?;
        zip.write_all(
            serde_json::to_string(mol)
                .map_err(|e| CoreError::Parse(e.to_string()))?
                .as_bytes(),
        )?;

        zip.start_file("structure.xyz", opts)
            .map_err(|e| CoreError::External(e.to_string()))?;
        zip.write_all(write_xyz(mol).as_bytes())?;

        zip.finish().map_err(|e| CoreError::External(e.to_string()))?;
    }
    Ok(buf.into_inner())
}

pub fn import_mforge_bytes(bytes: &[u8]) -> Result<Molecule> {
    let reader = Cursor::new(bytes);
    let mut archive =
        ZipArchive::new(reader).map_err(|e| CoreError::Parse(format!("invalid .mforge zip: {e}")))?;

    if let Ok(mut f) = archive.by_name("molecule.json") {
        let mut s = String::new();
        f.read_to_string(&mut s)?;
        let mut mol: Molecule =
            serde_json::from_str(&s).map_err(|e| CoreError::Parse(e.to_string()))?;
        mol.reindex();
        return Ok(mol);
    }

    if let Ok(mut f) = archive.by_name("structure.xyz") {
        let mut s = String::new();
        f.read_to_string(&mut s)?;
        return parse_xyz(&s, "Imported Project");
    }

    Err(CoreError::Parse(
        ".mforge archive missing molecule.json and structure.xyz".into(),
    ))
}

/// Parse Gaussian `.gjf` / `.com` input coordinates (Cartesian Angstrom).
pub fn parse_gjf(text: &str, name: &str) -> Result<Molecule> {
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0usize;
    // Skip link0 (%) and route (#) lines until first blank line
    while i < lines.len() && !lines[i].trim().is_empty() {
        i += 1;
    }
    while i < lines.len() && lines[i].trim().is_empty() {
        i += 1;
    }
    // Title section (until next blank line)
    let mut title = String::new();
    while i < lines.len() && !lines[i].trim().is_empty() {
        if title.is_empty() {
            title = lines[i].trim().to_string();
        }
        i += 1;
    }
    while i < lines.len() && lines[i].trim().is_empty() {
        i += 1;
    }
    // Charge and spin multiplicity line
    let mut charge = None;
    let mut mult = None;
    if i < lines.len() {
        let cm: Vec<&str> = lines[i].split_whitespace().collect();
        if cm.len() >= 2 {
            charge = cm[0].parse::<i32>().ok();
            mult = cm[1].parse::<u32>().ok();
        }
        i += 1;
    }

    let mol_name = if !name.is_empty() {
        name.to_string()
    } else if !title.is_empty() {
        title
    } else {
        "Gaussian Input".to_string()
    };
    let mut mol = Molecule::new(&mol_name);
    mol.charge = charge;
    mol.multiplicity = mult;

    while i < lines.len() {
        let t = lines[i].trim();
        i += 1;
        if t.is_empty() {
            break;
        }
        let parts: Vec<&str> = t.split_whitespace().collect();
        if parts.len() < 4 {
            continue;
        }
        let sym_tok = parts[0].split('(').next().unwrap_or(parts[0]);
        let z = if let Ok(num) = sym_tok.parse::<u8>() {
            num
        } else if let Some(el) = elements::by_symbol(sym_tok) {
            el.z
        } else {
            continue;
        };
        let (Ok(x), Ok(y), Ok(zc)) = (
            parts[parts.len() - 3].parse::<f64>(),
            parts[parts.len() - 2].parse::<f64>(),
            parts[parts.len() - 1].parse::<f64>(),
        ) else {
            continue;
        };
        let atom = mol.alloc_atom(z, [x, y, zc], [x, y]);
        mol.atoms.push(atom);
    }
    if mol.atoms.is_empty() {
        return Err(CoreError::Parse("no valid Cartesian atoms found in GJF".into()));
    }
    mol.reindex();
    mol.has_3d = mol.atoms.iter().any(|a| a.pos[2].abs() > 1e-4);
    mol.has_2d = true;
    if mol.atoms.len() <= 80_000 {
        infer_bonds_spatial(&mut mol);
    }
    Ok(mol)
}

/// Parse Gaussian `.fchk` / `.fch` formatted checkpoint atomic numbers and Cartesian coordinates (Bohr -> Angstrom).
pub fn parse_fchk(text: &str, name: &str) -> Result<Molecule> {
    const BOHR_TO_ANG: f64 = 0.529_177_210_903;
    let lines: Vec<&str> = text.lines().collect();
    let parse_block = |tag: &str| -> Option<Vec<String>> {
        for (idx, line) in lines.iter().enumerate() {
            let head = line.get(..40.min(line.len())).unwrap_or(line).trim();
            if head == tag && line.len() > 40 {
                if let Some(after_n) = line[40..].split("N=").nth(1) {
                    let n: usize = after_n.split_whitespace().next()?.parse().ok()?;
                    let mut vals = Vec::with_capacity(n);
                    let mut j = idx + 1;
                    while vals.len() < n && j < lines.len() {
                        let nxt = lines[j];
                        let flag = nxt.get(40..45.min(nxt.len())).unwrap_or("").trim();
                        if !flag.is_empty() && matches!(flag, "I" | "R" | "C" | "H" | "L") && nxt[40..].contains("N=") {
                            break;
                        }
                        for tok in nxt.split_whitespace() {
                            vals.push(tok.to_string());
                            if vals.len() >= n {
                                break;
                            }
                        }
                        j += 1;
                    }
                    return Some(vals);
                }
            }
        }
        None
    };

    let z_raw = parse_block("Atomic numbers")
        .ok_or_else(|| CoreError::Parse("FCHK missing 'Atomic numbers'".into()))?;
    let c_raw = parse_block("Current cartesian coordinates")
        .ok_or_else(|| CoreError::Parse("FCHK missing 'Current cartesian coordinates'".into()))?;

    let mut charge = None;
    let mut mult = None;
    for line in &lines {
        if line.starts_with("Charge") && line.contains(" I ") {
            if let Some(v) = line.split_whitespace().last().and_then(|s| s.parse::<i32>().ok()) {
                charge = Some(v);
            }
        } else if line.starts_with("Multiplicity") && line.contains(" I ") {
            if let Some(v) = line.split_whitespace().last().and_then(|s| s.parse::<u32>().ok()) {
                mult = Some(v);
            }
        }
    }

    let n = z_raw.len();
    if c_raw.len() < n * 3 {
        return Err(CoreError::Parse("FCHK coordinate array shorter than atomic numbers".into()));
    }
    let mol_name = if name.is_empty() { "Gaussian FCHK" } else { name };
    let mut mol = Molecule::new(mol_name);
    mol.charge = charge;
    mol.multiplicity = mult;

    for i in 0..n {
        let z: u8 = z_raw[i].parse().unwrap_or(6);
        let x = c_raw[i * 3].parse::<f64>().unwrap_or(0.0) * BOHR_TO_ANG;
        let y = c_raw[i * 3 + 1].parse::<f64>().unwrap_or(0.0) * BOHR_TO_ANG;
        let zc = c_raw[i * 3 + 2].parse::<f64>().unwrap_or(0.0) * BOHR_TO_ANG;
        let atom = mol.alloc_atom(z, [x, y, zc], [x, y]);
        mol.atoms.push(atom);
    }
    mol.reindex();
    mol.has_3d = mol.atoms.iter().any(|a| a.pos[2].abs() > 1e-4);
    mol.has_2d = true;
    if mol.atoms.len() <= 80_000 {
        infer_bonds_spatial(&mut mol);
    }
    Ok(mol)
}

/// Parse TRIPOS `.mol2` file (atoms, bonds, bond orders, and aromaticity).
pub fn parse_mol2(text: &str, name: &str) -> Result<Molecule> {
    let lines: Vec<&str> = text.lines().collect();
    let mut section = "";
    let mut title = String::new();
    let mut title_read = false;
    let mut mol = Molecule::new(if name.is_empty() { "MOL2 Molecule" } else { name });
    let mut id_map: HashMap<usize, u32> = HashMap::new();

    for raw in lines {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with("@<TRIPOS>") {
            section = line;
            continue;
        }
        match section {
            "@<TRIPOS>MOLECULE" => {
                if !title_read {
                    title = line.to_string();
                    title_read = true;
                }
            }
            "@<TRIPOS>ATOM" => {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() < 6 {
                    continue;
                }
                let Ok(mol2_id) = parts[0].parse::<usize>() else {
                    continue;
                };
                let (Ok(x), Ok(y), Ok(zc)) = (
                    parts[2].parse::<f64>(),
                    parts[3].parse::<f64>(),
                    parts[4].parse::<f64>(),
                ) else {
                    continue;
                };
                let sym_raw = parts[5].split('.').next().unwrap_or(parts[5]);
                let z = elements::by_symbol(sym_raw)
                    .or_else(|| {
                        let clean: String = parts[1]
                            .chars()
                            .take_while(|c| c.is_ascii_alphabetic())
                            .collect();
                        elements::by_symbol(&clean)
                    })
                    .map(|e| e.z)
                    .unwrap_or(6);
                let mut atom = mol.alloc_atom(z, [x, y, zc], [x, y]);
                if parts[5].ends_with(".ar") {
                    atom.aromatic = true;
                }
                if parts.len() >= 9 {
                    if let Ok(q) = parts[8].parse::<f64>() {
                        if (q - q.round()).abs() < 1e-3 && q.abs() >= 0.99 {
                            atom.charge = q.round().clamp(-8.0, 8.0) as i8;
                        }
                    }
                }
                id_map.insert(mol2_id, atom.id);
                mol.atoms.push(atom);
            }
            "@<TRIPOS>BOND" => {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() < 4 {
                    continue;
                }
                let (Ok(a_idx), Ok(b_idx)) = (parts[1].parse::<usize>(), parts[2].parse::<usize>())
                else {
                    continue;
                };
                if let (Some(&aid), Some(&bid)) = (id_map.get(&a_idx), id_map.get(&b_idx)) {
                    let bt = parts[3].to_ascii_lowercase();
                    let (order, aromatic) = match bt.as_str() {
                        "2" => (2, false),
                        "3" => (3, false),
                        "ar" => (1, true),
                        _ => (1, false),
                    };
                    let bond = mol.alloc_bond(aid, bid, order, aromatic);
                    mol.bonds.push(bond);
                }
            }
            _ => {}
        }
    }
    if mol.atoms.is_empty() {
        return Err(CoreError::Parse("no valid atoms found in MOL2".into()));
    }
    if name.is_empty() && !title.is_empty() {
        mol.name = title;
    }
    mol.reindex();
    mol.has_3d = mol.atoms.iter().any(|a| a.pos[2].abs() > 1e-4) || !mol.atoms.is_empty();
    mol.has_2d = true;
    Ok(mol)
}

/// Write TRIPOS `.mol2` format preserving bond orders, aromaticity, and formal charges.
pub fn write_mol2(mol: &Molecule) -> String {
    let mut out = String::new();
    let mut id_to_1based: HashMap<u32, usize> = HashMap::with_capacity(mol.atoms.len());
    out.push_str("@<TRIPOS>MOLECULE\n");
    out.push_str(if mol.name.is_empty() {
        "MolForge"
    } else {
        &mol.name
    });
    out.push('\n');
    out.push_str(&format!(" {} {} 0 0 0\n", mol.atoms.len(), mol.bonds.len()));
    out.push_str("SMALL\nUSER_CHARGES\n\n");
    out.push_str("@<TRIPOS>ATOM\n");
    for (idx, a) in mol.atoms.iter().enumerate() {
        let num = idx + 1;
        id_to_1based.insert(a.id, num);
        let sym = a.symbol();
        let sybyl = if a.aromatic && matches!(a.z, 6 | 7) {
            format!("{sym}.ar")
        } else {
            sym.to_string()
        };
        out.push_str(&format!(
            "{:>7} {:<8} {:>10.4} {:>10.4} {:>10.4} {:<8} 1 LIG {:>8.4}\n",
            num,
            format!("{sym}{num}"),
            a.pos[0],
            a.pos[1],
            a.pos[2],
            sybyl,
            a.charge as f64
        ));
    }
    out.push_str("@<TRIPOS>BOND\n");
    for (idx, b) in mol.bonds.iter().enumerate() {
        if let (Some(&ia), Some(&ib)) = (id_to_1based.get(&b.a), id_to_1based.get(&b.b)) {
            let btype = if b.aromatic {
                "ar".to_string()
            } else {
                b.order.clamp(1, 3).to_string()
            };
            out.push_str(&format!("{:>6} {:>5} {:>5} {}\n", idx + 1, ia, ib, btype));
        }
    }
    out
}

/// Parse VASP 5 `POSCAR` / `CONTCAR` periodic structure (Direct or Cartesian coordinates).
pub fn parse_poscar(text: &str, name: &str) -> Result<Molecule> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() < 8 {
        return Err(CoreError::Parse("POSCAR too short".into()));
    }
    let comment = lines[0].trim();
    let scale: f64 = lines[1]
        .split_whitespace()
        .next()
        .ok_or_else(|| CoreError::Parse("missing POSCAR scale factor".into()))?
        .parse()
        .map_err(|_| CoreError::Parse("invalid POSCAR scale factor".into()))?;

    let mut lat = [[0.0_f64; 3]; 3];
    for r in 0..3 {
        let parts: Vec<&str> = lines[2 + r].split_whitespace().collect();
        if parts.len() < 3 {
            return Err(CoreError::Parse(format!("invalid POSCAR lattice row {}", r + 1)));
        }
        for c in 0..3 {
            lat[r][c] = parts[c]
                .parse::<f64>()
                .map_err(|_| CoreError::Parse("invalid POSCAR lattice component".into()))?
                * scale;
        }
    }

    let species: Vec<&str> = lines[5].split_whitespace().collect();
    let counts: Vec<usize> = lines[6]
        .split_whitespace()
        .map(|s| s.parse::<usize>())
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|_| CoreError::Parse("POSCAR line 7 must contain atom counts (VASP 5 format)".into()))?;
    if species.len() != counts.len() || species.is_empty() {
        return Err(CoreError::Parse("POSCAR species/count mismatch".into()));
    }

    let mut idx = 7usize;
    if idx < lines.len() && lines[idx].trim_start().to_ascii_lowercase().starts_with('s') {
        // Skip Selective dynamics line
        idx += 1;
    }
    if idx >= lines.len() {
        return Err(CoreError::Parse("POSCAR missing coordinate mode line".into()));
    }
    let mode = lines[idx].trim_start().to_ascii_lowercase();
    let is_direct = mode.starts_with('d');
    let is_cart = mode.starts_with('c') || mode.starts_with('k');
    if !is_direct && !is_cart {
        return Err(CoreError::Parse(format!(
            "unsupported POSCAR coordinate mode: {}",
            lines[idx].trim()
        )));
    }
    idx += 1;

    let mut mol = Molecule::new(if !name.is_empty() {
        name
    } else if !comment.is_empty() {
        comment
    } else {
        "POSCAR Structure"
    });

    // Compute Cell parameters (a, b, c, alpha, beta, gamma) from lattice row vectors
    let vlen = |v: [f64; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let vdot = |u: [f64; 3], v: [f64; 3]| u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
    let la = vlen(lat[0]);
    let lb = vlen(lat[1]);
    let lc = vlen(lat[2]);
    if la > 1e-6 && lb > 1e-6 && lc > 1e-6 {
        let alpha = (vdot(lat[1], lat[2]) / (lb * lc)).clamp(-1.0, 1.0).acos().to_degrees();
        let beta = (vdot(lat[0], lat[2]) / (la * lc)).clamp(-1.0, 1.0).acos().to_degrees();
        let gamma = (vdot(lat[0], lat[1]) / (la * lb)).clamp(-1.0, 1.0).acos().to_degrees();
        mol.cell = Some(Cell {
            a: la,
            b: lb,
            c: lc,
            alpha,
            beta,
            gamma,
            space_group: "P1".into(),
        });
    }

    for (sym, count) in species.iter().zip(counts.iter()) {
        let z = elements::by_symbol(sym)
            .map(|e| e.z)
            .ok_or_else(|| CoreError::UnknownElement((*sym).to_string()))?;
        for _ in 0..*count {
            if idx >= lines.len() {
                return Err(CoreError::Parse("unexpected EOF in POSCAR coordinates".into()));
            }
            let parts: Vec<&str> = lines[idx].split_whitespace().collect();
            idx += 1;
            if parts.len() < 3 {
                return Err(CoreError::Parse("invalid POSCAR coordinate line".into()));
            }
            let u: f64 = parts[0]
                .parse()
                .map_err(|_| CoreError::Parse("invalid POSCAR x".into()))?;
            let v: f64 = parts[1]
                .parse()
                .map_err(|_| CoreError::Parse("invalid POSCAR y".into()))?;
            let w: f64 = parts[2]
                .parse()
                .map_err(|_| CoreError::Parse("invalid POSCAR z".into()))?;
            let pos = if is_direct {
                [
                    u * lat[0][0] + v * lat[1][0] + w * lat[2][0],
                    u * lat[0][1] + v * lat[1][1] + w * lat[2][1],
                    u * lat[0][2] + v * lat[1][2] + w * lat[2][2],
                ]
            } else {
                [u * scale, v * scale, w * scale]
            };
            let atom = mol.alloc_atom(z, pos, [pos[0], pos[1]]);
            mol.atoms.push(atom);
        }
    }

    mol.reindex();
    mol.has_3d = true;
    mol.has_2d = true;
    if mol.atoms.len() <= 50_000 {
        infer_bonds_spatial(&mut mol);
    }
    Ok(mol)
}

/// Write VASP 5 `POSCAR` (Cartesian coordinates, preserving unit cell if set or auto-padding 10 Å box).
pub fn write_poscar(mol: &Molecule) -> String {
    let mut out = String::new();
    out.push_str(if mol.name.is_empty() {
        "MolForge POSCAR"
    } else {
        &mol.name
    });
    out.push_str("\n1.0\n");

    let lat = mol
        .cell
        .as_ref()
        .and_then(|c| c.matrix())
        .unwrap_or([[20.0, 0.0, 0.0], [0.0, 20.0, 0.0], [0.0, 0.0, 20.0]]);
    for row in &lat {
        out.push_str(&format!(
            "  {:>16.10}  {:>16.10}  {:>16.10}\n",
            row[0], row[1], row[2]
        ));
    }

    // Group atoms by element in order of first appearance
    let mut order_syms: Vec<&'static str> = Vec::new();
    let mut groups: HashMap<&'static str, Vec<[f64; 3]>> = HashMap::new();
    for a in &mol.atoms {
        let s = a.symbol();
        if !groups.contains_key(s) {
            order_syms.push(s);
        }
        groups.entry(s).or_default().push(a.pos);
    }
    out.push_str(&format!("  {}\n", order_syms.join(" ")));
    let counts: Vec<String> = order_syms
        .iter()
        .map(|s| groups[s].len().to_string())
        .collect();
    out.push_str(&format!("  {}\n", counts.join(" ")));
    out.push_str("Cartesian\n");
    for s in &order_syms {
        for p in &groups[s] {
            out.push_str(&format!("  {:>16.10}  {:>16.10}  {:>16.10}\n", p[0], p[1], p[2]));
        }
    }
    out
}

/// Decode text bytes with BOM-aware detection:
/// UTF-16LE BOM -> UTF-16BE BOM -> UTF-8 BOM -> UTF-8 -> GBK (GB18030) fallback.
pub fn decode_text_bytes(content: &[u8]) -> String {
    if content.starts_with(&[0xFF, 0xFE]) && content.len() >= 2 {
        let units: Vec<u16> = content[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if content.starts_with(&[0xFE, 0xFF]) && content.len() >= 2 {
        let units: Vec<u16> = content[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes(*c))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if content.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(&content[3..]).into_owned();
    }
    if let Ok(s) = std::str::from_utf8(content) {
        return s.to_string();
    }
    let (decoded, _, had_errors) = encoding_rs::GB18030.decode(content);
    if !had_errors {
        return decoded.into_owned();
    }
    String::from_utf8_lossy(content).into_owned()
}

/// Early-stop header reader (default 128 KiB) to probe huge `.fchk`/`.gro`/`.log`
/// files without loading multi-GB contents into RAM.
pub fn read_file_head(path: &std::path::Path, max_bytes: usize) -> Result<Vec<u8>> {
    use std::io::Read;
    let file = std::fs::File::open(path)?;
    let mut buf = Vec::with_capacity(max_bytes.min(131_072));
    file.take(max_bytes as u64).read_to_end(&mut buf)?;
    Ok(buf)
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct FchkHeaderProbe {
    pub file_bytes: u64,
    pub number_of_atoms: Option<usize>,
    pub number_of_basis: Option<usize>,
    pub charge: Option<i32>,
    pub multiplicity: Option<i32>,
    pub title: String,
}

/// Probe a Gaussian `.fchk` file using only its first 128 KiB (safe for multi-GB files).
pub fn probe_fchk_header(path: &std::path::Path) -> Result<FchkHeaderProbe> {
    let file_bytes = std::fs::metadata(path)?.len();
    let head = read_file_head(path, 131_072)?;
    let text = decode_text_bytes(&head);
    let mut lines = text.lines();
    let title = lines.next().unwrap_or("").trim().to_string();
    let mut number_of_atoms = None;
    let mut number_of_basis = None;
    let mut charge = None;
    let mut multiplicity = None;
    for line in lines {
        if line.starts_with("Number of atoms") {
            number_of_atoms = line.split_whitespace().last().and_then(|v| v.parse().ok());
        } else if line.starts_with("Number of basis functions") {
            number_of_basis = line.split_whitespace().last().and_then(|v| v.parse().ok());
        } else if line.starts_with("Charge") && line.contains("I") {
            charge = line.split_whitespace().last().and_then(|v| v.parse().ok());
        } else if line.starts_with("Multiplicity") && line.contains("I") {
            multiplicity = line.split_whitespace().last().and_then(|v| v.parse().ok());
        }
        if number_of_atoms.is_some()
            && number_of_basis.is_some()
            && charge.is_some()
            && multiplicity.is_some()
        {
            break;
        }
    }
    Ok(FchkHeaderProbe {
        file_bytes,
        number_of_atoms,
        number_of_basis,
        charge,
        multiplicity,
        title,
    })
}

/// Safe bounded file size guard (default 256 MiB) before full in-memory text/structure parse.
pub fn check_file_size_limit(path: &std::path::Path, max_bytes: u64) -> Result<u64> {
    let len = std::fs::metadata(path)?.len();
    if len > max_bytes {
        return Err(CoreError::Parse(format!(
            "文件过大（{} MB，上限 {} MB），请使用 128KB 头部探测或流式端点",
            len / (1024 * 1024),
            max_bytes / (1024 * 1024)
        )));
    }
    Ok(len)
}

pub fn open_by_extension(path: &str, content: &[u8]) -> Result<Molecule> {
    let lower = path.to_ascii_lowercase();
    let fname = std::path::Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let stem = std::path::Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Structure");

    let mut mol = if lower.ends_with(".mforge") {
        import_mforge_bytes(content)?
    } else {
        let text = decode_text_bytes(content);
        if lower.ends_with(".cdxml") {
            crate::cdxml::parse_cdxml(&text, stem)?
        } else if lower.ends_with(".pdb") || lower.ends_with(".ent") {
            parse_pdb(&text, stem)?
        } else if lower.ends_with(".mol") || lower.ends_with(".sdf") {
            parse_mol_v2000(&text, stem)?
        } else if lower.ends_with(".mol2") {
            parse_mol2(&text, stem)?
        } else if lower.ends_with(".vasp") || fname == "poscar" || fname == "contcar" || lower.ends_with(".poscar") {
            parse_poscar(&text, stem)?
        } else if lower.ends_with(".fchk") || lower.ends_with(".fch") {
            parse_fchk(&text, stem)?
        } else if lower.ends_with(".gjf") || lower.ends_with(".com") {
            parse_gjf(&text, stem)?
        } else {
            parse_xyz(&text, stem)?
        }
    };
    mol.source_path = Some(path.to_string());
    Ok(mol)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::build_preset;

    #[test]
    fn roundtrip_mforge_and_xyz() {
        let mol = build_preset("caffeine").unwrap();
        let bytes = export_mforge_bytes(&mol).unwrap();
        let restored = import_mforge_bytes(&bytes).unwrap();
        assert_eq!(restored.atoms.len(), mol.atoms.len());
        assert_eq!(restored.bonds.len(), mol.bonds.len());

        let xyz = write_xyz(&mol);
        let parsed = parse_xyz(&xyz, "caffeine").unwrap();
        assert_eq!(parsed.atoms.len(), mol.atoms.len());
    }
}
