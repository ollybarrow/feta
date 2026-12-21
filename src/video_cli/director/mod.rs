//! Publish an offline 3D camera editor with the complete validated storyboard.
use feta::{
    inspect::video::{Storyboard, Video},
    operations::{output_directory, write_new, Fault},
};
use serde::Serialize;
use serde_json::{json, Value};
use std::{collections::HashSet, path::Path};

const TEMPLATE: &str = concat!(
    include_str!("head.html"),
    "<style>",
    include_str!("director.css"),
    "\n",
    include_str!("controls.css"),
    "</style></head>",
    include_str!("director.html"),
    "<script>\n'use strict';\n",
    include_str!("camera.js"),
    "\n",
    include_str!("geometry.js"),
    "\n",
    include_str!("render.js"),
    "\n",
    include_str!("state.js"),
    "\n",
    include_str!("timeline.js"),
    "\n",
    include_str!("controls.js"),
    "\n",
    include_str!("director.js"),
    "\n</script></body></html>",
);
const SLOT: &str = "__FETA_DIRECTOR__";
const MAX_BYTES: usize = 64 << 20;

pub(super) fn check_options(seen: &HashSet<&str>, still: bool) -> Result<(), Fault> {
    // Only camera and motion inputs belong in this offline workflow.
    const ALLOWED: &[&str] = &[
        "--director",
        "--preset",
        "--seconds",
        "--fps",
        "--storyboard",
        "--size",
        "--4k",
        "--focus",
        "--background",
        "--motion",
        "--play",
    ];
    if still {
        return Err("use feta video for --director".into());
    }
    if let Some(flag) = seen.iter().copied().filter(|s| !ALLOWED.contains(s)).min() {
        return Err(format!("use --director without {flag}").into());
    }
    Ok(())
}

#[derive(Serialize)]
struct Project<'a> {
    storyboard: &'a Storyboard,
    scene: &'a Value,
}

fn page(project: Project<'_>) -> Result<String, Fault> {
    // Escape scene and shot names so they cannot close the JSON script element.
    let data = serde_json::to_string(&project)?.replace('<', "\\u003c");
    if TEMPLATE.len() - SLOT.len() + data.len() > MAX_BYTES {
        return Err("director exceeds 64 MiB. Use a smaller model or motion plan".into());
    }
    Ok(TEMPLATE.replacen(SLOT, &data, 1))
}

pub(super) fn export(path: &str, board: &Storyboard, video: &Video) -> Result<Value, Fault> {
    let dest = Path::new(path);
    if !path.ends_with(".html") || dest.try_exists()? {
        return Err("choose a new .html file for --director".into());
    }
    output_directory(dest)?;
    // Defaults and a --focus override can expand a valid input beyond the
    // storyboard reader's limit. Don't create a page it cannot round-trip.
    if serde_json::to_vec(board)?.len() > 256 * 1024 {
        return Err("director storyboard exceeds 256 KiB after applying defaults".into());
    }
    let scene = video.director_scene()?;
    let parts = scene["parts"].as_array().ok_or("missing director parts")?;
    let html = page(Project {
        storyboard: board,
        scene: &scene,
    })?;
    write_new(dest, html.as_bytes(), |_| Ok(()))?;
    Ok(json!({
        "director": path, "bytes": html.len(), "size": board.size, "fps": board.fps,
        "frames": video.frame_count(), "shots": board.shots.len(), "parts": parts.len(),
        "animated": !scene["motion"].is_null()
    }))
}
