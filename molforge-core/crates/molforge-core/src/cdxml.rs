//! Pure-Rust native ChemDraw `.cdxml` bidirectional reader & publication writer.
//!
//! Zero external dependencies / zero Python required.
//! Supports:
//! - `<CDXML>` document styling (`OscBold`, `Acs1996`, `Rsc`, `Wiley`, `Angew`)
//! - Automatic horizontal multi-page pagination (`WidthPages`) for long polymers
//! - Atoms (`<n>`): `id`, `p` (2D pt coords), `Element`, `Charge`, `Label` / `<t><s>`
//! - Bonds (`<b>`): `B`, `E`, `Order` (1/2/3/1.5), `Display` (`WedgeBegin`, `WedgedHashBegin`, `Wavy`, `Bold`, `Dash`, `Dative`)
//! - Annotations (`<graphic>`, `<t>`): reaction arrows (single/reversible/resonance), polymer brackets `[ ]_n`, text labels.

use crate::elements;
use crate::model::{AtomId, BondStereo, CanvasAnnotation, Molecule, StylePreset2D};
use crate::{CoreError, Result};
use std::collections::HashMap;
use std::fmt::Write as _;

const DEFAULT_ANGSTROM_PER_BOND: f64 = 1.50;
const SINGLE_PAGE_WIDTH_PT: f64 = 540.0;
const PAGE_HEIGHT_PT: f64 = 720.0;
const PAGE_MARGIN_PT: f64 = 36.0;

#[derive(Debug, Clone)]
pub struct CdxmlExportOptions {
    pub style: StylePreset2D,
    pub multipage: bool,
    pub include_annotations: bool,
}

impl Default for CdxmlExportOptions {
    fn default() -> Self {
        Self {
            style: StylePreset2D::OscBold,
            multipage: true,
            include_annotations: true,
        }
    }
}

/// Escape XML attribute / text content safely.
fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Unescape common XML entities.
fn xml_unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            if let Some(semi_rel) = bytes[i..].iter().position(|&b| b == b';') {
                let ent = &s[i + 1..i + semi_rel];
                let decoded = match ent {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                        u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32)
                    }
                    _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
                    _ => None,
                };
                if let Some(c) = decoded {
                    out.push(c);
                    i += semi_rel + 1;
                    continue;
                }
            }
        }
        let Some(ch) = s[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Parse XML attributes inside a tag body (after tag name, before `>` or `/>`).
fn parse_attrs(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] == b'/' || bytes[i] == b'>' {
            break;
        }
        let key_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' && bytes[i] != b'/' && bytes[i] != b'>' {
            i += 1;
        }
        let key = &raw[key_start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let val = if bytes[i] == b'"' || bytes[i] == b'\'' {
            let quote = bytes[i];
            i += 1;
            let vs = i;
            while i < bytes.len() && bytes[i] != quote {
                i += 1;
            }
            let v = &raw[vs..i];
            if i < bytes.len() {
                i += 1;
            }
            v
        } else {
            let vs = i;
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'/' && bytes[i] != b'>' {
                i += 1;
            }
            &raw[vs..i]
        };
        if !key.is_empty() {
            map.insert(key.to_string(), xml_unescape(val));
        }
    }
    map
}

fn parse_pair(s: &str) -> Option<[f64; 2]> {
    let mut it = s.split_whitespace();
    let x = it.next()?.parse::<f64>().ok()?;
    let y = it.next()?.parse::<f64>().ok()?;
    if x.is_finite() && y.is_finite() {
        Some([x, y])
    } else {
        None
    }
}

fn parse_quad(s: &str) -> Option<([f64; 2], [f64; 2])> {
    let mut it = s.split_whitespace();
    let x1 = it.next()?.parse::<f64>().ok()?;
    let y1 = it.next()?.parse::<f64>().ok()?;
    let x2 = it.next()?.parse::<f64>().ok()?;
    let y2 = it.next()?.parse::<f64>().ok()?;
    if [x1, y1, x2, y2].iter().all(|v| v.is_finite()) {
        Some(([x1, y1], [x2, y2]))
    } else {
        None
    }
}

fn stereo_to_cdxml(stereo: BondStereo) -> Option<&'static str> {
    match stereo {
        BondStereo::None => None,
        BondStereo::Wedge => Some("WedgeBegin"),
        BondStereo::Dash => Some("WedgedHashBegin"),
        BondStereo::Wavy => Some("Wavy"),
        BondStereo::Bold => Some("Bold"),
        BondStereo::Dative => Some("Dative"),
        BondStereo::Either => Some("Wavy"),
    }
}

