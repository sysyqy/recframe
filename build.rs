use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/recframe.manifest");
    println!("cargo:rerun-if-changed=assets/recframe.rc");
    println!("cargo:rerun-if-changed=assets/recframe.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let assets_dir = manifest_dir.join("assets");
    let manifest_path = assets_dir.join("recframe.manifest");
    let rc_path = assets_dir.join("recframe.rc");
    let env_abi = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if env_abi == "msvc" && manifest_path.exists() {
        println!("cargo:rustc-link-arg-bin=RECFrame=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bin=RECFrame=/MANIFESTINPUT:{}",
            manifest_path.display()
        );
    }

    if !rc_path.exists() {
        return;
    }

    let Some(rc_exe) = find_rc_exe() else {
        println!("cargo:warning=rc.exe not found; embedded icon resource skipped");
        return;
    };

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap_or_default());
    let res_path = out_dir.join("recframe.res");
    let status = Command::new(&rc_exe)
        .arg("/nologo")
        .arg("/c65001")
        .arg("/I")
        .arg(&assets_dir)
        .arg("/fo")
        .arg(&res_path)
        .arg(&rc_path)
        .status();

    match status {
        Ok(exit) if exit.success() && res_path.exists() => {
            println!("cargo:rustc-link-arg-bin=RECFrame={}", res_path.display());
        }
        Ok(exit) => {
            println!("cargo:warning=rc.exe failed with status {exit}");
        }
        Err(err) => {
            println!("cargo:warning=failed to run rc.exe: {err}");
        }
    }
}

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(path_var) = env::var("PATH") {
        for dir in env::split_paths(&path_var) {
            let candidate = dir.join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    if let (Ok(sdk_dir), Ok(sdk_ver)) = (env::var("WindowsSdkDir"), env::var("WindowsSDKVersion")) {
        let ver = sdk_ver.trim_end_matches(['\\', '/']);
        let candidate = Path::new(&sdk_dir).join("bin").join(ver).join("x64").join("rc.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    for var in ["ProgramFiles(x86)", "ProgramFiles"] {
        let Ok(base) = env::var(var) else {
            continue;
        };
        let kits_bin = Path::new(&base).join("Windows Kits").join("10").join("bin");
        let Ok(entries) = std::fs::read_dir(&kits_bin) else {
            continue;
        };
        let mut candidates: Vec<PathBuf> = entries
            .flatten()
            .filter_map(|entry| {
                let p = entry.path().join("x64").join("rc.exe");
                p.is_file().then_some(p)
            })
            .collect();
        candidates.sort();
        if let Some(latest) = candidates.pop() {
            return Some(latest);
        }
    }

    None
}
