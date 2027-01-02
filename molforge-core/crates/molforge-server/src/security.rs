//! Fail-closed local HTTP security guards: Host/Origin/Bearer auth, path sandboxing,
//! engine executable allowlist, SSRF URL check, API key masking, and RFC 5987 headers.

use serde_json::{json, Value};
use std::path::PathBuf;
use tiny_http::{Header, Request};

pub fn generate_auth_token() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::with_capacity(64);
    for _ in 0..4 {
        let mut h = RandomState::new().build_hasher();
        h.write_u32(std::process::id());
        let val = h.finish();
        out.push_str(&format!("{val:016x}"));
    }
    out
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn header_value<'a>(req: &'a Request, name: &str) -> Option<&'a str> {
    req.headers()
        .iter()
        .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str().trim())
}

pub fn is_allowed_host(host: Option<&str>, bound_port: u16) -> bool {
    let Some(h) = host else {
        return false;
    };
    let h_lower = h.to_ascii_lowercase();
    let expected = [
        format!("127.0.0.1:{bound_port}"),
        format!("localhost:{bound_port}"),
        format!("[::1]:{bound_port}"),
    ];
    if expected.contains(&h_lower) {
        return true;
    }
    if bound_port == 80 && (h_lower == "127.0.0.1" || h_lower == "localhost" || h_lower == "[::1]") {
        return true;
    }
    false
}

pub fn validate_origin(origin: Option<&str>, bound_port: u16) -> Result<Option<String>, &'static str> {
    let Some(raw) = origin else {
        return Ok(None);
    };
    let lower = raw.to_ascii_lowercase();
    let allowed = [
        "http://127.0.0.1:5178",
        "http://localhost:5178",
        &format!("http://127.0.0.1:{bound_port}"),
        &format!("http://localhost:{bound_port}"),
    ];
    if allowed.iter().any(|a| lower == *a) {
        Ok(Some(raw.to_string()))
    } else {
        Err("forbidden origin")
    }
}

pub fn cors_headers(allowed_origin: Option<&str>) -> Vec<Header> {
    let mut headers = Vec::new();
    if let Some(origin) = allowed_origin {
        if let Ok(h) = Header::from_bytes("Access-Control-Allow-Origin", origin.as_bytes()) {
            headers.push(h);
        }
        if let Ok(h) = Header::from_bytes("Vary", "Origin") {
            headers.push(h);
        }
        if let Ok(h) = Header::from_bytes("Access-Control-Allow-Methods", "GET, POST, OPTIONS") {
            headers.push(h);
        }
        if let Ok(h) = Header::from_bytes("Access-Control-Allow-Headers", "Content-Type, Authorization") {
            headers.push(h);
        }
    }
    headers
}

pub fn sanitize_disk_path(raw: &str, allowed_exts: &[&str]) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("invalid or empty path".to_string());
    }
    let path = PathBuf::from(trimmed);
    if !path.is_absolute() {
        return Err("only absolute paths are allowed".to_string());
    }
    for comp in path.components() {
        if matches!(comp, std::path::Component::ParentDir) {
            return Err("path traversal ('..') is forbidden".to_string());
        }
    }
    let lower = trimmed.replace('/', "\\").to_ascii_lowercase();
    if lower.starts_with("c:\\windows")
        || lower.starts_with("c:\\program files")
        || lower.starts_with("\\etc")
        || lower.starts_with("\\usr")
        || lower.starts_with("\\bin")
        || lower.starts_with("\\sbin")
        || lower.starts_with("\\system")
    {
        return Err("writing to protected system directories is forbidden".to_string());
    }
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !allowed_exts.iter().any(|e| *e == ext) {
        return Err(format!("unsupported file extension '.{ext}'"));
    }
    Ok(path)
}

