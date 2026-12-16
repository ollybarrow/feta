//! Publish the CLI review bundle only after every requested export succeeds.
use crate::{
    glb, motion,
    operations::{self, Fault, MAX_SCENE_BYTES},
    preview,
    project::Snapshot,
    protocol,
    session::Session,
};
use serde_json::{json, Value};
use std::{fmt::Write, fs, io::Read, path::Path};

const HELP: &str = "feta disassemble SCENE.json [-o NEW_DIR] [--plan RULES.json] [--anchor PART] [--gap-mm MM] [--direction +y]
Without -o, print the removal plan. Supply a new directory to save the review files.
RULES.json contains plan_disassembly arguments. CLI flags override individual fields.
Blocked plans return a failure with diagnostics and no geometry exports.";

fn rules(path: &str) -> Result<Value, Fault> {
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(MAX_SCENE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_SCENE_BYTES {
        return Err("disassembly rules exceed 8 MiB".into());
    }
    let rules = protocol::parse_unique(&bytes)?;
    if !rules.is_object()
        || ["scene", "ifRevision", "progress"]
            .iter()
            .any(|k| rules.get(*k).is_some())
    {
        return Err("--plan expects a JSON object without scene, ifRevision or progress".into());
    }
    Ok(rules)
}

fn options(flags: &[String]) -> Result<(Option<&Path>, Value), Fault> {
    let mut overrides = serde_json::Map::new();
    let mut plan = None;
    let mut dest = None;
    let mut pairs = flags.chunks_exact(2);
    for pair in &mut pairs {
        let (flag, value) = (pair[0].as_str(), pair[1].as_str());
        if value.trim().is_empty() {
            return Err(format!("{flag} requires a value").into());
        }
        let repeated = match flag {
            "--plan" => plan.replace(value).is_some(),
            "-o" | "--output" => dest.replace(Path::new(value)).is_some(),
            "--anchor" => overrides.insert("anchor".into(), json!(value)).is_some(),
            "--direction" => overrides
                .insert("preferredDirection".into(), json!(value))
                .is_some(),
            "--gap-mm" => {
                let n = value
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .ok_or("--gap-mm expects a finite number")?;
                overrides.insert("gapMm".into(), json!(n)).is_some()
            }
            _ => return Err(format!("unknown disassembly option {flag:?}\n{HELP}").into()),
        };
        if repeated {
            return Err(format!("duplicate disassembly option {flag}").into());
        }
    }
    if !pairs.remainder().is_empty() {
        return Err(format!("missing option value\n{HELP}").into());
    }
    let mut options = plan.map(rules).transpose()?.unwrap_or_else(|| json!({}));
    options.as_object_mut().unwrap().extend(overrides);
    Ok((dest, options))
}

// Escape punctuation and line breaks in user-controlled part names.
fn name(v: &Value) -> String {
    let mut out = String::new();
    for c in v.as_str().unwrap_or("?").chars() {
        if c.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(if c.is_control() { ' ' } else { c });
    }
    out
}

fn instructions(report: &Value) -> String {
    let anchor = name(&report["anchor"]);
    let mut text = format!("# Disassembly review\n\nKeep **{anchor}** fixed. Directions use the source scene axes. Distances are in millimetres.\n\n");
    if report["pass"] != true {
        text.push_str("## Blocked\n\nNo complete sequence was found. Review the constraints and clearance diagnostics in `report.json` before changing the rules.\n\n");
        for row in report["blocked"].as_array().into_iter().flatten() {
            writeln!(text, "- {}", name(&row["part"])).unwrap();
        }
        return text;
    }

    text.push_str("Open `viewer.html` to inspect the sequence. Check tool access, joints, wiring and supports before working on a physical assembly. The distances describe the exploded layout.\n\n## Removal order\n\n");
    let mut count = 0;
    for step in report["steps"].as_array().into_iter().flatten() {
        count += 1;
        let fastener = if step["fastener"] == true {
            "fastener "
        } else {
            ""
        };
        writeln!(
            text,
            "{count}. Move {fastener}**{}** along `{}` by {:.3} mm.",
            name(&step["part"]),
            step["direction"].as_str().unwrap_or("?"),
            step["distanceMm"].as_f64().unwrap_or_default()
        )
        .unwrap();
    }
    if count == 0 {
        text.push_str("No moving parts.\n");
    } else {
        text.push_str("\nFor reassembly, review the steps in reverse order and reverse each direction. Check fastener specifications separately.\n");
    }
    text
}

fn exports(dir: &Path, session: &Session, result: &Value) -> Result<(), Fault> {
    let data = serde_json::to_vec(&result["scene"])?;
    if data.len() as u64 > MAX_SCENE_BYTES {
        return Err("exploded scene exceeds 8 MiB".into());
    }
    let mut exploded = Session::default();
    exploded.load(serde_json::from_slice(&data)?)?;
    let meshes = exploded.meshes();
    fs::write(dir.join("exploded.json"), data)?;
    fs::write(dir.join("exploded.glb"), glb::standard(&meshes)?)?;
    fs::write(dir.join("preview.png"), preview::png(&meshes, "iso", 768)?)?;
    fs::write(dir.join("viewer.html"), super::viewer(session, result)?)?;
    if !result["motion"].is_null() {
        let source = Snapshot {
            scene: session.scene(),
            groups: Default::default(),
        };
        let clip = motion::animate(&source, &result["motion"], &Default::default(), false, true)?;
        let model = clip.model.ok_or_else(|| Fault {
            code: "motion_failed".into(),
            message: "disassembly animation checks failed".into(),
            report: Some(clip.report),
        })?;
        fs::write(
            dir.join("motion.json"),
            serde_json::to_vec_pretty(&result["motion"])?,
        )?;
        fs::write(dir.join("animated.glb"), model)?;
    }
    Ok(())
}

fn ensure_new(path: &Path) -> Result<(), Fault> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
        Ok(_) => Err("choose a new disassembly output directory".into()),
    }
}

