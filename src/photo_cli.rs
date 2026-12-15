use feta::{
    inspect::{
        self,
        photo::{Backend, Settings, UHD_4K},
        Background,
    },
    operations::{self, atomic_write, Fault, Preview},
};
use serde_json::{json, Value};
use std::{collections::HashSet, path::Path};

pub const USAGE: &str = "render MODEL.glb -o DIR [--camera FILE] [--focal FILE] [--registered PLAN IMAGE] [--transparent | --background studio|transparent|#RRGGBB] | render MODEL.glb [--studio] [--photoreal | --gpu | --interactive] [--4k | --size WxH] [--camera FILE] [--view hero|side|front|top] [--exposure EV] [--hdri FILE.hdr] [--rotate DEGREES] [--samples N] [--bounces N] [--fov DEGREES] [--transparent | --background studio|transparent|#RRGGBB] [--keep-shadow] [-o OUTPUT.png]";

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
    let mut focal = None;
    let mut registered = None;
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
            "--focal" => focal = Some(Path::new(value()?)),
            "--registered" => registered = Some((Path::new(value()?), Path::new(value()?))),
            "--background" => opts.background = value()?.parse()?,
            "--transparent" => opts.background = Background::Transparent,
            "--keep-shadow" => opts.keep_shadow = true,
            "--view" => opts.view = value()?.into(),
            "--gpu" => opts.backend = Backend::Gpu,
            "--interactive" => opts.backend = Backend::Interactive,
            "--samples" => opts.samples = number(value()?)?,
            "--bounces" => opts.bounces = number(value()?)?,
            "--hdri" => opts.hdri = Some(value()?.into()),
            "--rotate" => opts.rotation = number(value()?)?,
            "--fov" => opts.fov = Some(number(value()?)?),
            "--exposure" => opts.exposure = number(value()?)?,
            "--4k" => opts.size = UHD_4K,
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
    if seen.contains("--transparent") && seen.contains("--background") {
        return Err("choose either --transparent or --background".into());
    }
    let frames = seen.iter().all(|flag| {
        matches!(
            *flag,
            "-o" | "--camera" | "--registered" | "--focal" | "--transparent" | "--background"
        )
    });
    if frames {
        if let Some(dir) = output.filter(|dest| !dest.ends_with(".png")) {
            inspect::render_with_background(
                Path::new(model),
                Path::new(dir),
                camera.map(Path::new),
                focal,
                registered,
                opts.background,
            )?;
            let mut report = json!({"views":dir});
            if opts.background != Background::Studio {
                report["background"] = json!(opts.background.to_string());
            }
            return Ok(report);
        }
        if output.is_none() && !seen.contains("--background") && !seen.contains("--transparent") {
            return Err("render expects -o DIR or a single-frame option".into());
        }
    }
    if registered.is_some() || focal.is_some() {
        return Err("--registered and --focal require an inspection directory".into());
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
    if opts.background != Background::Studio {
        report["background"] = json!(opts.background.to_string());
    }
    if opts.keep_shadow {
        report["keepShadow"] = json!(true);
    }
    if !gpu {
        report["samples"] = json!(opts.samples);
        report["bounces"] = json!(opts.bounces);
        report["fov"] = json!(opts.fov);
    }
    Ok(report)
}

const PREVIEW_USAGE: &str = "preview SCENE.json -o OUTPUT.png [--view iso|front|side|top] [--size PIXELS | --4k] [--transparent | --background studio|transparent|#RRGGBB] [--studio] [--samples N] [--exposure EV] [--keep-shadow] (4K selects 3840x2160 studio rendering)";

pub fn preview(args: &[String]) -> Result<Value, Fault> {
    let [path, rest @ ..] = args else {
        return Err(PREVIEW_USAGE.into());
    };
    if matches!(path.as_str(), "--help" | "-h") {
        return Ok(json!({"usage":PREVIEW_USAGE}));
    }
    let mut request = Preview::default();
    let mut output = None;
    let mut seen = HashSet::new();
    let mut args = rest.iter().map(String::as_str);
    while let Some(flag) = args.next() {
        if !seen.insert(flag) {
            return Err(format!("repeated preview option {flag}").into());
        }
        let mut value = || {
            args.next()
                .ok_or_else(|| format!("expected a value for {flag}"))
        };
        match flag {
            "-o" => output = Some(value()?),
            "--view" => request.view = Some(value()?.into()),
            "--size" => request.size = Some(number(value()?)?),
            "--4k" => request.resolution = Some("4k".into()),
            "--background" => request.background = Some(value()?.into()),
            "--transparent" => request.transparent = true,
            "--studio" => request.studio = true,
            "--keep-shadow" => request.keep_shadow = true,
            "--samples" => request.samples = Some(number(value()?)?),
            "--exposure" => request.exposure = Some(number(value()?)?),
            _ => return Err(PREVIEW_USAGE.into()),
        }
    }
    let output = output.ok_or(PREVIEW_USAGE)?;
    let session = operations::read_scene(Path::new(path))?;
    operations::save_preview_with_options(&session, output, &request)
}
