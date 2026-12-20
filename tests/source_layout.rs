//! Keep hand-written code small, including test helpers and embedded viewers.
//! Model data, measurements, documentation and generated files are separate.
use std::{fs, path::Path};

const MAX_LINES: usize = 200;

fn check(path: &Path, violations: &mut Vec<String>) {
    let metadata = path.symlink_metadata().unwrap();
    if metadata.is_dir() {
        for entry in fs::read_dir(path).unwrap() {
            check(&entry.unwrap().path(), violations);
        }
        return;
    }
    if !metadata.is_file() {
        return;
    }
    let extension = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    let source = matches!(
        extension,
        "rs" | "rt"
            | "antt"
            | "smt2"
            | "bazel"
            | "py"
            | "sh"
            | "wgsl"
            | "js"
            | "css"
            | "html"
            | "in"
    ) || (path.starts_with("src") && extension == "json");
    if source {
        let count = fs::read_to_string(path).unwrap().lines().count();
        if count > MAX_LINES {
            violations.push(format!("{} ({count} lines)", path.display()));
        }
    }
}

#[test]
fn source_files_fit_within_200_lines() {
    let mut violations = Vec::new();
    for root in [
        ".agents",
        "build.rs",
        "src",
        "tests",
        "examples",
        "benchmarks",
        "scripts",
        "rattle",
    ] {
        check(Path::new(root), &mut violations);
    }
    violations.sort();
    assert!(
        violations.is_empty(),
        "Split the following files by responsibility to keep each within {MAX_LINES} lines:\n{}",
        violations.join("\n")
    );
}
