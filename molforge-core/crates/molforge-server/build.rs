use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn git_head_short() -> String {
    Command::new("git")
        .args(["rev-parse", "--short=10", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

fn rustc_version() -> String {
    Command::new(env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string()))
        .arg("--version")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

fn main() {
    println!("cargo:rerun-if-changed=../../Cargo.lock");
    println!("cargo:rerun-if-changed=../../../.git/HEAD");

    let out_dir = match env::var("OUT_DIR") {
        Ok(v) => PathBuf::from(v),
        Err(_) => return,
    };
    let git_head = git_head_short();
    let target = env::var("TARGET").unwrap_or_else(|_| "unknown".to_string());
    let profile = env::var("PROFILE").unwrap_or_else(|_| "unknown".to_string());
    let rustc = rustc_version();

    let code = format!(
        "pub const BUILD_GIT_HEAD: &str = {git_head:?};\n\
         pub const BUILD_TARGET: &str = {target:?};\n\
         pub const BUILD_PROFILE: &str = {profile:?};\n\
         pub const BUILD_RUSTC: &str = {rustc:?};\n"
    );
    if let Err(e) = fs::write(out_dir.join("build_info.rs"), code) {
        println!("cargo:warning=failed to write build_info.rs: {e}");
    }
}
