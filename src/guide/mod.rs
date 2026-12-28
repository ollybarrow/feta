//! Generate a printable manual and offline illustrated instructions from the
//! same ordered panels. Publication happens only after every page succeeds.
mod inventory;
mod layout;
mod manifest;
mod paper;
mod plan;
mod render;
mod web;

use feta::{
    model::Mesh,
    operations::{output_directory, read_scene, Fault},
};
use inventory::Item;
use plan::Plan;
use serde_json::{json, Value};
use std::{fs, path::Path};

type Color = [u8; 3];
const HELP: &str = "feta guide MODEL PLAN.json [--step N] -o NEW_DIR
feta guide check MODEL PLAN.json -o EXISTING_DIR

Build illustrated assembly instructions from a Feta scene, snapshot, static
GLB or STEP/IGES and a plan referencing a CSV parts list and written steps.
Use --step N for a one-based PNG draft. Check verifies the full guide without CAD.
See docs/assembly-guide.md and examples/guide/guide.json.";

pub fn run(args: &[String]) -> Result<Value, Fault> {
    if args.is_empty() || args == ["--help"] || args == ["-h"] {
        return Ok(json!({"usage":HELP}));
    }
    let (check, rest) = match args {
        [cmd, rest @ ..] if cmd == "check" => (true, rest),
        _ => (false, args),
    };
    let [model, file, flags @ .., o, out] = rest else {
        return Err(HELP.into());
    };
    if o != "-o" {
        return Err(HELP.into());
    }
    let dest = Path::new(out);
    let inputs = manifest::Inputs::read(model, Path::new(file))?;
    if check && flags.is_empty() {
        return inputs.check(dest);
    }
    let draft = match flags {
        [] => None,
        [s, n] if s == "--step" && !check => Some(
            n.parse::<usize>()
                .ok()
                .filter(|&n| n > 0 && n <= inputs.plan.steps.len())
                .ok_or("draft step out of range")?,
        ),
        _ => return Err(HELP.into()),
    };
    let parent = output_directory(dest)?;
    if dest.try_exists()? {
        return Err("choose a new guide directory".into());
    }
    let temp = tempfile::Builder::new()
        .prefix(".feta-guide-")
        .tempdir_in(parent)?;
    let dir = temp.path();
    let plan = &inputs.plan;
    let mut items = inventory::read(plan, &inputs.csv)?;
    plan.validate(&mut items)?;
    let draw = |meshes: &[&Mesh]| layout::layout(plan, &items, meshes, draft);
    let ext = Path::new(model)
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let sheets = match ext.as_str() {
        "json" => draw(&read_scene(Path::new(model))?.meshes())?,
        "glb" => {
            let scene = feta::inspect::import::glb(&crate::mechanical_cli::read(model)?)?;
            draw(&scene.meshes.iter().collect::<Vec<_>>())?
        }
        "step" | "stp" | "iges" | "igs" => draw(&feta::cad::import(model, 0.05)?.meshes())?,
        _ => return Err(HELP.into()),
    };
    let mut files = vec![];
    for sheet in &sheets {
        fs::write(dir.join(&sheet.name), sheet.page.crop_png(sheet.height)?)?;
        files.push(sheet.name.clone());
    }
    if draft.is_none() {
        fs::write(dir.join("instructions.txt"), &inputs.written)?;
        fs::write(dir.join("index.html"), web::html(plan, &items, &sheets))?;
        let pages: Vec<_> = sheets.into_iter().map(|s| s.page).collect();
        fs::write(dir.join("guide.pdf"), paper::pdf(&pages, &plan.title)?)?;
        inputs.save(dir, &items)?;
        files.extend(
            [
                "instructions.txt",
                "index.html",
                "guide.pdf",
                "manifest.json",
            ]
            .map(str::to_owned),
        );
    }
    if dest.try_exists()? {
        return Err("destination appeared during guide build".into());
    }
    fs::rename(dir, dest)?;
    Ok(
        json!({"dir":dest,"title":plan.title,"draftStep":draft,"files":files,"steps":plan.steps.len(),"items":items.len()}),
    )
}