pub fn sanitize_disk_dir(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("invalid or empty directory path".to_string());
    }
    let path = PathBuf::from(trimmed);
    if !path.is_absolute() {
        return Err("only absolute directory paths are allowed".to_string());
    }
    for comp in path.components() {
        if matches!(comp, std::path::Component::ParentDir) {
            return Err("path traversal ('..') is forbidden".to_string());
        }
    }
    let lower = trimmed.replace('/', "\\").to_ascii_lowercase();
    if lower.starts_with("c:\\windows")
        || lower.starts_with("c:\\program files")
        || lower.starts_with("\\etc")
        || lower.starts_with("\\usr")
        || lower.starts_with("\\bin")
        || lower.starts_with("\\sbin")
        || lower.starts_with("\\system")
    {
        return Err("accessing protected system directories is forbidden".to_string());
    }
    Ok(path)
}

pub fn validate_ai_base_url(raw: &str) -> Result<(), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("ai_base_url cannot be empty".to_string());
    }
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with("https://") {
        return Err("ai_base_url must use https://".to_string());
    }
    let rest = &trimmed[8..];
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err("invalid ai_base_url authority".to_string());
    }
    let host = if authority.starts_with('[') {
        authority
            .split(']')
            .next()
            .unwrap_or("")
            .trim_start_matches('[')
    } else {
        authority.split(':').next().unwrap_or("")
    };
    let host_lower = host.to_ascii_lowercase();
    if host_lower.is_empty()
        || host_lower == "localhost"
        || host_lower.ends_with(".local")
        || host_lower.ends_with(".internal")
    {
        return Err("ai_base_url cannot target local or internal hosts".to_string());
    }
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        let forbidden = match ip {
            std::net::IpAddr::V4(v4) => {
                v4.is_loopback()
                    || v4.is_private()
                    || v4.is_link_local()
                    || v4.is_unspecified()
                    || v4.is_multicast()
            }
            std::net::IpAddr::V6(v6) => {
                v6.is_loopback()
                    || v6.is_unspecified()
                    || v6.is_multicast()
                    || (v6.segments()[0] & 0xfe00) == 0xfc00
                    || (v6.segments()[0] & 0xffc0) == 0xfe80
            }
        };
        if forbidden {
            return Err("ai_base_url cannot target private, loopback, or link-local IPs".to_string());
        }
    }
    Ok(())
}

pub fn mask_preferences(prefs: &Value) -> Value {
    let mut cloned = prefs.clone();
    if let Some(obj) = cloned.as_object_mut() {
        for key_name in ["ai_api_key", "api_key"] {
            if let Some(key_val) = obj.get(key_name).and_then(|v| v.as_str()) {
                let masked = if key_val.is_empty() { String::new() } else { "****".to_string() };
                obj.insert(key_name.to_string(), json!(masked));
            }
        }
    }
    cloned
}

/// Validate skill provenance metadata without allowing it to smuggle a filesystem path.
pub fn validate_skill_source(raw: &str) -> Result<(), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains('\0')
        || trimmed.contains('\r')
        || trimmed.contains('\n')
    {
        return Err("skill source must be a non-empty single-line value".to_string());
    }
    if PathBuf::from(trimmed).is_absolute()
        || trimmed.split(['/', '\\']).any(|part| part == "..")
    {
        return Err("skill source path traversal or absolute paths are forbidden".to_string());
    }
    Ok(())
}

