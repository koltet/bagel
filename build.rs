// Compiles src/app.rc (icon, manifest, version info) with windres and links it in, and passes the
// MinGW CRT flags for a Unicode GUI program whose entry point is wWinMain.
use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=src/app.rc");
    println!("cargo:rerun-if-changed=src/app.manifest");
    println!("cargo:rerun-if-changed=src/app.ico");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("app.res.o");
    let status = Command::new("windres")
        .args(["src/app.rc", "-O", "coff", "-o"])
        .arg(&out)
        .status()
        .expect("windres not found: install LLVM-MinGW (winget install MartinStorsjo.LLVM-MinGW.UCRT)");
    assert!(status.success(), "windres failed");
    println!("cargo:rustc-link-arg-bins={}", out.display());
    println!("cargo:rustc-link-arg-bins=-municode");
    println!("cargo:rustc-link-arg-bins=-mwindows");
}
