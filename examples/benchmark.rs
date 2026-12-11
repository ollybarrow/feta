//! End-to-end CLI and live JSON Lines timings for the included submarine.
use serde_json::{json, Value};
use std::error::Error;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::Instant;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

struct Live {
    worker: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
}

impl Live {
    fn start(bin: &Path) -> Result<Self> {
        let mut worker = Command::new(bin)
            .arg("serve")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let input = worker.stdin.take().ok_or("missing stdin")?;
        let output = BufReader::new(worker.stdout.take().ok_or("missing stdout")?);
        Ok(Self {
            worker,
            input: Some(input),
            output,
        })
    }

    fn call(&mut self, op: &str, args: &Value) -> Result<Value> {
        let input = self.input.as_mut().ok_or("closed session")?;
        serde_json::to_writer(&mut *input, &json!({"op":op,"args":args}))?;
        input.write_all(b"\n")?;
        input.flush()?;
        let mut response = String::new();
        self.output.read_line(&mut response)?;
        let response: Value = serde_json::from_str(&response)?;
        if response["ok"] != true {
            return Err(response["error"].to_string().into());
        }
        Ok(response["result"].clone())
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.input.take();
        let _ = self.worker.wait();
    }
}

fn measure<T>(samples: usize, mut operation: impl FnMut(usize) -> Result<T>) -> Result<Value> {
    let mut times = Vec::with_capacity(samples);
    for i in 0..samples {
        let start = Instant::now();
        operation(i)?;
        times.push(start.elapsed().as_secs_f64() * 1000.);
    }
    times.sort_by(f64::total_cmp);
    let rounded = |v: f64| (v * 10000.).round() / 10000.;
    let median = (times[(samples - 1) / 2] + times[samples / 2]) / 2.;
    Ok(
        json!({"samples":samples,"median_ms":rounded(median),"p95_ms":rounded(times[(95*samples).div_ceil(100)-1])}),
    )
}

fn main() -> Result<()> {
    let usage = "cargo run --release --example benchmark -- PATH_TO_EXECUTABLE";
    let bin = PathBuf::from(std::env::args_os().nth(1).ok_or(usage)?).canonicalize()?;
    let scene_file = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/submarine.json");
    let scene: Value = serde_json::from_slice(&fs::read(&scene_file)?)?;
    let part = scene["parts"]
        .as_array()
        .ok_or("missing parts")?
        .iter()
        .find(|p| p["shape"]["type"] == "ellipsoid")
        .ok_or("missing ellipsoid")?;
    let mut radii = part["shape"]["radii"].clone();
    let initial = radii[0].as_f64().ok_or("missing radius")?;
    let temp = tempfile::tempdir()?;
    let output = temp.path().join("model.glb");

    let cold = |_| -> Result<Value> {
        let res = Command::new(&bin)
            .arg("build")
            .arg(&scene_file)
            .arg("-o")
            .arg(&output)
            .output()?;
        if !res.status.success() {
            return Err(String::from_utf8_lossy(&res.stderr).into_owned().into());
        }
        Ok(serde_json::from_slice(&res.stdout)?)
    };
    let compiled = cold(0)?;
    let cold_latency = measure(50, cold)?;
    let mut live = Live::start(&bin)?;
    live.call("load", &json!({"scene":scene}))?;
    let mut edit = |i: usize| {
        radii[0] = json!(initial * if i.is_multiple_of(2) { 1.10 } else { 1.05 });
        live.call(
            "edit",
            &json!({"name":part["name"],"changes":{"shape":{"radii":radii}}}),
        )
    };
    edit(0)?;
    let edits = measure(500, edit)?;
    let export = measure(100, |_| live.call("export", &json!({"path":output})))?;
    let preview = measure(50, |_| {
        live.call("preview", &json!({"view":"iso","size":384}))
    })?;
    let report = json!({
        "scene":scene["name"],"parts":compiled["parts"],"triangles":compiled["triangles"],
        "binary_bytes":fs::metadata(&bin)?.len(),"platform":format!("{}-{}",std::env::consts::OS,std::env::consts::ARCH),
        "fresh_process_build_and_export":cold_latency, "warm_single_part_geometry_edit_roundtrip":edits,
        "edited_part":part["name"],"warm_full_export_roundtrip":export,"warm_384px_iso_png_roundtrip":preview
    });
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
