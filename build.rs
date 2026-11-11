//! Pour Windows seulement : icône et informations de version dans l'exe.
//! Il faut `windres` (paquet mingw-w64) ; sans lui, l'exe est construit
//! quand même, simplement sans icône.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/windows/skemz.rc");
    println!("cargo:rerun-if-changed=assets/icon/SKEMZ.ico");
    println!("cargo:rerun-if-env-changed=WINDRES");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let candidates = [std::env::var("WINDRES").unwrap_or_default(), "x86_64-w64-mingw32-windres".into(), "windres".into()];
    let Some(windres) = candidates.iter().find(|c| !c.is_empty() && Command::new(c).arg("--version").output().is_ok()) else {
        println!("cargo:warning=windres introuvable : SKEMZ.exe sera sans icône");
        return;
    };
    let v = |k: &str| std::env::var(k).unwrap();
    let out = PathBuf::from(v("OUT_DIR")).join("skemz-res.o");
    let status = Command::new(windres)
        .args(["--input-format=rc", "--output-format=coff", "-c", "65001"])
        // windres veut un préprocesseur C ; `cpp` suffit (pas besoin de gcc mingw).
        .args(if Command::new("cpp").arg("--version").output().is_ok() { &["--preprocessor=cpp"][..] } else { &[][..] })
        .arg(format!("-DVERSION_MAJOR={}", v("CARGO_PKG_VERSION_MAJOR")))
        .arg(format!("-DVERSION_MINOR={}", v("CARGO_PKG_VERSION_MINOR")))
        .arg(format!("-DVERSION_PATCH={}", v("CARGO_PKG_VERSION_PATCH")))
        .arg(format!("-DVERSION_STR=\\\"{}\\\"", v("CARGO_PKG_VERSION")))
        .arg("-i")
        .arg("assets/windows/skemz.rc")
        .arg("-o")
        .arg(&out)
        .status()
        .expect("windres");
    assert!(status.success(), "windres a échoué");
    println!("cargo:rustc-link-arg-bins={}", out.display());
}
