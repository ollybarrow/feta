//! Package an editable rest model and motion plan into one offline page.
use super::{files, output_directory, parse_unique, save, Fault, Path};
use crate::mechanical_cli;
use feta::{inspect::import, motion::editor};
use serde_json::{json, Value};

const TEMPLATE: &str = concat!(
    include_str!("head.html"),
    "<style>",
    include_str!("../../video_cli/director/director.css"),
    "\n",
    include_str!("editor.css"),
    "\n",
    include_str!("tracks.css"),
    "\n",
    include_str!("review.css"),
    "\n",
    include_str!("schedule.css"),
    "\n",
    include_str!("joint_timing.css"),
    "</style></head>",
    include_str!("editor.html"),
    "<script>\n'use strict';\n",
    include_str!("../../video_cli/director/geometry.js"),
    "\n",
    include_str!("../../video_cli/director/render.js"),
    "\n",
    include_str!("kinematics.js"),
    "\n",
    include_str!("state.js"),
    "\n",
    include_str!("trail.js"),
    "\n",
    include_str!("viewport.js"),
    "\n",
    include_str!("timeline.js"),
    "\n",
    include_str!("inspector.js"),
    "\n",
    include_str!("chart.js"),
    "\n",
    include_str!("ramps.js"),
    "\n",
    include_str!("schedule.js"),
    "\n",
    include_str!("goals.js"),
    "\n",
    include_str!("joint_timing.js"),
    "\n",
    include_str!("review.js"),
    "\n",
    include_str!("editor.js"),
    "\n</script></body></html>",
);
const SLOT: &str = "__FETA_MOTION__";
const USAGE: &str = "feta animate SOURCE.json|MODEL.glb [PLAN.json] --editor NEW.html";

pub(super) fn run(args: &[String]) -> Result<Value, Fault> {
    let (source, plan, out) = match args {
        [file, flag, out] if flag == "--editor" => (file, None, out),
        [file, plan, flag, out] if flag == "--editor" && !plan.starts_with("--") => {
            (file, Some(plan), out)
        }
        _ => return Err(USAGE.into()),
    };
    let dest = Path::new(out);
    if !out.ends_with(".html") || dest.try_exists()? {
        return Err("choose a new .html file for --editor".into());
    }
    output_directory(dest)?;
    let spec = match plan {
        Some(path) => Some(parse_unique(&files::input(path)?)?),
        None => None,
    };
    let project = if source.to_ascii_lowercase().ends_with(".glb") {
        editor::imported(import::glb(&mechanical_cli::read(source)?)?, spec)?
    } else {
        editor::native(&files::initial(source)?, spec)?
    };

    let html = page(&project)?;
    let parts = project.scene["parts"].as_array().ok_or("missing parts")?;
    let plan = &project.plan;
    let joints = plan["joints"].as_array().ok_or("missing joints")?;
    save(dest, html.as_bytes())?;
    Ok(json!({
        "editor": out, "bytes": html.len(), "parts": parts.len(), "joints": joints.len(),
        "duration": plan["duration"], "fps": plan["fps"]
    }))
}

pub(super) fn page(project: &impl serde::Serialize) -> Result<String, Fault> {
    // A name or check containing </script> must remain part of the JSON.
    let data = serde_json::to_string(project)?.replace('<', "\\u003c");
    if TEMPLATE.len() - SLOT.len() + data.len() > 64 << 20 {
        return Err("motion editor exceeds 64 MiB. Use a smaller source or plan".into());
    }
    Ok(TEMPLATE.replacen(SLOT, &data, 1))
}