pub fn sanitize_engine_override(tool_id: &str, raw: &str) -> std::result::Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains('\0')
        || trimmed.contains('\r')
        || trimmed.contains('\n')
    {
        return Err("引擎可执行路径包含非法控制字符或为空".to_string());
    }
    let path = PathBuf::from(trimmed);
    if !path.is_absolute() {
        return Err("引擎可执行路径必须为绝对路径".to_string());
    }
    for comp in path.components() {
        if matches!(comp, std::path::Component::ParentDir) {
            return Err("引擎可执行路径禁止包含 '..'".to_string());
        }
    }
    let allowed_names: &[&str] = match tool_id.to_ascii_lowercase().as_str() {
        "multiwfn" => &["multiwfn", "multiwfn.exe", "multiwfn_nogui", "multiwfn_nogui.exe"],
        "xtb" => &["xtb", "xtb.exe"],
        "orca" => &["orca", "orca.exe"],
        "gaussian" | "g16" => &["g16", "g16.exe", "g09", "g09.exe"],
        "gromacs" | "gmx" => &["gmx", "gmx.exe", "gmx_mpi", "gmx_d"],
        "vmd" => &["vmd", "vmd.exe"],
        "openbabel" | "obabel" => &["obabel", "obabel.exe"],
        "calchem" => &["calchem", "calchem.exe", "calchem_cli", "calchem_cli.exe"],
        "qchem" => &["qchem", "qchem.exe"],
        "cp2k" => &["cp2k", "cp2k.exe", "cp2k.psmp", "cp2k.popt", "cp2k.ssmp"],
        "vasp" => &["vasp_std", "vasp_std.exe", "vasp_gam", "vasp_gam.exe", "vasp_ncl", "vasp_ncl.exe"],
        "dynamol" => &["dynamol", "dynamol.exe"],
        "lammps" | "lmp" => &["lmp", "lmp.exe", "lmp_mpi", "lmp_mpi.exe", "lmp_serial", "lmp_serial.exe"],
        "wavecraft" => &["wavecraft", "wavecraft.exe"],
        "molnova" => &["molnova", "molnova.exe"],
        "osra" => &["osra", "osra.exe"],
        "rest" => &["rest", "rest.exe"],
        "python" => &["python", "python3", "python.exe", "python3.exe"],
        other => return Err(format!("不支持配置的引擎标识: {other}")),
    };
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !allowed_names.contains(&file_name.as_str()) {
        return Err(format!(
            "引擎 '{tool_id}' 的可执行文件名 '{file_name}' 不在白名单内"
        ));
    }
    // 禁止指向工作/上传/临时目录内，防止“上传同名可执行文件→修改配置执行”RCE 链
    let collapse_sep = |s: &str| {
        let mut out = String::with_capacity(s.len());
        let mut prev_sep = false;
        for ch in s.chars() {
            let c = if ch == '/' { '\\' } else { ch.to_ascii_lowercase() };
            if c == '\\' {
                if !prev_sep {
                    out.push(c);
                }
                prev_sep = true;
            } else {
                out.push(c);
                prev_sep = false;
            }
        }
        out
    };
    let norm = collapse_sep(trimmed);
    if let Ok(data_dir) = std::env::var("MOLFORGE_DATA_DIR") {
        let dd = collapse_sep(data_dir.trim()).trim_end_matches('\\').to_string();
        if !dd.is_empty() && (norm == dd || norm.starts_with(&format!("{dd}\\"))) {
            return Err("禁止将引擎可执行路径指向数据或上传目录".to_string());
        }
    }
    if norm.contains("\\uploads\\") {
        return Err("禁止将引擎可执行路径指向上传目录".to_string());
    }
    Ok(path)
}

/// Build an RFC 5987 safe `Content-Disposition: attachment` header value,
/// stripping quotes and ASCII control characters to prevent header injection.
#[allow(dead_code)]
pub fn content_disposition_attachment(raw_name: &str) -> String {
    let cleaned: String = raw_name
        .chars()
        .filter(|c| !c.is_control() && *c != '"' && *c != '\\' && *c != '/')
        .collect();
    let name = if cleaned.trim().is_empty() {
        "download.bin".to_string()
    } else {
        cleaned.trim().to_string()
    };
    let ascii_fallback: String = name
        .chars()
        .map(|c| if c.is_ascii() && !c.is_ascii_control() { c } else { '_' })
        .collect();
    let mut encoded = String::with_capacity(name.len() * 2);
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            encoded.push(b as char);
        } else {
            encoded.push_str(&format!("%{b:02X}"));
        }
    }
    format!("attachment; filename=\"{ascii_fallback}\"; filename*=UTF-8''{encoded}")
}
