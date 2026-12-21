//! A self-contained editor with unlabelled colour plates and exact part IDs.
mod font;
use super::clip;
use crate::realism_cli;
use base64::{engine::general_purpose::STANDARD, Engine};
use feta::{
    inspect::video::{Storyboard, Video},
    operations::{output_directory, write_new, Fault},
};
use serde_json::{json, Value};
use std::{ops::Range, path::Path};

const TEMPLATE: &str = concat!(
    include_str!("head.html"),
    "<style>",
    include_str!("editor.css"),
    "\n",
    include_str!("timeline.css"),
    "</style></head>",
    include_str!("editor.html"),
    "<script>\n",
    include_str!("tracking.js"),
    "\n",
    include_str!("layout.js"),
    "\n",
    include_str!("state.js"),
    "\n",
    include_str!("canvas.js"),
    "\n",
    include_str!("timeline.js"),
    "\n",
    include_str!("drag.js"),
    "\n",
    include_str!("editor.js"),
    "\n</script></body></html>",
);
const MAX_BYTES: usize = 64 << 20;
const TOO_LARGE: &str = "editor exceeds 64 MiB. Use a shorter --range START:END or smaller --size";

// Never interpolate scene text into markup or let a name close the JSON script.
fn escaped(data: &Value) -> Result<String, Fault> {
    Ok(serde_json::to_string(data)?.replace('<', "\\u003c"))
}

fn page(
    video: &Video,
    board: &Storyboard,
    range: Range<usize>,
    callouts: Option<Value>,
) -> Result<String, Fault> {
    let (font, metrics) = font::assets();
    let template =
        TEMPLATE
            .replacen("__FETA_FONT__", &font, 1)
            .replacen("__FETA_METRICS__", &metrics, 1);
    let (head, tail) = template
        .split_once("__FETA_FILM__")
        .ok_or("missing film template")?;
    let info = escaped(&json!({"size":board.size,"fps":board.fps,
        "storyboard":board,"callouts":callouts}))?;

    // Append a bounded batch in frame order. Account for the full document, including
    // base64 expansion, escaped metadata, font, scripts and closing tags.
    let mut html = String::from(head);
    html.push_str(info.strip_suffix('}').ok_or("invalid editor metadata")?);
    html.push_str(",\"frames\":[");
    let limit = MAX_BYTES.checked_sub(2 + tail.len()).ok_or(TOO_LARGE)?;
    let mut shot = 0;
    let mut end = board.shots[0].frames;
    let workers = clip::workers(board.size, video.pose_bytes());
    let render = |i| video.editor_frame(i);
    for start in range.clone().step_by(workers) {
        let batch = clip::batch(start..range.end.min(start + workers), &render)?;
        for (offset, mut bundle) in batch.into_iter().enumerate() {
            let i = start + offset;
            while i >= end {
                shot += 1;
                end += board.shots[shot].frames;
            }
            let ids = bundle.images.remove("parts").ok_or("missing part IDs")?;
            let plate = bundle.images.remove("clean").ok_or("missing plate")?;
            let mut frame = json!({"frame":i,"shot":shot});
            frame["parts"] = bundle.metadata["parts"].take();
            frame["ids"] = Value::String(STANDARD.encode(ids));
            frame["plate"] = Value::String(STANDARD.encode(plate));
            let data = escaped(&frame)?;
            if i != range.start {
                html.push(',');
            }
            if html.len() + data.len() > limit {
                return Err(TOO_LARGE.into());
            }
            html.push_str(&data);
        }
    }
    html.push_str("]}");
    html.push_str(tail);
    Ok(html)
}

pub(super) fn export(
    path: &str,
    range: Range<usize>,
    board: &Storyboard,
    look: &realism_cli::Options,
    video: &mut Video,
    callouts: Option<Value>,
) -> Result<Value, Fault> {
    let dest = Path::new(path);
    if !path.ends_with(".html") || dest.try_exists()? {
        return Err("choose a new .html file for --editor".into());
    }
    if board.size.iter().any(|&n| n < 240) {
        return Err("editor requires both frame dimensions to be at least 240 pixels".into());
    }
    output_directory(dest)?;
    look.prepare(video, board, dest, None)?;
    let html = page(video, board, range.clone(), callouts)?;
    write_new(dest, html.as_bytes(), |_| Ok(()))?;
    Ok(
        json!({"editor":path,"bytes":html.len(),"size":board.size,"fps":board.fps,
        "frames":range.len(),"range":[range.start,range.end],"totalFrames":video.frame_count()}),
    )
}
