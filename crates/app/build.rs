use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let repo_root = manifest_dir.join("..").join("..");

    // Expose short and full git SHA at compile time for the About dialog.
    let git_dir = repo_root.join(".git");
    if git_dir.exists() {
        println!("cargo:rerun-if-changed={}", git_dir.join("HEAD").display());
        println!("cargo:rerun-if-changed={}", git_dir.join("refs").display());
    }
    let git_sha_full = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(&repo_root)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            env::var("GITHUB_SHA")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| "unknown".to_string());
    let git_sha_short: String = if git_sha_full == "unknown" {
        "unknown".to_string()
    } else {
        git_sha_full.chars().take(7).collect()
    };
    println!("cargo:rustc-env=APP_GIT_SHA={git_sha_short}");
    println!("cargo:rustc-env=APP_GIT_SHA_FULL={git_sha_full}");

    let icon_path = repo_root.join("public").join("icons").join("icon.ico");
    println!("cargo:rerun-if-changed={}", icon_path.display());

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    if !icon_path.is_file() {
        println!(
            "cargo:warning=Windows icon not found at {}",
            icon_path.display()
        );
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let rc_path = out_dir.join("app_icon.rc");
    let res_path = out_dir.join("app_icon.res");

    // Escape backslashes for Windows RC resource scripts.
    let escaped_icon = icon_path
        .canonicalize()
        .unwrap_or(icon_path)
        .display()
        .to_string()
        .replace("\\\\?\\", "")
        .replace('\\', "\\\\");
    let rc_content = format!("1 ICON \"{escaped_icon}\"\n");
    fs::write(&rc_path, rc_content).expect("failed to write app_icon.rc");

    let status = Command::new("rc.exe")
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_path)
        .arg(&rc_path)
        .status()
        .or_else(|_| {
            Command::new("llvm-rc")
                .arg("/fo")
                .arg(&res_path)
                .arg(&rc_path)
                .status()
        });

    match status {
        Ok(s) if s.success() => {
            println!(
                "cargo:rustc-link-arg-bin=resume-tailor={}",
                res_path.display()
            );
        }
        Ok(s) => {
            println!("cargo:warning=Resource compiler exited with status {s}; exe icon skipped");
        }
        Err(e) => {
            println!("cargo:warning=Could not invoke rc.exe/llvm-rc ({e}); exe icon skipped");
        }
    }
}