fn cdxml_to_stereo(display: &str) -> BondStereo {
    match display.trim() {
        "WedgeBegin" | "WedgeEnd" => BondStereo::Wedge,
        "WedgedHashBegin" | "WedgedHashEnd" | "Hash" | "Dash" => BondStereo::Dash,
        "Wavy" => BondStereo::Wavy,
        "Bold" => BondStereo::Bold,
        "Dative" => BondStereo::Dative,
        _ => BondStereo::None,
    }
}

/// Write a `Molecule` (including stereo bonds, charges, annotations, and publication style)
/// to a ChemDraw-compatible `.cdxml` XML string.
pub fn write_cdxml(mol: &Molecule, opts: &CdxmlExportOptions) -> String {
    let m = opts.style.metrics();
    let bond_len_pt = m.bond_length_pt;

    // Determine median 2D bond length in molecule units to map to target pt length.
    let mut blens: Vec<f64> = mol
        .bonds
        .iter()
        .filter_map(|b| {
            let a = mol.atom(b.a)?;
            let c = mol.atom(b.b)?;
            let d = (c.pos2[0] - a.pos2[0]).hypot(c.pos2[1] - a.pos2[1]);
            if d > 0.05 && d.is_finite() {
                Some(d)
            } else {
                None
            }
        })
        .collect();
    blens.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let med_len = if blens.is_empty() {
        DEFAULT_ANGSTROM_PER_BOND
    } else {
        blens[blens.len() / 2]
    };
    let pt_per_unit = bond_len_pt / med_len;

    // Compute bounds in molecule coordinates
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    if !mol.atoms.is_empty() {
        min_x = f64::INFINITY;
        max_x = f64::NEG_INFINITY;
        min_y = f64::INFINITY;
        max_y = f64::NEG_INFINITY;
        for a in &mol.atoms {
            min_x = min_x.min(a.pos2[0]);
            max_x = max_x.max(a.pos2[0]);
            min_y = min_y.min(a.pos2[1]);
            max_y = max_y.max(a.pos2[1]);
        }
    }
    let width_pt = (max_x - min_x).max(2.0) * pt_per_unit + PAGE_MARGIN_PT * 2.0;
    let width_pages = if opts.multipage && width_pt > SINGLE_PAGE_WIDTH_PT {
        (width_pt / SINGLE_PAGE_WIDTH_PT).ceil() as usize
    } else {
        1
    };
    let page_w = SINGLE_PAGE_WIDTH_PT * width_pages as f64;
    let cx_mol = 0.5 * (min_x + max_x);
    let cy_mol = 0.5 * (min_y + max_y);
    let cx_pt = page_w * 0.5;
    let cy_pt = PAGE_HEIGHT_PT * 0.35;

    // CDXML Y-axis points downward; molecule 2D Y-axis points upward.
    let to_pt = |p: [f64; 2]| -> (f64, f64) {
        (
            cx_pt + (p[0] - cx_mol) * pt_per_unit,
            cy_pt - (p[1] - cy_mol) * pt_per_unit,
        )
    };

    let mut out = String::with_capacity(2048 + mol.atoms.len() * 96 + mol.bonds.len() * 96);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<!DOCTYPE CDXML SYSTEM \"http://www.cambridgesoft.com/xml/cdxml.dtd\">\n");
    let _ = writeln!(
        out,
        "<CDXML CreationProgram=\"MolForge Studio\" Name=\"{}\" BondLength=\"{:.2}\" LineWidth=\"{:.2}\" BoldWidth=\"{:.2}\" HashSpacing=\"{:.2}\" MarginWidth=\"{:.2}\" BondSpacing=\"{:.1}\" LabelFont=\"3\" LabelSize=\"{:.1}\" StylePreset=\"{}\">",
        xml_escape(&mol.name),
        m.bond_length_pt,
        m.line_width_pt,
        m.bold_width_pt,
        m.hash_spacing_pt,
        m.margin_width_pt,
        m.bond_spacing_pct,
        m.font_size_pt,
        opts.style.as_str()
    );
    out.push_str("  <fonttable>\n");
    let _ = writeln!(
        out,
        "    <font id=\"3\" charset=\"iso-8859-1\" name=\"{}\"/>",
        m.font_family
    );
    out.push_str("  </fonttable>\n");
    let _ = writeln!(
        out,
        "  <page id=\"1\" BoundingBox=\"0 0 {:.2} {:.2}\" WidthPages=\"{}\" HeightPages=\"1\" HeaderPosition=\"36\" FooterPosition=\"36\">",
        page_w, PAGE_HEIGHT_PT, width_pages
    );
    out.push_str("    <fragment id=\"2\">\n");

    let mut atom_xml_id: HashMap<AtomId, usize> = HashMap::with_capacity(mol.atoms.len());
    let mut next_id = 10usize;
    for a in &mol.atoms {
        let nid = next_id;
        next_id += 1;
        atom_xml_id.insert(a.id, nid);
        let (px, py) = to_pt(a.pos2);
        let has_extra = a.label_override.is_some();
        let _ = write!(
            out,
            "      <n id=\"{nid}\" p=\"{px:.2} {py:.2}\" Element=\"{}\"",
            a.z
        );
        if a.charge != 0 {
            let _ = write!(out, " Charge=\"{}\"", a.charge);
        }
        if a.z == 6 && a.charge == 0 && a.label_override.is_none() {
            // standard skeletal carbon
        } else if a.z != 6 && a.label_override.is_none() {
            let _ = write!(out, " Label=\"{}\"", xml_escape(elements::symbol_of(a.z)));
        }
        if let Some(ap) = a.attachment_point {
            let _ = write!(out, " ExternalConnectionNum=\"{ap}\"");
        }
        if a.lock_2d {
            out.push_str(" MolForgeLock=\"1\"");
        }
        if has_extra {
            let lbl = a.label_override.as_deref().unwrap_or("");
            let _ = write!(out, " NodeType=\"Nickname\" Nickname=\"{}\">", xml_escape(lbl));
            let _ = writeln!(
                out,
                "<t p=\"{px:.2} {py:.2}\"><s font=\"3\" size=\"{:.1}\">{}</s></t></n>",
                m.font_size_pt,
                xml_escape(lbl)
            );
        } else {
            out.push_str("/>\n");
        }
    }

    for b in &mol.bonds {
        let (Some(&ba), Some(&bb)) = (atom_xml_id.get(&b.a), atom_xml_id.get(&b.b)) else {
            continue;
        };
        let bid = next_id;
        next_id += 1;
        let ord_str = if b.aromatic || b.order == 4 {
            "1.5".to_string()
        } else {
            b.order.clamp(1, 3).to_string()
        };
        let _ = write!(
            out,
            "      <b id=\"{bid}\" B=\"{ba}\" E=\"{bb}\" Order=\"{ord_str}\""
        );
        if let Some(disp) = stereo_to_cdxml(b.stereo) {
            let _ = write!(out, " Display=\"{disp}\"");
        }
        out.push_str("/>\n");
    }

    out.push_str("    </fragment>\n");

    if opts.include_annotations {
        for ann in &mol.annotations {
            let aid = next_id;
            next_id += 1;
            match ann {
                CanvasAnnotation::Arrow {
                    start,
                    end,
                    style,
                    label_top,
                    label_bottom,
                    ..
                } => {
                    let (sx, sy) = to_pt(*start);
                    let (ex, ey) = to_pt(*end);
                    let arrow_type = match style.as_str() {
                        "reversible" => "Equilibrium",
                        "resonance" => "Resonance",
                        "retro" => "Retrosynthetic",
                        _ => "FullHead",
                    };
                    let _ = writeln!(
                        out,
                        "    <graphic id=\"{aid}\" BoundingBox=\"{sx:.2} {sy:.2} {ex:.2} {ey:.2}\" GraphicType=\"Line\" ArrowType=\"{arrow_type}\" HeadSize=\"1000\"/>"
                    );
                    if let Some(lt) = label_top.as_deref().filter(|s| !s.is_empty()) {
                        let mx = 0.5 * (sx + ex);
                        let my = 0.5 * (sy + ey) - 8.0;
                        let _ = writeln!(
                            out,
                            "    <t id=\"{next_id}\" p=\"{mx:.2} {my:.2}\" CaptionJustification=\"Center\"><s font=\"3\" size=\"{:.1}\">{}</s></t>",
                            m.font_size_pt,
                            xml_escape(lt)
                        );
                        next_id += 1;
                    }
                    if let Some(lb) = label_bottom.as_deref().filter(|s| !s.is_empty()) {
                        let mx = 0.5 * (sx + ex);
                        let my = 0.5 * (sy + ey) + 12.0;
                        let _ = writeln!(
                            out,
                            "    <t id=\"{next_id}\" p=\"{mx:.2} {my:.2}\" CaptionJustification=\"Center\"><s font=\"3\" size=\"{:.1}\">{}</s></t>",
                            m.font_size_pt,
                            xml_escape(lb)
                        );
                        next_id += 1;
                    }
                }
                CanvasAnnotation::Bracket {
                    min,
                    max,
                    subscript,
                    shape,
                    ..
                } => {
                    let (x1, y1) = to_pt([min[0], max[1]]);
                    let (x2, y2) = to_pt([max[0], min[1]]);
                    let btype = match shape.as_str() {
                        "round" => "RoundPair",
                        "curly" => "CurlyPair",
                        _ => "SquarePair",
                    };
                    let _ = writeln!(
                        out,
                        "    <graphic id=\"{aid}\" BoundingBox=\"{x1:.2} {y1:.2} {x2:.2} {y2:.2}\" GraphicType=\"Bracket\" BracketType=\"{btype}\" BracketUsage=\"SRU\" RepeatCount=\"{}\"/>",
                        xml_escape(subscript)
                    );
                }
                CanvasAnnotation::Text {
                    pos,
                    text,
                    font_size,
                    bold,
                    ..
                } => {
                    let (px, py) = to_pt(*pos);
                    let face = if *bold { " face=\"1\"" } else { "" };
                    let _ = writeln!(
                        out,
                        "    <t id=\"{aid}\" p=\"{px:.2} {py:.2}\"><s font=\"3\" size=\"{font_size:.1}\"{face}>{}</s></t>",
                        xml_escape(text)
                    );
                }
            }
        }
    }

    out.push_str("  </page>\n</CDXML>\n");
    out
}

