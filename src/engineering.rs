//! Build on a copy, validate the serialized scene, then publish all files together.
use crate::{
    assembly, electronics, glb,
    model::Scene,
    operations::{output_directory, Fault, MAX_SCENE_BYTES},
    preview,
    session::Session,
    tolerance,
};
use serde_json::{json, Value};
use std::{fs, path::Path};

fn validate(scene: &Scene) -> Result<(Session, Vec<u8>), Fault> {
    let data = serde_json::to_vec(scene)?;
    if data.len() as u64 > MAX_SCENE_BYTES {
        return Err(
            "generated scene exceeds 8 MiB. Split the project into smaller assemblies.".into(),
        );
    }
    let mut session = Session::default();
    session.load(serde_json::from_slice(&data)?)?;
    Ok((session, data))
}

pub fn run(
    base: &Session,
    op: &str,
    plan: Value,
    dest: Option<&Path>,
    inline: bool,
) -> Result<Value, Fault> {
    let (scene, mut report, plan) = match op {
        "electronics" => electronics::solve(base, plan)?,
        "assembly" | "tolerance" => {
            let solve = if op == "assembly" {
                assembly::solve
            } else {
                tolerance::solve
            };
            let (scene, report) = solve(base, &plan)?;
            (scene, report, plan)
        }
        _ => return Err(format!("unknown engineering operation {op:?}").into()),
    };
    let (session, data) = validate(&scene)?;
    let exploded = if op == "assembly" {
        assembly::exploded(&scene, &report)?
            .as_ref()
            .map(validate)
            .transpose()?
    } else {
        None
    };
    let Some(dest) = dest else {
        if inline {
            report["scene"] = serde_json::from_slice(&data)?;
            if op == "electronics" {
                report["plan"] = plan
            }
            if let Some((_, bytes)) = exploded {
                report["exploded"] = serde_json::from_slice(&bytes)?
            }
        }
        return Ok(report);
    };
    let parent = output_directory(dest)?;
    if dest.try_exists()? {
        return Err(format!("choose a new {op} directory").into());
    }
    let temp = tempfile::Builder::new()
        .prefix(".feta-engineering-")
        .tempdir_in(parent)?;
    let dir = temp.path();
    if !base.meshes().is_empty() {
        fs::write(dir.join("source.json"), serde_json::to_vec(&base.scene())?)?;
    }
    fs::write(dir.join("scene.json"), data)?;
    fs::write(dir.join("plan.json"), serde_json::to_vec(&plan)?)?;
    fs::write(dir.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    fs::write(dir.join("model.glb"), glb::packed(&session.meshes())?)?;
    fs::write(
        dir.join("preview.png"),
        preview::png(&session.meshes(), "iso", 768)?,
    )?;
    match op {
        "electronics" => electronics::write(dir, &plan, &report)?,
        "assembly" => {
            fs::write(dir.join("instructions.md"), assembly::instructions(&report))?;
            if let Some((view, bytes)) = exploded {
                fs::write(dir.join("exploded.json"), bytes)?;
                fs::write(dir.join("exploded.glb"), glb::packed(&view.meshes())?)?;
                fs::write(
                    dir.join("exploded.png"),
                    preview::png(&view.meshes(), "iso", 768)?,
                )?;
            }
        }
        "tolerance" => fs::write(dir.join("tolerances.csv"), tolerance::csv(&report))?,
        _ => unreachable!(),
    }
    let mut files = vec![];
    for f in fs::read_dir(dir)? {
        files.push(f?.file_name().to_string_lossy().into_owned());
    }
    files.sort();
    if dest.try_exists()? {
        return Err("destination appeared during build".into());
    }
    fs::rename(dir, dest)?;
    Ok(
        json!({"dir":dest,"files":files,"pass":report["pass"],"warnings":report["warnings"],"parts":scene.parts.len()}),
    )
}
