use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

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
    if fs::copy(&ico_src, &ico_dst).is_err() {
        return;
    }
    if fs::write(&rc_path, "1 ICON \"icon.ico\"\r\n").is_err() {
        return;
    }

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "msvc" {
        for tool in ["rc.exe", "llvm-rc"] {
            if let Ok(st) = Command::new(tool)
                .current_dir(&out_dir)
                .args(["/fo", "app.res", "app.rc"])
                .status()
                && st.success()
            {
                println!("cargo:rustc-link-arg-bins={}", out_dir.join("app.res").display());
                return;
            }
        }
    } else if target_env == "gnu" {
        if let Ok(st) = Command::new("windres")
            .current_dir(&out_dir)
            .args(["-i", "app.rc", "-o", "app.res.o", "-O", "coff"])
            .status()
            && st.success()
        {
            println!("cargo:rustc-link-arg-bins={}", out_dir.join("app.res.o").display());
            return;
        }
        if let Ok(st) = Command::new("llvm-rc")
            .current_dir(&out_dir)
            .args(["/fo", "app.res", "app.rc"])
            .status()
            && st.success()
        {
            println!("cargo:rustc-link-arg-bins={}", out_dir.join("app.res").display());
        }
    }
}