/// Parse a ChemDraw `.cdxml` XML document into a `Molecule` preserving 2D coordinates,
/// bond orders, stereochemistry (`Wedge`/`Dash`/`Wavy`/`Bold`/`Dative`), charges,
/// polymer brackets, reaction arrows, and text captions.
pub fn parse_cdxml(xml: &str, fallback_name: &str) -> Result<Molecule> {
    let mut name = fallback_name.to_string();
    let mut bond_len_pt = 14.40_f64;
    let mut style = StylePreset2D::OscBold;

    struct RawNode {
        id: String,
        p: [f64; 2],
        z: u8,
        charge: i8,
        label_override: Option<String>,
        attachment_point: Option<u8>,
        lock_2d: bool,
    }
    struct RawBond {
        b: String,
        e: String,
        order: u8,
        aromatic: bool,
        stereo: BondStereo,
    }

    let mut nodes: Vec<RawNode> = Vec::new();
    let mut bonds: Vec<RawBond> = Vec::new();
    let mut annotations: Vec<CanvasAnnotation> = Vec::new();
    let mut next_ann_id = 1u32;

    let mut in_node_idx: Option<usize> = None;
    let mut in_standalone_text: Option<([f64; 2], String, f64, bool)> = None;
    let mut in_text_buf = String::new();
    let mut in_text_size = 12.0_f64;
    let mut in_text_bold = false;

    let mut pos = 0usize;
    let len = xml.len();
    while pos < len {
        let Some(lt_rel) = xml[pos..].find('<') else {
            if in_standalone_text.is_some() || in_node_idx.is_some() {
                in_text_buf.push_str(&xml_unescape(&xml[pos..]));
            }
            break;
        };
        if lt_rel > 0 && (in_standalone_text.is_some() || in_node_idx.is_some()) {
            in_text_buf.push_str(&xml_unescape(&xml[pos..pos + lt_rel]));
        }
        let tag_start = pos + lt_rel;
        if xml[tag_start..].starts_with("<!--") {
            pos = xml[tag_start + 4..]
                .find("-->")
                .map(|r| tag_start + 4 + r + 3)
                .unwrap_or(len);
            continue;
        }
        if xml[tag_start..].starts_with("<?") || xml[tag_start..].starts_with("<!") {
            pos = xml[tag_start..]
                .find('>')
                .map(|r| tag_start + r + 1)
                .unwrap_or(len);
            continue;
        }
        let Some(gt_rel) = xml[tag_start..].find('>') else {
            return Err(CoreError::Parse("unclosed XML tag in CDXML".into()));
        };
        let inside = xml[tag_start + 1..tag_start + gt_rel].trim();
        pos = tag_start + gt_rel + 1;

        if let Some(close_name) = inside.strip_prefix('/') {
            let cname = close_name.trim();
            if cname == "n" {
                if let Some(ni) = in_node_idx.take() {
                    let trimmed = in_text_buf.trim();
                    if !trimmed.is_empty() && nodes[ni].label_override.is_none() {
                        nodes[ni].label_override = Some(trimmed.to_string());
                    }
                    in_text_buf.clear();
                }
            } else if cname == "t" {
                if let Some((tp, _, fsz, bold)) = in_standalone_text.take() {
                    let txt = in_text_buf.trim().to_string();
                    if !txt.is_empty() {
                        annotations.push(CanvasAnnotation::Text {
                            id: next_ann_id,
                            pos: tp,
                            text: txt,
                            font_size: fsz,
                            bold,
                        });
                        next_ann_id += 1;
                    }
                    in_text_buf.clear();
                }
            }
            continue;
        }

        let self_closing = inside.ends_with('/');
        let body = if self_closing {
            inside[..inside.len() - 1].trim()
        } else {
            inside
        };
        let name_end = body
            .find(|c: char| c.is_ascii_whitespace() || c == '/')
            .unwrap_or(body.len());
        let tag_name = &body[..name_end];
        let attrs = parse_attrs(&body[name_end..]);

        match tag_name {
            "CDXML" => {
                if let Some(n) = attrs.get("Name").filter(|s| !s.trim().is_empty()) {
                    name = n.trim().to_string();
                }
                if let Some(bl) = attrs.get("BondLength").and_then(|s| s.parse::<f64>().ok()) {
                    if bl > 2.0 && bl.is_finite() {
                        bond_len_pt = bl;
                    }
                }
                if let Some(sp) = attrs.get("StylePreset") {
                    style = StylePreset2D::from_str_loose(sp);
                }
            }
            "n" => {
                let id = attrs.get("id").cloned().unwrap_or_default();
                let p = attrs
                    .get("p")
                    .and_then(|s| parse_pair(s))
                    .unwrap_or([0.0, 0.0]);
                let z = attrs
                    .get("Element")
                    .and_then(|s| s.parse::<u8>().ok())
                    .filter(|&z| elements::by_z(z).is_some())
                    .unwrap_or(6);
                let charge = attrs
                    .get("Charge")
                    .and_then(|s| s.parse::<i8>().ok())
                    .unwrap_or(0);
                let label_override = attrs
                    .get("Nickname")
                    .cloned()
                    .filter(|s| !s.is_empty());
                let attachment_point = attrs
                    .get("ExternalConnectionNum")
                    .and_then(|s| s.parse::<u8>().ok());
                let lock_2d = attrs
                    .get("MolForgeLock")
                    .map(|s| s == "1" || s.eq_ignore_ascii_case("true"))
                    .unwrap_or(false);
                nodes.push(RawNode {
                    id,
                    p,
                    z,
                    charge,
                    label_override,
                    attachment_point,
                    lock_2d,
                });
                if !self_closing {
                    in_node_idx = Some(nodes.len() - 1);
                    in_text_buf.clear();
                }
            }
            "b" => {
                let b = attrs.get("B").cloned().unwrap_or_default();
                let e = attrs.get("E").cloned().unwrap_or_default();
                let order_raw = attrs.get("Order").map(|s| s.as_str()).unwrap_or("1");
                let (order, aromatic) = match order_raw {
                    "2" | "2.0" => (2, false),
                    "3" | "3.0" => (3, false),
                    "1.5" | "4" => (4, true),
                    _ => (1, false),
                };
                let stereo = attrs
                    .get("Display")
                    .map(|d| cdxml_to_stereo(d))
                    .unwrap_or(BondStereo::None);
                bonds.push(RawBond {
                    b,
                    e,
                    order,
                    aromatic,
                    stereo,
                });
            }
            "graphic" => {
                let gtype = attrs.get("GraphicType").map(|s| s.as_str()).unwrap_or("");
                if let Some((p1, p2)) = attrs.get("BoundingBox").and_then(|s| parse_quad(s)) {
                    if gtype == "Bracket" {
                        let sub = attrs
                            .get("RepeatCount")
                            .cloned()
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| "n".to_string());
                        let shape = match attrs.get("BracketType").map(|s| s.as_str()) {
                            Some("RoundPair") => "round",
                            Some("CurlyPair") => "curly",
                            _ => "square",
                        }
                        .to_string();
                        annotations.push(CanvasAnnotation::Bracket {
                            id: next_ann_id,
                            min: p1,
                            max: p2,
                            subscript: sub,
                            shape,
                        });
                        next_ann_id += 1;
                    } else if gtype == "Line" && attrs.contains_key("ArrowType") {
                        let style_s = match attrs.get("ArrowType").map(|s| s.as_str()) {
                            Some("Equilibrium") => "reversible",
                            Some("Resonance") => "resonance",
                            Some("Retrosynthetic") => "retro",
                            _ => "single",
                        }
                        .to_string();
                        annotations.push(CanvasAnnotation::Arrow {
                            id: next_ann_id,
                            start: p1,
                            end: p2,
                            style: style_s,
                            label_top: None,
                            label_bottom: None,
                        });
                        next_ann_id += 1;
                    }
                }
            }
            "t" if in_node_idx.is_none() && !self_closing => {
                let tp = attrs
                    .get("p")
                    .and_then(|s| parse_pair(s))
                    .unwrap_or([0.0, 0.0]);
                in_standalone_text = Some((tp, String::new(), 12.0, false));
                in_text_buf.clear();
                in_text_size = 12.0;
                in_text_bold = false;
            }
            "s" => {
                if let Some(sz) = attrs.get("size").and_then(|s| s.parse::<f64>().ok()) {
                    in_text_size = sz;
                }
                if let Some(face) = attrs.get("face").and_then(|s| s.parse::<u32>().ok()) {
                    in_text_bold = (face & 1) != 0;
                }
                if let Some(slot) = in_standalone_text.as_mut() {
                    slot.2 = in_text_size;
                    slot.3 = in_text_bold;
                }
            }
            _ => {}
        }
    }

    if nodes.is_empty() {
        return Err(CoreError::Parse("CDXML 中未找到任何原子节点 (<n>)".into()));
    }

    // Center & convert pt coordinates (Y down) -> Å coordinates (Y up)
    let scale = DEFAULT_ANGSTROM_PER_BOND / bond_len_pt;
    let cx = nodes.iter().map(|n| n.p[0]).sum::<f64>() / nodes.len() as f64;
    let cy = nodes.iter().map(|n| n.p[1]).sum::<f64>() / nodes.len() as f64;
    let to_ang = |p: [f64; 2]| -> [f64; 2] { [(p[0] - cx) * scale, -(p[1] - cy) * scale] };

    let mut mol = Molecule::new(name);
    mol.has_2d = true;
    mol.style_2d = style;

    let mut id_map: HashMap<String, AtomId> = HashMap::with_capacity(nodes.len());
    for n in nodes {
        let p2 = to_ang(n.p);
        let aid = mol.push_atom(n.z, [p2[0], p2[1], 0.0], p2);
        if let Some(a) = mol.atom_mut(aid) {
            a.charge = n.charge;
            a.label_override = n.label_override;
            a.attachment_point = n.attachment_point;
            a.lock_2d = n.lock_2d;
        }
        id_map.insert(n.id, aid);
    }

    for rb in bonds {
        if let (Some(&a), Some(&b)) = (id_map.get(&rb.b), id_map.get(&rb.e)) {
            if let Some(bid) = mol.push_bond(a, b, rb.order, rb.aromatic) {
                if let Some(bond) = mol.bonds.iter_mut().find(|x| x.id == bid) {
                    bond.stereo = rb.stereo;
                }
            }
        }
    }

    // Convert annotation pt coords to Å coords
    for ann in &mut annotations {
        match ann {
            CanvasAnnotation::Arrow { start, end, .. } => {
                *start = to_ang(*start);
                *end = to_ang(*end);
            }
            CanvasAnnotation::Bracket { min, max, .. } => {
                let p1 = to_ang(*min);
                let p2 = to_ang(*max);
                *min = [p1[0].min(p2[0]), p1[1].min(p2[1])];
                *max = [p1[0].max(p2[0]), p1[1].max(p2[1])];
            }
            CanvasAnnotation::Text { pos, .. } => {
                *pos = to_ang(*pos);
            }
        }
    }
    mol.next_annotation = next_ann_id;
    mol.annotations = annotations;
    Ok(mol)
}
