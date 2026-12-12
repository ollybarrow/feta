//! Infer a plan from a static model. Source geometry stays editable separately.
use crate::{motion_cli::save, versioning::files};
use feta::{
    glb,
    inspect::import::{self, Imported},
    mechanics,
    motion::{self, Bindings},
    operations::{output_directory, Fault},
    project,
};
use serde_json::{json, Value};
use std::{fs, io::Read, path::Path};

const HELP: &str = "feta understand MODEL.glb|SOURCE.json [--split] [--analysis-only] -o NEW_DIR";

pub fn read(file: &str) -> Result<Vec<u8>, Fault> {
    const MAX: u64 = 256 << 20;
    let mut bytes = Vec::new();
    fs::File::open(file)?
        .take(MAX + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX {
        return Err("GLB input exceeds 256 MiB".into());
    }
    Ok(bytes)
}

pub fn analyze(args: &[String]) -> Result<Value, Fault> {
    if args.is_empty() || args == ["--help"] {
        return Ok(json!({"usage":HELP,"guide":"docs/mechanics.md"}));
    }
    let [file, flags @ .., o, out] = args else {
        return Err(HELP.into());
    };
    let analysis = flags.iter().any(|v| v == "--analysis-only");
    let split = flags.iter().any(|v| v == "--split");
    if o != "-o" || flags.len() != usize::from(analysis) + usize::from(split) {
        return Err(HELP.into());
    }
    let dest = Path::new(out);
    output_directory(dest)?;
    if dest.try_exists()? {
        return Err("choose a new output".into());
    }
    let bytes = if file.ends_with(".json") {
        let session = project::session(&files::initial(file)?)?;
        glb::packed(&session.meshes())?
    } else {
        read(file)?
    };
    let input = import::glb(&bytes)?;
    let input = if split {
        import::split(input)?
    } else {
        mechanics::prepare(input)?
    };
    let (assembly, plan) = mechanics::analyze(&input.meshes)?;
    fs::create_dir(dest)?;
    save(&dest.join("source.glb"), &input.base)?;
    save(
        &dest.join("assembly.json"),
        &serde_json::to_vec_pretty(&assembly)?,
    )?;
    let mut result = json!({"assembly":dest.join("assembly.json"),"recognized":plan.is_some(),
        "parts":assembly["parts"],"movingParts":assembly["movingParts"]});
    if let Some(plan) = plan {
        save(
            &dest.join("proposal.json"),
            &serde_json::to_vec_pretty(&plan)?,
        )?;
        result["proposal"] = json!(dest.join("proposal.json"));
        if !analysis {
            let outcome = run(&input, &plan, &Bindings::default(), true, dest)?;
            result
                .as_object_mut()
                .unwrap()
                .extend(outcome.as_object().unwrap().clone());
        }
    }
    Ok(result)
}
pub fn run(
    input: &Imported,
    plan: &Value,
    bindings: &Bindings,
    repair: bool,
    dest: &Path,
) -> Result<Value, Fault> {
    let clip = motion::animate_glb(&input.base, &input.meshes, plan, bindings, repair)?;
    save(
        &dest.join("report.json"),
        &serde_json::to_vec_pretty(&clip.report)?,
    )?;
    let Some(bytes) = clip.model else {
        return Err(format!(
            "motion checks failed, inspect {}",
            dest.join("report.json").display()
        )
        .into());
    };
    save(
        &dest.join("motion.json"),
        &serde_json::to_vec_pretty(&clip.plan)?,
    )?;
    save(&dest.join("model.glb"), &bytes)?;
    Ok(
        json!({"path":dest.join("model.glb"),"bytes":bytes.len(),"repaired":clip.report["repaired"],
        "triangles":clip.report["triangles"],"report":dest.join("report.json")}),
    )
}
