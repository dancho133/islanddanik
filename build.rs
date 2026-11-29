use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn find_windows_sdk_rc() -> Option<PathBuf> {
    let kits = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let entries = fs::read_dir(&kits).ok()?;
    let mut versions: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| p.is_dir())
        .collect();
    versions.sort();
    versions.reverse();
    for v in versions {
        let rc = v.join("x64").join("rc.exe");
        if rc.is_file() {
            return Some(rc);
        }
    }
    None
}

fn main() {
    println!("cargo:rerun-if-changed=design-reference/icons/icon.ico");

    let Ok(out_dir) = env::var("OUT_DIR").map(PathBuf::from) else {
        return;
    };
    let ico_src = PathBuf::from("design-reference/icons/icon.ico");
    if !ico_src.exists() {
        return;
    }

    let ico_dst = out_dir.join("icon.ico");
    let rc_path = out_dir.join("app.rc");
    if fs::copy(&ico_src, &ico_dst).is_err() || fs::write(&rc_path, "1 ICON \"icon.ico\"\r\n").is_err() {
        return;
    }

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "msvc" {
        let candidates: Vec<PathBuf> = ["rc.exe", "llvm-rc"]
            .into_iter()
            .map(PathBuf::from)
            .chain(find_windows_sdk_rc())
            .collect();
        for tool in candidates {
            if let Ok(st) = Command::new(&tool)
                .current_dir(&out_dir)
                .args(["/fo", "app.res", "app.rc"])
                .status()
                && st.success()
            {
                println!("cargo:rustc-link-arg-bins={}", out_dir.join("app.res").display());
                return;
            }
        }
    } else if target_env == "gnu"
        && let Ok(st) = Command::new("windres")
            .current_dir(&out_dir)
            .args(["-i", "app.rc", "-o", "app.res.o", "-O", "coff"])
            .status()
        && st.success()
    {
        println!("cargo:rustc-link-arg-bins={}", out_dir.join("app.res.o").display());
    }
}