fn publish(dest: &Path, session: &Session, rules: &Value, result: &mut Value) -> Result<(), Fault> {
    let parent = operations::output_directory(dest)?;
    ensure_new(dest)?;
    let tmp = tempfile::Builder::new()
        .prefix(".feta-disassembly-")
        .tempdir_in(parent)?;
    let dir = tmp.path();
    fs::write(
        dir.join("source.json"),
        serde_json::to_vec(&session.scene())?,
    )?;
    fs::write(dir.join("rules.json"), serde_json::to_vec_pretty(rules)?)?;
    fs::write(dir.join("instructions.md"), instructions(result))?;
    if result["pass"] == true {
        exports(dir, session, result)?;
    }
    let fields = result.as_object_mut().ok_or("invalid disassembly report")?;
    fields.remove("scene");
    fields.remove("motion");
    let mut files = vec!["report.json".to_string()];
    for file in fs::read_dir(dir)? {
        files.push(file?.file_name().to_string_lossy().into_owned());
    }
    files.sort();
    result["files"] = json!(files);
    result["dir"] = json!(dest);
    fs::write(dir.join("report.json"), serde_json::to_vec_pretty(result)?)?;
    // POSIX rename can replace an existing empty directory. Claim the
    // name exclusively after staging, then replace only our reservation.
    // Windows already refuses to replace a directory on rename.
    #[cfg(unix)]
    fs::create_dir(dest)?;
    if let Err(error) = fs::rename(dir, dest) {
        #[cfg(unix)]
        let _ = fs::remove_dir(dest);
        return Err(error.into());
    }
    Ok(())
}

pub fn run_cli(args: &[String]) -> Result<Value, Fault> {
    if args.is_empty() || args == ["--help"] || args == ["-h"] {
        return Ok(json!({"usage":HELP}));
    }
    let (dest, rules) = options(&args[1..])?;
    let mut session = operations::read_scene(Path::new(&args[0]))?;
    let op = if dest.is_some() {
        "exploded_view"
    } else {
        "plan_disassembly"
    };
    let mut result = operations::run(&mut session, op, rules.clone())?;
    if let Some(dest) = dest {
        publish(dest, &session, &rules, &mut result)?;
    } else if let Some(fields) = result.as_object_mut() {
        fields.remove("motion");
    }
    if result["pass"] != true {
        return Err(Fault {
            code: "disassembly_blocked".into(),
            message: "no complete disassembly sequence was found".into(),
            report: Some(result),
        });
    }
    Ok(result)
}
