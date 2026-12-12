use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    thread,
    time::{Duration, Instant},
};

// A real external process relays its exact stdin to the test. Holding both
// replies until both requests arrive proves concurrency without timing a build.
const RELAY: &str = r#"
use std::{env, fs, io::{self, Read, Write}, path::PathBuf, process, thread, time::*};
fn main() {
    let request = PathBuf::from(env::args_os().nth(1).unwrap()).join(process::id().to_string());
    let mut input = Vec::new();
    io::stdin().read_to_end(&mut input).unwrap();
    fs::write(request.with_extension("tmp"), input).unwrap();
    fs::rename(request.with_extension("tmp"), request.with_extension("request")).unwrap();
    let start = Instant::now();
    loop {
        if let Ok(reply) = fs::read(request.with_extension("reply")) {
            if reply == b"fail" { process::exit(7); }
            io::stdout().write_all(&reply).unwrap();
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(15), "test worker timed out");
        thread::sleep(Duration::from_millis(5));
    }
}
"#;

fn success(out: Output) {
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
}

fn worker(dir: &Path) -> PathBuf {
    let exe = dir.join(format!("relay{}", std::env::consts::EXE_SUFFIX));
    if !exe.exists() {
        let src = dir.join("relay.rs");
        fs::write(&src, RELAY).unwrap();
        let result = Command::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
            .arg(src)
            .arg("-o")
            .arg(&exe)
            .output()
            .unwrap();
        success(result);
    }
    exe
}

fn command(dir: &Path, brief: &str) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_feta"));
    cmd.current_dir(dir)
        .args(["team", brief, "-o", "deliverable", "--"])
        .arg(worker(dir))
        .arg(dir);
    cmd
}

fn receive(dir: &Path, count: usize) -> Vec<(PathBuf, Value)> {
    let start = Instant::now();
    let mut batch = Vec::new();
    while batch.len() < count {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|ext| ext == "request") {
                let request = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                fs::remove_file(&path).unwrap();
                batch.push((path, request));
            }
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "received {}/{} worker requests",
            batch.len(),
            count
        );
        if batch.len() < count {
            thread::sleep(Duration::from_millis(5));
        }
    }
    batch
}

fn reply(path: &Path, bytes: &[u8]) {
    fs::write(path.with_extension("writing"), bytes).unwrap();
    fs::rename(path.with_extension("writing"), path.with_extension("reply")).unwrap();
}

fn build_with_workers(dir: &Path, fail_job: bool) -> Output {
    let mut cmd = command(dir, "Build a reading lamp");
    let child = thread::spawn(move || cmd.output().unwrap());
    let (planner, request) = receive(dir, 1).pop().unwrap();
    assert_eq!(request["role"], "planner");
    assert_eq!(request["brief"], "Build a reading lamp");
    let plan = json!({"name":"Reading lamp","frame":"Metres, Y up, base at the origin",
        "jobs":[{"id":"stand","brief":"Make the base"},{"id":"lamp","brief":"Make the shade"}]});
    let planner = if !fail_job {
        let invalid = json!({"name":"Lamp","frame":{"unit":"metres"},"jobs":plan["jobs"]});
        reply(&planner, &serde_json::to_vec(&invalid).unwrap());
        let (retry, request) = receive(dir, 1).pop().unwrap();
        assert_eq!(request["correction"]["previous"], invalid);
        retry
    } else {
        planner
    };
    reply(&planner, &serde_json::to_vec(&plan).unwrap());

    let mut jobs = receive(dir, 2);
    jobs.sort_by_key(|(_, req)| req["job"]["id"].as_str().unwrap().to_owned());
    for ((path, request), job) in jobs
        .iter()
        .zip(plan["jobs"].as_array().unwrap().iter().rev())
    {
        assert_eq!(request["role"], "modeler");
        assert_eq!(request["brief"], "Build a reading lamp");
        assert_eq!(&request["job"], job);
        assert_eq!(request["plan"], plan);
        assert!(request["schema"].is_object());
        if fail_job && job["id"] == "stand" {
            reply(path, b"fail");
        } else {
            let y = if job["id"] == "stand" { 0 } else { 2 };
            let scene = json!({"version":1,"name":"Subassembly","parts":[{"name":"body",
                "shape":{"type":"box","size":[1,1,1],"center":[0,y,0]}}]});
            reply(path, &serde_json::to_vec(&scene).unwrap());
        }
    }
    child.join().unwrap()
}

fn read_json(path: PathBuf) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn parallel_workers_publish_one_editable_model_in_plan_order() {
    let tmp = tempfile::tempdir().unwrap();
    success(build_with_workers(tmp.path(), false));
    let dir = tmp.path().join("deliverable");
    let plan = read_json(dir.join("plan.json"));
    let scene = read_json(dir.join("scene.json"));
    assert_eq!(plan["name"], scene["name"]);
    assert_eq!(scene["parts"].as_array().unwrap().len(), 2);
    for (i, (id, y)) in [("stand", 0.0), ("lamp", 2.0)].iter().enumerate() {
        let part = &scene["parts"][i];
        assert_eq!(plan["jobs"][i]["id"], *id);
        assert_eq!(part["name"], format!("{id}/body"));
        assert_eq!(part["shape"]["center"][1].as_f64(), Some(*y));
        let job: feta::model::Scene =
            serde_json::from_value(read_json(dir.join(format!("jobs/{id}.json")))).unwrap();
        assert_eq!(job.parts.len(), 1);
    }
    let glb = fs::read(dir.join("model.glb")).unwrap();
    assert!(glb.starts_with(b"glTF"));
    let n = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let doc: Value = serde_json::from_slice(&glb[20..20 + n]).unwrap();
    let required = doc["extensionsRequired"].as_array().unwrap();
    assert!(required.iter().any(|e| e == "EXT_meshopt_compression"));
    for (cmd, source) in [("build", "scene.json"), ("assemble", ".")] {
        let file = format!("{cmd}.glb");
        let rebuilt = Command::new(env!("CARGO_BIN_EXE_feta"))
            .current_dir(&dir)
            .args([cmd, source, "-o", &file])
            .output()
            .unwrap();
        success(rebuilt);
        assert_eq!(glb, fs::read(dir.join(file)).unwrap());
    }
    let mut image = png::Decoder::new(fs::File::open(dir.join("preview.png")).unwrap())
        .read_info()
        .unwrap();
    let mut pixels = vec![0; image.output_buffer_size()];
    let frame = image.next_frame(&mut pixels).unwrap();
    assert!(frame.width > 1 && frame.height > 1);
}

#[test]
fn failed_worker_publishes_nothing_and_existing_destination_is_preserved() {
    let tmp = tempfile::tempdir().unwrap();
    let result = build_with_workers(tmp.path(), true);
    assert!(!result.status.success());
    let dir = tmp.path().join("deliverable");
    assert!(!dir.exists());
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("scene.json"), b"existing work").unwrap();
    let occupied = command(tmp.path(), "Build a reading lamp")
        .output()
        .unwrap();
    assert!(!occupied.status.success());
    assert_eq!(fs::read(dir.join("scene.json")).unwrap(), b"existing work");
    assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
}

#[path = "team/recovery.rs"]
mod recovery;
