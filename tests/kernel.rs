//! Exercise the public CLI against the Rust projection and, when explicitly
//! requested, the independently built Rattle binary on the very same inputs.
#[path = "kernel/worker.rs"]
mod worker;
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn feta(args: &[&str], success: bool) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .env("FETA_UPDATE_CHECK", "0")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.success(), success, "{args:?}: {out:?}");
    serde_json::from_slice(if success { &out.stdout } else { &out.stderr }).unwrap()
}

fn boxes(file: &Path) {
    let parts: Vec<_> = [0, 2, -1].iter().enumerate().map(|(i,x)| {
        json!({"name":format!("Box {i}"),"shape":{"type":"box","size":[2,2,2],"center":[x,0,0]}})
    }).collect();
    let scene = json!({"version":1,"name":"Intervals","parts":parts});
    fs::write(file, scene.to_string()).unwrap();
}

#[test]
fn kernel_never_silently_accepts_a_bad_worker_or_overwrites_a_request() {
    let dir = tempfile::tempdir().unwrap();
    let scene = dir.path().join("bracket.json");
    boxes(&scene);
    let src = scene.to_str().unwrap();
    let req = dir.path().join("test.fk");
    let path = req.to_str().unwrap();
    let absent = dir.path().join("no-worker");
    feta(
        &[
            "kernel",
            src,
            "--compare",
            absent.to_str().unwrap(),
            "--request",
            path,
        ],
        false,
    );
    #[cfg(unix)]
    for program in ["/bin/cat", "/bin/false", "/bin/true"] {
        feta(
            &["kernel", src, "--compare", program, "--request", path],
            false,
        );
    }
    feta(
        &["kernel", src, "--storyboard", src, "--request", path],
        false,
    );
    feta(
        &["kernel", src, "--request", path, "--request", path],
        false,
    );
    assert!(!req.exists());
    let result = feta(&["kernel", src, "--request", path], true);
    assert_eq!(result["comparison"]["status"], "not_requested");
    assert!(fs::read(&req).unwrap().starts_with(b"FK01"));
    fs::write(&req, b"keep").unwrap();
    feta(&["kernel", src, "--request", path], false);
    assert_eq!(fs::read(&req).unwrap(), b"keep");
}

#[test]
fn compare_both_films_and_all_three_box_relations_on_packed_and_standard_glbs() {
    let dir = tempfile::tempdir().unwrap();
    let mut workers = vec![worker::projection(dir.path())];
    if let Some(external) = std::env::var_os("FETA_TEST_RATTLE") {
        workers.push(external.into());
    }
    let scene = dir.path().join("test.json");
    boxes(&scene);
    let src = scene.to_str().unwrap();
    let base = feta(&["kernel", src], true);
    for class in ["separate", "touching", "overlapping"] {
        assert_eq!(base["boxPairs"][class], 1);
    }
    assert_eq!(base["boxPairs"]["total"], 3);
    for (profile, file) in [(false, "packed.glb"), (true, "standard.glb")] {
        let model = dir.path().join(file);
        let path = model.to_str().unwrap();
        let mut args = vec!["build", src];
        if profile {
            args.push("--standard");
        }
        args.extend(["-o", path]);
        feta(&args, true);
        for worker in &workers {
            let report = feta(
                &["kernel", path, "--compare", worker.to_str().unwrap()],
                true,
            );
            assert_eq!(report["comparison"]["status"], "matched");
            assert_eq!(report["boundsMetres"], base["boundsMetres"]);
            assert_eq!(report["boxPairs"], base["boxPairs"]);
        }
    }
    for worker in &workers {
        malformed::exercise(worker);
        for (name, frames) in [("ember", 156), ("ember-action", 54)] {
            let board = format!("examples/video/{name}.json");
            let report = feta(
                &[
                    "kernel",
                    "examples/video/ember-studio.json",
                    "--storyboard",
                    &board,
                    "--compare",
                    worker.to_str().unwrap(),
                ],
                true,
            );
            assert_eq!(report["parts"], 152);
            assert_eq!(report["triangles"], 84_160);
            assert_eq!(report["boxPairs"]["total"], 11_476);
            assert_eq!(report["timeline"]["frames"], frames);
            assert_eq!(report["comparison"]["status"], "matched");
            assert_eq!(
                report["comparison"]["bytesCompared"],
                4 + 152 * 24 + 11_476 + frames * 5
            );
        }
    }
}

#[path = "kernel/malformed.rs"]
mod malformed;
