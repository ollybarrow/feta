use feta::{
    inspect::photo::{Backend, Settings},
    operations::{atomic_write, Fault},
};
use serde_json::{json, Value};
use std::{collections::HashSet, path::Path};

pub const USAGE: &str = "render MODEL.glb -o DIR [--camera FILE] [--focal FILE] [--registered PLAN IMAGE] | render MODEL.glb [--studio] [--photoreal | --gpu | --interactive] [--4k | --size WxH] [--camera FILE] [--view hero|side|front|top] [--exposure EV] [--hdri FILE.hdr] [--rotate DEGREES] [--samples N] [--bounces N] [--fov DEGREES] [-o OUTPUT.png]";

fn number<T: std::str::FromStr>(value: &str) -> Result<T, Fault> {
    value
        .parse()
        .map_err(|_| format!("expected number, got {value:?}").into())
}

pub fn run(args: &[String]) -> Result<Value, Fault> {
    let [model, rest @ ..] = args else {
        return Err(USAGE.into());
    };
    if matches!(model.as_str(), "--help" | "-h") {
        return Ok(json!({"usage":USAGE,"gpu":cfg!(feature="gpu")}));
    }
    let mut args = rest.iter().map(String::as_str);
    let mut seen = HashSet::new();
    let mut output = None;
    let mut camera = None;
    let mut opts = Settings::default();
    while let Some(flag) = args.next() {
        if !seen.insert(flag) {
            return Err(format!("repeated render option {flag}").into());
        }
        let mut value = || {
            args.next()
                .ok_or_else(|| format!("expected a value for {flag}"))
        };
        match flag {
            "--studio" | "--photoreal" => (),
            "-o" => output = Some(value()?),
            "--camera" => camera = Some(value()?),
            "--view" => opts.view = value()?.into(),
            "--gpu" => opts.backend = Backend::Gpu,
            "--interactive" => opts.backend = Backend::Interactive,
            "--samples" => opts.samples = number(value()?)?,
            "--bounces" => opts.bounces = number(value()?)?,
            "--hdri" => opts.hdri = Some(value()?.into()),
            "--rotate" => opts.rotation = number(value()?)?,
            "--fov" => opts.fov = Some(number(value()?)?),
            "--exposure" => opts.exposure = number(value()?)?,
            "--4k" => opts.size = [3840, 2160],
            "--size" => {
                let (w, h) = value()?
                    .split_once('x')
                    .ok_or("expected --size WIDTHxHEIGHT")?;
                opts.size = [number(w)?, number(h)?];
            }
            _ => {
                return Err(
                    format!("unknown studio render flag {flag:?}. Try feta render --help").into(),
                )
            }
        }
    }
    if seen.contains("--photoreal") {
        if !seen.contains("--samples") {
            opts.samples = 32;
        }
        if !seen.contains("--bounces") {
            opts.bounces = 2;
        }
    }
    if seen.contains("--size") && seen.contains("--4k") {
        return Err("choose either --size or --4k".into());
    }
    let gpu = opts.backend != Backend::Cpu;
    if gpu
        && ["--samples", "--fov", "--bounces", "--photoreal"]
            .iter()
            .any(|k| seen.contains(k))
    {
        return Err("--photoreal, --samples, --bounces and --fov are CPU options".into());
    }
    let live = opts.backend == Backend::Interactive;
    if live && (output.is_some() || seen.contains("--gpu")) {
        return Err("use --interactive on its own for a live GPU window".into());
    }
    if let Some(path) = camera {
        opts.camera = serde_json::from_slice(&std::fs::read(path)?)?;
        if !opts.camera.is_object() {
            return Err("expected a camera object".into());
        }
    }
    let path = Path::new(model);
    let default = path.with_extension("png");
    let dest = output
        .or_else(|| default.to_str())
        .ok_or("expected a PNG output path")?;
    if !dest.ends_with(".png") || dest == model {
        return Err("choose a separate .png output".into());
    }
    if !live {
        feta::operations::output_directory(Path::new(dest))?;
        if output.is_none() && Path::new(dest).exists() {
            return Err(
                format!("{dest} already exists. Use -o FILE.png to choose the output").into(),
            );
        }
    }
    let start = std::time::Instant::now();
    let Some(bytes) = opts.render(path)? else {
        return Ok(json!({"interactive":true}));
    };
    atomic_write(dest, &bytes)?;
    let mut report = json!({"path":dest,"renderer":if gpu {"wgpu"} else {"cpu"},
        "width":opts.size[0],"height":opts.size[1],"view":opts.view,"exposure":opts.exposure,
        "hdri":opts.hdri,"rotation":opts.rotation,"bytes":bytes.len(),"elapsed_ms":start.elapsed().as_millis()});
    if !gpu {
        report["samples"] = json!(opts.samples);
        report["bounces"] = json!(opts.bounces);
        report["fov"] = json!(opts.fov);
    }
    Ok(report)
}

pub fn single(args: &[String]) -> bool {
    args.iter().any(|s| {
        matches!(
            s.as_str(),
            "--studio"
                | "--photoreal"
                | "--gpu"
                | "--interactive"
                | "--help"
                | "-h"
                | "--4k"
                | "--size"
                | "--view"
                | "--hdri"
                | "--rotate"
                | "--fov"
                | "--samples"
                | "--bounces"
                | "--exposure"
        )
    }) || args
        .windows(2)
        .any(|s| s[0] == "-o" && s[1].ends_with(".png"))
}
