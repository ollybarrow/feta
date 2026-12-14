use crate::{motion_cli::save, reverse_input::read};
use feta::{
    operations::{output_directory, Fault},
    reverse,
};
use serde_json::{json, Value};
use std::{fs, path::Path};
const HELP: &str =
    "feta reverse MODEL.glb|MODEL.obj|MODEL.stl|MODEL.3mf|MODEL.step|MODEL.iges [--split] [--tolerance-mm N] -o NEW_DIR";
pub fn run(args: &[String]) -> Result<Value, Fault> {
    if args.is_empty() || args == ["--help"] {
        return Ok(json!({"usage":HELP,"guide":"docs/reverse.md"}));
    }
    let [file, flags @ .., o, dest] = args else {
        return Err(HELP.into());
    };
    if o != "-o" {
        return Err(HELP.into());
    }
    let mut flags = flags;
    let mut split = false;
    let mut mm = None;
    while let Some((flag, rest)) = flags.split_first() {
        flags = rest;
        match flag.as_str() {
            "--split" if !split => split = true,
            "--tolerance-mm" if mm.is_none() => {
                let (num, rest) = flags.split_first().ok_or(HELP)?;
                mm = Some(num.parse().map_err(|_| HELP)?);
                flags = rest;
            }
            _ => return Err(HELP.into()),
        }
    }
    let path = Path::new(dest);
    output_directory(path)?;
    if path.try_exists()? {
        return Err("choose a new output".into());
    }
    let tolerance = mm.unwrap_or(reverse::DEFAULT_MM);
    let data = if crate::cad::format(file).is_some() {
        let session = crate::cad::import(file, tolerance)?;
        feta::glb::standard(&session.meshes())?
    } else {
        read(file)?
    };
    let out = reverse::reconstruct_glb(&data, tolerance, split)?;
    fs::create_dir(path)?;
    save(
        &path.join("scene.json"),
        &serde_json::to_vec(&out.snapshot.scene)?,
    )?;
    save(
        &path.join("snapshot.json"),
        &serde_json::to_vec(&out.snapshot)?,
    )?;
    save(
        &path.join("report.json"),
        &serde_json::to_vec_pretty(&out.report)?,
    )?;
    save(
        &path.join("parameters.json"),
        &serde_json::to_vec(&out.parameters)?,
    )?;
    save(&path.join("model.glb"), &out.model)?;
    Ok(json!({"path":path.join("scene.json"),"summary":out.report["summary"]}))
}
