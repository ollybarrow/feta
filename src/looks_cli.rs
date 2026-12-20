use crate::{mechanical_cli::read, versioning::files::input, BUILD_HELP};
use feta::{
    glb::looks,
    operations::{self, Fault},
    protocol::parse_unique,
};
use serde_json::{json, Value};
use std::{collections::HashSet, path::Path};

const HELP: &str = "feta looks MODEL.glb [--select NAME -o NEW.glb] | feta looks MODEL.glb --gallery [--camera FILE] [--width PX] [--samples N] -o NEW.html";

pub fn build(args: &[String]) -> Result<Value, Fault> {
    let [scene, flags @ .., o, output] = args else {
        return Err(BUILD_HELP.into());
    };
    if o != "-o" {
        return Err(BUILD_HELP.into());
    }
    let (standard, plan) = match flags {
        [] => (false, None),
        [s] if s == "--standard" => (true, None),
        [l, file] if l == "--looks" => (false, Some(file)),
        [s, l, file] | [l, file, s] if s == "--standard" && l == "--looks" => (true, Some(file)),
        _ => return Err(BUILD_HELP.into()),
    };
    let session = operations::read_scene(Path::new(scene))?;
    if let Some(file) = plan {
        let plan = parse_unique(&input(file)?)?;
        operations::export_with_looks(&session, output, standard, &plan)
    } else if standard {
        operations::export_standard(&session, output)
    } else {
        operations::export(&session, output)
    }
}

pub fn run(args: &[String]) -> Result<Value, Fault> {
    match args {
        [] => Ok(json!({"usage":HELP,"guide":"docs/looks.md"})),
        [flag] if flag == "--help" || flag == "-h" => {
            Ok(json!({"usage":HELP,"guide":"docs/looks.md"}))
        }
        [file] => Ok(json!({"variants":looks::list(&read(file)?)?})),
        [file, mode, flags @ .., flag, path] if mode == "--gallery" && flag == "-o" => {
            gallery(file, flags, path)
        }
        [file, select, name, flag, path] if select == "--select" && flag == "-o" => {
            if !path.ends_with(".glb") {
                return Err("selected look needs a new .glb file".into());
            }
            let data = looks::select(&read(file)?, name)?;
            operations::write_new(Path::new(path), &data, |_| Ok(()))?;
            Ok(json!({"path":path,"bytes":data.len(),"selected":name}))
        }
        _ => Err(HELP.into()),
    }
}

fn gallery(file: &str, flags: &[String], output: &str) -> Result<Value, Fault> {
    let path = Path::new(output);
    if !output.ends_with(".html") || path.try_exists()? {
        return Err("gallery requires a new .html file".into());
    }
    operations::output_directory(path)?;
    let mut width = 704;
    let mut samples = 4;
    let mut camera = json!({});
    let mut seen = HashSet::new();
    let mut flags = flags.iter();
    while let Some(key) = flags.next() {
        let value = flags.next().ok_or(HELP)?;
        if !seen.insert(key) {
            return Err(format!("repeated gallery option {key}").into());
        }
        match key.as_str() {
            "--width" => width = value.parse().map_err(|_| "expected a pixel width")?,
            "--samples" => samples = value.parse().map_err(|_| "expected a sample count")?,
            "--camera" => camera = parse_unique(&input(value)?)?,
            _ => return Err(HELP.into()),
        }
    }
    let title = Path::new(file)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Feta");
    let html = looks::gallery(&read(file)?, title, width, samples, camera)?;
    operations::write_new(path, html.as_bytes(), |_| Ok(()))?;
    Ok(json!({"path":output, "bytes":html.len(), "width":width, "samples":samples}))
}
