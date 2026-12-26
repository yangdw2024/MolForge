//! SSOT single-molecule folder export, hand-edited `.cdxml` reverse-sync (strictly read-only
//! on user-edited `.cdxml`), and pure-Rust OOXML deduplicated-media `.xlsx` batch publisher
//! (powered by the existing `zip` crate — 8,000+ rows with shared PNGs stay ~10 MB).

use crate::cdxml::{self, CdxmlExportOptions};
use crate::io;
use crate::linter;
use crate::model::Molecule;
use crate::summary;
use crate::{CoreError, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SsotInfoJson {
    pub name: String,
    pub role: String,
    pub formula: String,
    pub molecular_weight: f64,
    pub num_atoms: usize,
    pub num_bonds: usize,
    pub lint_ok: bool,
    pub clash_count: usize,
    pub error_count: usize,
    pub source_note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SsotExportResult {
    pub folder: String,
    pub files: Vec<String>,
    pub info: SsotInfoJson,
}

fn safe_stem(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "molecule".to_string()
    } else {
        cleaned
    }
}

/// Export a single-molecule SSOT archive folder containing:
/// `info.json`, `<Name>.cdxml`, `<Name>.mol`, and `<Name>.svg`.
pub fn export_ssot_folder(
    mol: &Molecule,
    out_dir: &Path,
    role: &str,
    source_note: &str,
    svg_content: Option<&str>,
) -> Result<SsotExportResult> {
    let stem = safe_stem(&mol.name);
    let mol_dir = out_dir.join(&stem);
    std::fs::create_dir_all(&mol_dir)?;

    let lint = linter::lint_molecule(mol, &[]);
    let info = SsotInfoJson {
        name: mol.name.clone(),
        role: role.to_string(),
        formula: summary::formula(mol),
        molecular_weight: summary::molecular_weight(mol),
        num_atoms: mol.atoms.len(),
        num_bonds: mol.bonds.len(),
        lint_ok: lint.ok,
        clash_count: lint.clash_count,
        error_count: lint.error_count,
        source_note: source_note.to_string(),
    };

    let mut files = Vec::new();
    let info_path = mol_dir.join("info.json");
    std::fs::write(&info_path, serde_json::to_vec_pretty(&info).map_err(|e| CoreError::Parse(e.to_string()))?)?;
    files.push(info_path.to_string_lossy().to_string());

    let cdxml_path = mol_dir.join(format!("{stem}.cdxml"));
    let cdxml_opts = CdxmlExportOptions {
        style: mol.style_2d,
        multipage: true,
        include_annotations: true,
    };
    std::fs::write(&cdxml_path, cdxml::write_cdxml(mol, &cdxml_opts))?;
    files.push(cdxml_path.to_string_lossy().to_string());

    let mol_path = mol_dir.join(format!("{stem}.mol"));
    std::fs::write(&mol_path, io::write_mol_v2000(mol))?;
    files.push(mol_path.to_string_lossy().to_string());

    if let Some(svg) = svg_content {
        let svg_path = mol_dir.join(format!("{stem}.svg"));
        std::fs::write(&svg_path, svg)?;
        files.push(svg_path.to_string_lossy().to_string());
    }

    Ok(SsotExportResult {
        folder: mol_dir.to_string_lossy().to_string(),
        files,
        info,
    })
}

/// Strictly read-only reverse-sync from a user-edited `.cdxml`:
/// Reads the `.cdxml`, NEVER writes/overwrites it, and updates only derived `info.json` + `.mol`.
pub fn reverse_sync_from_cdxml(cdxml_path: &Path) -> Result<SsotExportResult> {
    let raw = std::fs::read(cdxml_path)?;
    let xml = io::decode_text_bytes(&raw);
    let stem = cdxml_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("molecule");
    let mol = cdxml::parse_cdxml(&xml, stem)?;
    let parent = cdxml_path
        .parent()
        .ok_or_else(|| CoreError::InvalidOp("CDXML 缺少父目录".into()))?;

    let lint = linter::lint_molecule(&mol, &[]);
    let info = SsotInfoJson {
        name: mol.name.clone(),
        role: "synced".into(),
        formula: summary::formula(&mol),
        molecular_weight: summary::molecular_weight(&mol),
        num_atoms: mol.atoms.len(),
        num_bonds: mol.bonds.len(),
        lint_ok: lint.ok,
        clash_count: lint.clash_count,
        error_count: lint.error_count,
        source_note: format!("reverse-synced from {}", cdxml_path.file_name().and_then(|s| s.to_str()).unwrap_or("")),
    };

    let mut files = Vec::new();
    let info_path = parent.join("info.json");
    std::fs::write(&info_path, serde_json::to_vec_pretty(&info).map_err(|e| CoreError::Parse(e.to_string()))?)?;
    files.push(info_path.to_string_lossy().to_string());

    let mol_path = parent.join(format!("{}.mol", safe_stem(stem)));
    std::fs::write(&mol_path, io::write_mol_v2000(&mol))?;
    files.push(mol_path.to_string_lossy().to_string());

    Ok(SsotExportResult {
        folder: parent.to_string_lossy().to_string(),
        files,
        info,
    })
}

fn collect_files_by_ext(root: &Path, recursive: bool, target_ext: &str, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut sorted: Vec<std::path::PathBuf> = entries.filter_map(|e| e.ok().map(|x| x.path())).collect();
    sorted.sort();
    for p in sorted {
        let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if name.starts_with('.') || matches!(name, "node_modules" | "target" | "dist" | "out") {
            continue;
        }
        if p.is_dir() {
            if recursive {
                collect_files_by_ext(&p, true, target_ext, out);
            }
        } else if p
            .extension()
            .and_then(|s| s.to_str())
            .map(|e| e.eq_ignore_ascii_case(target_ext))
            .unwrap_or(false)
        {
            out.push(p);
        }
    }
}

/// Batch read-only reverse-sync across a folder (optionally recursive across a master library directory).
/// Never modifies any `.cdxml` file; only updates derived `info.json` and `.mol` next to each `.cdxml`.
pub fn reverse_sync_cdxml_directory(root_dir: &Path, recursive: bool) -> Result<Vec<SsotExportResult>> {
    if !root_dir.is_dir() {
        return Err(CoreError::InvalidOp(format!(
            "目录不存在: {}",
            root_dir.display()
        )));
    }
    let mut cdxmls = Vec::new();
    collect_files_by_ext(root_dir, recursive, "cdxml", &mut cdxmls);
    let mut results = Vec::with_capacity(cdxmls.len());
    for cp in cdxmls {
        if let Ok(res) = reverse_sync_from_cdxml(&cp) {
            results.push(res);
        }
    }
    Ok(results)
}

/// Scan an SSOT library directory (containing `info.json` or `.cdxml`/`.mol` subfolders and optional `.png`
/// structure thumbnails) and compile a SHA-256 deduplicated-media OOXML `.xlsx` ledger.
pub fn export_ssot_directory_to_dedup_xlsx(source_dir: &Path) -> Result<(Vec<u8>, XlsxExportStats)> {
    if !source_dir.is_dir() {
        return Err(CoreError::InvalidOp(format!(
            "SSOT 源目录不存在: {}",
            source_dir.display()
        )));
    }
    let mut info_files = Vec::new();
    collect_files_by_ext(source_dir, true, "json", &mut info_files);
    info_files.retain(|p| {
        p.file_name()
            .and_then(|s| s.to_str())
            .map(|n| n.eq_ignore_ascii_case("info.json"))
            .unwrap_or(false)
    });

    let mut rows = Vec::new();
    if !info_files.is_empty() {
        for ip in info_files {
            let Ok(bytes) = std::fs::read(&ip) else { continue };
            let Ok(info) = serde_json::from_slice::<SsotInfoJson>(&bytes) else { continue };
            let folder = ip.parent().unwrap_or(source_dir);
            let mut png_bytes: Option<Vec<u8>> = None;
            let stem_png = folder.join(format!("{}.png", safe_stem(&info.name)));
            if stem_png.is_file() {
                png_bytes = std::fs::read(&stem_png).ok();
            } else if let Ok(rd) = std::fs::read_dir(folder) {
                for ent in rd.flatten() {
                    let ep = ent.path();
                    if ep
                        .extension()
                        .and_then(|s| s.to_str())
                        .map(|e| e.eq_ignore_ascii_case("png"))
                        .unwrap_or(false)
                    {
                        png_bytes = std::fs::read(&ep).ok();
                        break;
                    }
                }
            }
            rows.push(XlsxImageRow {
                cells: vec![
                    info.name,
                    info.role,
                    info.formula,
                    format!("{:.3}", info.molecular_weight),
                    info.num_atoms.to_string(),
                    info.num_bonds.to_string(),
                    if info.lint_ok { "PASS".into() } else { "WARN".into() },
                    info.clash_count.to_string(),
                    info.source_note,
                    String::new(),
                ],
                image_png: png_bytes,
            });
        }
    } else {
        let mut cdxmls = Vec::new();
        collect_files_by_ext(source_dir, true, "cdxml", &mut cdxmls);
        for cp in cdxmls {
            let Ok(raw) = std::fs::read(&cp) else { continue };
            let xml = io::decode_text_bytes(&raw);
            let stem = cp.file_stem().and_then(|s| s.to_str()).unwrap_or("molecule");
            let Ok(mol) = cdxml::parse_cdxml(&xml, stem) else { continue };
            let lint = linter::lint_molecule(&mol, &[]);
            let png_candidate = cp.with_extension("png");
            let image_png = if png_candidate.is_file() {
                std::fs::read(&png_candidate).ok()
            } else {
                None
            };
            rows.push(XlsxImageRow {
                cells: vec![
                    mol.name.clone(),
                    "cdxml".into(),
                    summary::formula(&mol),
                    format!("{:.3}", summary::molecular_weight(&mol)),
                    mol.atoms.len().to_string(),
                    mol.bonds.len().to_string(),
                    if lint.ok { "PASS".into() } else { "WARN".into() },
                    lint.clash_count.to_string(),
                    cp.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string(),
                    String::new(),
                ],
                image_png,
            });
        }
    }

    let headers = vec![
        "Name".into(),
        "Role".into(),
        "Formula".into(),
        "MW (Da)".into(),
        "Atoms".into(),
        "Bonds".into(),
        "Lint".into(),
        "Clashes".into(),
        "Source Note".into(),
        "Structure".into(),
    ];
    build_dedup_xlsx(&headers, &rows, 9)
}

#[derive(Debug, Clone)]
pub struct XlsxImageRow {
    pub cells: Vec<String>,
    /// Optional PNG bytes to embed in the image column (deduplicated by SHA-256).
    pub image_png: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XlsxExportStats {
    pub rows: usize,
    pub total_image_refs: usize,
    pub unique_media_files: usize,
    pub zip_bytes: usize,
}

fn xml_esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn col_letter(idx: usize) -> String {
    let mut n = idx;
    let mut s = String::new();
    loop {
        s.insert(0, (b'A' + (n % 26) as u8) as char);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    s
}

/// Build an OOXML `.xlsx` workbook with SHA-256 deduplicated PNG media in `xl/media/`.
/// Multiple rows sharing the exact same PNG bytes reference the same `r:embed` relationship ID.
pub fn build_dedup_xlsx(
    headers: &[String],
    rows: &[XlsxImageRow],
    image_col_idx: usize,
) -> Result<(Vec<u8>, XlsxExportStats)> {
    let mut buf = std::io::Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(&mut buf);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    // Deduplicate PNG images by SHA-256
    let mut hash_to_media: HashMap<[u8; 32], usize> = HashMap::new();
    let mut media_blobs: Vec<Vec<u8>> = Vec::new();
    let mut row_media: Vec<Option<usize>> = Vec::with_capacity(rows.len());
    let mut total_image_refs = 0usize;

    for row in rows {
        if let Some(png) = &row.image_png {
            let mut hasher = Sha256::new();
            hasher.update(png);
            let digest: [u8; 32] = hasher.finalize().into();
            let media_idx = *hash_to_media.entry(digest).or_insert_with(|| {
                let idx = media_blobs.len() + 1;
                media_blobs.push(png.clone());
                idx
            });
            row_media.push(Some(media_idx));
            total_image_refs += 1;
        } else {
            row_media.push(None);
        }
    }

    let has_images = !media_blobs.is_empty();

    // [Content_Types].xml
    let mut ct = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Default Extension="png" ContentType="image/png"/>
  <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
  <Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
    );
    if has_images {
        ct.push_str("\n  <Override PartName=\"/xl/drawings/drawing1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.drawing+xml\"/>");
    }
    ct.push_str("\n</Types>");
    zip.start_file("[Content_Types].xml", opts).map_err(|e| CoreError::Parse(e.to_string()))?;
    zip.write_all(ct.as_bytes())?;

    // _rels/.rels
    let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#;
    zip.start_file("_rels/.rels", opts).map_err(|e| CoreError::Parse(e.to_string()))?;
    zip.write_all(root_rels.as_bytes())?;

    // xl/workbook.xml
    let wb = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets><sheet name="MolForge" sheetId="1" r:id="rId1"/></sheets>
</workbook>"#;
    zip.start_file("xl/workbook.xml", opts).map_err(|e| CoreError::Parse(e.to_string()))?;
    zip.write_all(wb.as_bytes())?;

    // xl/_rels/workbook.xml.rels
    let wb_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
</Relationships>"#;
    zip.start_file("xl/_rels/workbook.xml.rels", opts).map_err(|e| CoreError::Parse(e.to_string()))?;
    zip.write_all(wb_rels.as_bytes())?;

    // xl/worksheets/sheet1.xml
    let mut sheet = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheetData>"#,
    );
    // Header row
    sheet.push_str("\n    <row r=\"1\">");
    for (ci, h) in headers.iter().enumerate() {
        let cell_ref = format!("{}1", col_letter(ci));
        sheet.push_str(&format!(
            "<c r=\"{cell_ref}\" t=\"inlineStr\"><is><t>{}</t></is></c>",
            xml_esc(h)
        ));
    }
    sheet.push_str("</row>");
    // Data rows
    for (ri, row) in rows.iter().enumerate() {
        let rnum = ri + 2;
        sheet.push_str(&format!("\n    <row r=\"{rnum}\" ht=\"48\" customHeight=\"1\">"));
        for (ci, val) in row.cells.iter().enumerate() {
            let cell_ref = format!("{}{rnum}", col_letter(ci));
            sheet.push_str(&format!(
                "<c r=\"{cell_ref}\" t=\"inlineStr\"><is><t>{}</t></is></c>",
                xml_esc(val)
            ));
        }
        sheet.push_str("</row>");
    }
    sheet.push_str("\n  </sheetData>");
    if has_images {
        sheet.push_str("\n  <drawing r:id=\"rId1\"/>");
    }
    sheet.push_str("\n</worksheet>");
    zip.start_file("xl/worksheets/sheet1.xml", opts).map_err(|e| CoreError::Parse(e.to_string()))?;
    zip.write_all(sheet.as_bytes())?;

    if has_images {
        // xl/worksheets/_rels/sheet1.xml.rels
        let srels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing" Target="../drawings/drawing1.xml"/>
</Relationships>"#;
        zip.start_file("xl/worksheets/_rels/sheet1.xml.rels", opts).map_err(|e| CoreError::Parse(e.to_string()))?;
        zip.write_all(srels.as_bytes())?;

        // xl/drawings/_rels/drawing1.xml.rels (ONE entry per UNIQUE media file)
        let mut drels = String::from(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        );
        for i in 1..=media_blobs.len() {
            drels.push_str(&format!(
                "\n  <Relationship Id=\"rId{i}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/image{i}.png\"/>"
            ));
        }
        drels.push_str("\n</Relationships>");
        zip.start_file("xl/drawings/_rels/drawing1.xml.rels", opts).map_err(|e| CoreError::Parse(e.to_string()))?;
        zip.write_all(drels.as_bytes())?;

        // xl/drawings/drawing1.xml (shared r:embed references!)
        let mut drawing = String::from(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        );
        for (ri, m_opt) in row_media.iter().enumerate() {
            let Some(mid) = m_opt else { continue };
            let row0 = ri + 1; // 0-based row after header
            let row1 = row0 + 1;
            let col0 = image_col_idx;
            let col1 = image_col_idx + 1;
            drawing.push_str(&format!(
                r#"
  <xdr:twoCellAnchor>
    <xdr:from><xdr:col>{col0}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{row0}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from>
    <xdr:to><xdr:col>{col1}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{row1}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>
    <xdr:pic>
      <xdr:nvPicPr><xdr:cNvPr id="{}" name="Structure {}"/><xdr:cNvPicPr/></xdr:nvPicPr>
      <xdr:blipFill><a:blip r:embed="rId{mid}"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill>
      <xdr:spPr><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr>
    </xdr:pic>
    <xdr:clientData/>
  </xdr:twoCellAnchor>"#,
                ri + 2,
                ri + 1
            ));
        }
        drawing.push_str("\n</xdr:wsDr>");
        zip.start_file("xl/drawings/drawing1.xml", opts).map_err(|e| CoreError::Parse(e.to_string()))?;
        zip.write_all(drawing.as_bytes())?;

        // Write unique PNG blobs once
        let store_opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (idx, png) in media_blobs.iter().enumerate() {
            zip.start_file(format!("xl/media/image{}.png", idx + 1), store_opts)
                .map_err(|e| CoreError::Parse(e.to_string()))?;
            zip.write_all(png)?;
        }
    }

    zip.finish().map_err(|e| CoreError::Parse(e.to_string()))?;
    let bytes = buf.into_inner();
    let stats = XlsxExportStats {
        rows: rows.len(),
        total_image_refs,
        unique_media_files: media_blobs.len(),
        zip_bytes: bytes.len(),
    };
    Ok((bytes, stats))
}
