mod coordinate;
mod editor;
mod envelope;
mod ik;
mod joint_path;
mod review;
mod route;
use crate::versioning::files;
use feta::{
    animation,
    motion::{self, Bindings, ClipFormat},
    operations::{output_directory, write_new, Fault},
    params,
    protocol::parse_unique,
};
use serde_json::{json, Value};
use std::{fs, path::Path};
pub const COMMANDS: &[&str] = &[
    "motion",
    "parametric",
    "animate",
    "pose",
    "route-motion",
    "coordinate-motion",
    "review-motion",
    "motion-envelope",
    "solve-motion",
    "route-joints",
];
const HELP: &str = "feta parametric SOURCE.json PLAN.json [--set name=value]... -o NEW.json
feta animate SOURCE.json|MODEL.glb PLAN.json [--set name=value]... [--repair] [--standard | --fbx] -o NEW_DIR
feta animate SOURCE.json|MODEL.glb [PLAN.json] --editor NEW.html
feta route-motion SOURCE.json|MODEL.glb REQUEST.json [--editor] -o NEW_DIR
feta coordinate-motion SOURCE.json|MODEL.glb REQUEST.json [--review] -o NEW_DIR
feta review-motion SOURCE.json|MODEL.glb PLAN.json [--compare OTHER.json] [--substeps 1..16] -o NEW_DIR
feta motion-envelope SOURCE.json|MODEL.glb PLAN.json --cell METRES [--margin METRES] [--part SELECTOR]... -o NEW_DIR
feta solve-motion SOURCE.json|MODEL.glb REQUEST.json [--review] -o NEW_DIR
feta route-joints SOURCE.json|MODEL.glb REQUEST.json [--review] -o NEW_DIR
Use --fbx on a native scene or snapshot to create an animated FBX.
feta pose ANIMATED.glb --time SECONDS -o NEW.glb
Pass a scene or semantic snapshot as SOURCE. See docs/motion.md and docs/parameters.md.";

pub(crate) fn save(file: &Path, bytes: &[u8]) -> Result<(), Fault> {
    write_new(file, bytes, |_| Ok(()))
}
fn pose(file: &str, time: &str, out: &str) -> Result<Value, Fault> {
    let seconds = time
        .parse::<f64>()
        .map_err(|_| "expected time in seconds")?;
    let bytes = crate::mechanical_cli::read(file)?;
    let posed = animation::pose(&bytes, seconds)?;
    save(Path::new(out), &posed)?;
    Ok(json!({"path":out,"time":seconds,"bytes":posed.len()}))
}

pub fn run(cmd: &str, args: &[String]) -> Result<Value, Fault> {
    if cmd == "route-joints" {
        return joint_path::run(args);
    }
    if cmd == "solve-motion" {
        return ik::run(args);
    }
    if cmd == "motion-envelope" {
        return envelope::run(args);
    }
    if cmd == "coordinate-motion" {
        return coordinate::run(args);
    }
    if cmd == "review-motion" {
        return review::run(args);
    }
    if cmd == "route-motion" {
        return route::run(args);
    }
    if cmd == "motion" || args == ["--help"] {
        return Ok(
            json!({"usage":HELP,"editorGuide":"docs/motion-editor.md","joints":["hinge","slider","link"],"checks":["travel","displacement","attachment","clearance","loop"],"units":"seconds, degrees, metres"}),
        );
    }
    if cmd == "pose" {
        if let [file, t, time, o, out] = args {
            if t == "--time" && o == "-o" && out.ends_with(".glb") {
                return pose(file, time, out);
            }
        }
        return Err(HELP.into());
    }
    if cmd == "animate" && args.iter().any(|s| s == "--editor") {
        return editor::run(args);
    }
    let [file, plan, mut_flags @ .., o, out] = args else {
        return Err(HELP.into());
    };
    if o != "-o" {
        return Err(HELP.into());
    }
    let mut flags = mut_flags;
    let mut bindings = Bindings::new();
    let (mut repair, mut format) = (false, ClipFormat::Packed);
    while let Some((flag, rest)) = flags.split_first() {
        flags = rest;
        match flag.as_str() {
            "--repair" if cmd == "animate" && !repair => repair = true,
            "--standard" if cmd == "animate" && format == ClipFormat::Packed => {
                format = ClipFormat::Standard
            }
            "--fbx" if cmd == "animate" && format == ClipFormat::Packed => format = ClipFormat::Fbx,
            "--set" => {
                let (binding, rest) = flags.split_first().ok_or(HELP)?;
                let (key, value) = binding.split_once('=').ok_or(HELP)?;
                if bindings
                    .insert(key.into(), value.parse().map_err(|_| HELP)?)
                    .is_some()
                {
                    return Err(format!("duplicate override {key}").into());
                }
                flags = rest;
            }
            _ => return Err(HELP.into()),
        }
    }
    let path = Path::new(out);
    output_directory(path)?;
    if path.try_exists()? {
        return Err("choose a new output".into());
    }
    let spec = parse_unique(&files::input(plan)?)?;
    if cmd == "animate" && file.to_ascii_lowercase().ends_with(".glb") {
        if format == ClipFormat::Fbx {
            return Err("animated FBX needs a native scene or snapshot".into());
        }
        if format == ClipFormat::Standard {
            return Err("GLB animation preserves the input profile. Supply an uncompressed input for Standard.".into());
        }
        let imported = feta::inspect::import::glb(&crate::mechanical_cli::read(file)?)?;
        fs::create_dir(path)?;
        return crate::mechanical_cli::run(&imported, &spec, &bindings, repair, path);
    }
    let (source, is_snapshot) = files::source(file)?;
    if cmd == "parametric" {
        if !out.ends_with(".json") {
            return Err("parametric expects .json output".into());
        }
        let (model, values) = params::variant(&source, &spec, &bindings)?;
        let bytes = if is_snapshot || !model.groups.is_empty() {
            serde_json::to_vec(&model)?
        } else {
            serde_json::to_vec(&model.scene)?
        };
        save(path, &bytes)?;
        return Ok(json!({"path":out,"parts":model.scene.parts.len(),"parameters":values}));
    }
    let result = motion::animate_as(&source, &spec, &bindings, repair, format)?;
    fs::create_dir(path)?;
    save(
        &path.join("report.json"),
        &serde_json::to_vec_pretty(&result.report)?,
    )?;
    let Some(bytes) = result.model else {
        return Err(format!("motion failed, see {out}/report.json").into());
    };
    // Explicit meshes in a plan can contain millions of coordinate tokens.
    // Keep large plans compact so they stay within the input limit on replay.
    let compact = serde_json::to_vec(&result.plan)?;
    let plan = if compact.len() > 64 * 1024 {
        compact
    } else {
        serde_json::to_vec_pretty(&result.plan)?
    };
    save(&path.join("motion.json"), &plan)?;
    save(
        &path.join("snapshot.json"),
        &serde_json::to_vec(&result.snapshot)?,
    )?;
    let model = path.join(if format == ClipFormat::Fbx {
        "model.fbx"
    } else {
        "model.glb"
    });
    save(&model, &bytes)?;
    Ok(
        json!({"path":model,"bytes":bytes.len(),"repaired":result.report["repaired"],
        "triangles":result.report["triangles"],"report":path.join("report.json")}),
    )
}
