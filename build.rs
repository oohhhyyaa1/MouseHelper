//! Embeds the app icon (assets/mousehelper.ico) into both Windows programs, so
//! Explorer, the taskbar and the tray show the MouseHelper logo.

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/mousehelper.rc");
    println!("cargo:rerun-if-changed=assets/mousehelper.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
    {
        return;
    }
    let Some(rc) = find_rc() else {
        println!("cargo:warning=rc.exe not found, building without the app icon");
        return;
    };
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("mousehelper.res");
    let status = Command::new(&rc)
        .current_dir("assets")
        .args(["/nologo", "/fo"])
        .arg(&out)
        .arg("mousehelper.rc")
        .status();
    match status {
        Ok(s) if s.success() => println!("cargo:rustc-link-arg-bins={}", out.display()),
        _ => println!("cargo:warning=rc.exe failed, building without the app icon"),
    }
}

/// rc.exe from the RC variable, PATH, or the newest Windows SDK.
fn find_rc() -> Option<PathBuf> {
    if let Some(rc) = std::env::var_os("RC") {
        return Some(rc.into());
    }
    if Command::new("rc.exe").arg("/?").output().is_ok() {
        return Some("rc.exe".into());
    }
    let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("x86") => "x86",
        Ok("aarch64") => "arm64",
        _ => "x64",
    };
    let kits = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut versions: Vec<PathBuf> = std::fs::read_dir(kits)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join(arch).join("rc.exe").is_file())
        .collect();
    versions.sort();
    versions.pop().map(|p| p.join(arch).join("rc.exe"))
}
