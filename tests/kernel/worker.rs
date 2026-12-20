//! Test the exact scalar bodies and the runner without requiring the Rattle
//! compiler on every Feta platform. This exercises behavior, never proofs.
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn rustc(input: &Path, dest: &Path, flags: &[&str]) {
    let output = Command::new(env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
        .args(["--edition", "2021"])
        .args(flags)
        .arg(input)
        .arg("-o")
        .arg(dest)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

pub fn projection(dir: &Path) -> PathBuf {
    let src = include_str!("../../rattle/geometry/src/lib.rt");
    let mut rust = String::new();
    let (mut total, mut specs) = (0, 0);
    for line in src.lines() {
        let s = line.trim();
        if s == "#[total]" {
            total += 1;
        } else if s.starts_with("ensures {") && s.ends_with('}') {
            specs += 1;
        } else {
            rust.push_str(line);
            rust.push('\n');
        }
    }
    assert_eq!((total, specs), (5, 5));
    let source = dir.join("geometry.rs");
    fs::write(&source, rust).unwrap();
    let library = dir.join("libgeometry.rlib");
    rustc(&source, &library, &["--crate-type", "rlib"]);
    let link = format!("geometry={}", library.display());
    let flags = ["--extern", &link];
    let orders = dir.join(format!("orders{}", env::consts::EXE_SUFFIX));
    rustc(Path::new("tests/kernel/orders.rs"), &orders, &flags);
    assert!(Command::new(orders).status().unwrap().success());
    let exe = dir.join(format!("projection{}", env::consts::EXE_SUFFIX));
    rustc(Path::new("rattle/runner/src/main.rs"), &exe, &flags);
    exe
}
