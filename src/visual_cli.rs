//! Review a local scene and publish an optional diagnostic image.
use base64::{engine::general_purpose::STANDARD, Engine};
use feta::operations::{self, Fault, MAX_SCENE_BYTES};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    fs::File,
    io::{self, Read, Write},
    path::Path,
    slice::Iter,
};

const HELP: &str = r#"feta visual-review SCENE.json [--view VIEW] [--size PIXELS]
    [--point X Y] [--region X Y WIDTH HEIGHT] [--require PART]...
    [--min-visible-fraction N] [--min-visible-pixels N] [--min-edge-contrast N]
    [--frame-width-m WIDTH] [--target X Y Z] [-o NEW.png [--annotate]]
    [--reference IMAGE [--reference-mode auto|alpha|dark|light] [--threshold N]
     [--color-tolerance N] [--min-region-pixels N]]

Choose front (default), rear, side, left, top, bottom or iso. Use 64 to 384
pixels per side (default 256). Point and region coordinates start at the
upper left. Target coordinates are in metres. Required parts must meet
both visibility limits (default fraction 0.15 and pixel count 4).
Use --min-edge-contrast (0 to 255) to check visible boundaries between parts.
Supply an aligned PNG or JPEG at the same size to compare silhouettes.
Select a foreground with --reference-mode and --threshold (0 to 255).
Use --color-tolerance (0 to 255) to check RGB differences as well.
A mismatch region fails at --min-region-pixels (default 1).
A failed check exits nonzero with the report on stdout."#;

fn argument<'a>(args: &mut Iter<'a, String>, flag: &str) -> Result<&'a str, Fault> {
    args.next()
        .map(String::as_str)
        .filter(|s| !s.starts_with('-') && !s.trim().is_empty())
        .ok_or_else(|| format!("expected a value for {flag}").into())
}

fn integer(args: &mut Iter<'_, String>, flag: &str) -> Result<usize, Fault> {
    argument(args, flag)?
        .parse()
        .map_err(|_| format!("{flag} expects nonnegative integers").into())
}

fn number(args: &mut Iter<'_, String>, flag: &str) -> Result<f64, Fault> {
    args.next()
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("{flag} expects finite numbers").into())
}

fn reference(path: &str) -> Result<String, Fault> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_SCENE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_SCENE_BYTES {
        return Err("reference image exceeds 8 MiB".into());
    }
    Ok(STANDARD.encode(bytes))
}

fn options(args: &[String]) -> Result<(Value, Option<&Path>), Fault> {
    let mut args = args.iter();
    let mut request = json!({});
    let mut comparison = json!({});
    let mut required = Vec::new();
    let mut output = None;
    let mut image = None;
    let mut seen = HashSet::new();
    while let Some(flag) = args.next() {
        if flag != "--require" && !seen.insert(flag) {
            return Err(format!("duplicate option {flag}").into());
        }
        match flag.as_str() {
            "--require" => required.push(argument(&mut args, flag)?),
            "--view" => request["view"] = json!(argument(&mut args, flag)?),
            "--size" => request["size"] = json!(integer(&mut args, flag)?),
            "--min-visible-fraction" => {
                request["minVisibleFraction"] = json!(number(&mut args, flag)?)
            }
            "--min-visible-pixels" => {
                request["minVisiblePixels"] = json!(integer(&mut args, flag)?)
            }
            "--min-edge-contrast" => request["minEdgeContrast"] = json!(integer(&mut args, flag)?),
            "--frame-width-m" => request["frameWidthM"] = json!(number(&mut args, flag)?),
            "--target" => {
                let mut next = || number(&mut args, flag);
                request["target"] = json!([next()?, next()?, next()?]);
            }
            "--point" | "--region" => {
                let n = if flag == "--point" { 2 } else { 4 };
                let coords = (0..n)
                    .map(|_| integer(&mut args, flag))
                    .collect::<Result<Vec<_>, _>>()?;
                request[&flag[2..]] = json!(coords);
            }
            "--reference" => image = Some(argument(&mut args, flag)?),
            "--reference-mode" => comparison["mode"] = json!(argument(&mut args, flag)?),
            "--threshold" => comparison["threshold"] = json!(integer(&mut args, flag)?),
            "--color-tolerance" => comparison["colorTolerance"] = json!(integer(&mut args, flag)?),
            "--min-region-pixels" => {
                comparison["minRegionPixels"] = json!(integer(&mut args, flag)?)
            }
            "--annotate" => request["annotate"] = json!(true),
            "-o" => {
                let path = Path::new(argument(&mut args, flag)?);
                if path.extension().and_then(|s| s.to_str()) != Some("png") {
                    return Err("visual review path must end in .png".into());
                }
                output = Some(path);
            }
            _ => return Err(HELP.into()),
        }
    }
    if output.is_none() && request["annotate"] == true {
        return Err("--annotate requires -o NEW.png".into());
    }
    if let Some(path) = image {
        comparison["imageBase64"] = Value::String(reference(path)?);
        request["reference"] = comparison;
    } else if comparison != json!({}) {
        return Err("reference options require --reference IMAGE".into());
    }
    request["images"] = json!(output.is_some());
    request["requiredParts"] = json!(required);
    Ok((request, output))
}

fn review(args: &[String]) -> Result<Value, Fault> {
    let (path, args) = args.split_first().ok_or(HELP)?;
    let (request, output) = options(args)?;
    let mut session = operations::read_scene(Path::new(path))?;
    let mut report = operations::run(&mut session, "visual_review", request)?;
    let png = report
        .as_object_mut()
        .and_then(|obj| obj.remove("pngBase64"));
    if let Some(path) = output {
        let data = png
            .as_ref()
            .and_then(Value::as_str)
            .ok_or("missing review image")?;
        let bytes = STANDARD.decode(data).map_err(|_| "invalid review PNG")?;
        operations::write_new(path, &bytes, |_| Ok(()))?;
        report["path"] = json!(path);
        report["bytes"] = json!(bytes.len());
    }
    Ok(report)
}

pub fn run(args: &[String]) -> Result<(), Fault> {
    let report = if args == ["--help"] || args == ["-h"] {
        json!({"usage":HELP})
    } else {
        review(args)?
    };
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, &report)?;
    writeln!(out)?;
    if report["pass"] == false {
        return Err("visual checks failed. See report on stdout".into());
    }
    Ok(())
}
