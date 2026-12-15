//! Record the source revision when building from a Git checkout. A packaged
//! crate or source archive must still build with no Git installation.
use std::{path::Path, process::Command};

fn git(args: &[&str]) -> Option<String> {
    let result = Command::new("git").args(args).output().ok()?;
    if !result.status.success() {
        return None;
    }
    let text = String::from_utf8(result.stdout).ok()?;
    let line = text.trim_end();
    (!line.is_empty() && !line.contains(['\n', '\r'])).then(|| line.to_owned())
}

fn watch(name: &str) {
    if let Some(path) = git(&["rev-parse", "--git-path", name]) {
        // A packed branch gains a loose ref on its next commit without
        // changing packed-refs. Watch its nearest existing ref directory.
        let file = Path::new(&path);
        if file.exists() {
            println!("cargo:rerun-if-changed={path}");
        } else if name.starts_with("refs/") {
            if let Some(dir) = file.ancestors().find(|p| p.is_dir()) {
                println!("cargo:rerun-if-changed={}", dir.display());
            }
        }
    }
}

fn revision() -> Option<String> {
    // Don't pick up the enclosing repository when built from vendored source.
    if !Path::new(".git").exists() {
        return None;
    }
    watch("HEAD");
    if let Some(branch) = git(&["symbolic-ref", "-q", "HEAD"]) {
        watch(&branch);
        watch("packed-refs");
    }
    git(&["rev-parse", "--verify", "HEAD"])
        .filter(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!(
        "cargo:rustc-env=FETA_BUILD_COMMIT={}",
        revision().unwrap_or_default()
    );
}
