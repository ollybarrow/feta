//! Publish a proof or movie only after validating the output and rendering its frames.
use super::encode;
use crate::realism_cli::{Audit, Options};
use feta::{
    inspect::video::{Storyboard, Video},
    operations::{write_new, Fault},
};
use serde_json::{json, Value};
use std::path::Path;

pub(super) fn save(
    dest: &str,
    frame: Option<usize>,
    board: &Storyboard,
    look: &Options,
    video: &mut Video,
    enhance: bool,
) -> Result<Value, Fault> {
    let file = Path::new(dest);
    let frames = video.frame_count();
    if frame.is_some_and(|i| i >= frames) {
        return Err(format!("expected frame 0..{}", frames - 1).into());
    }
    match frame {
        Some(_) if !dest.ends_with(".png") => return Err("--frame requires a .png output".into()),
        None if !dest.ends_with(".mp4") => return Err("video requires a .mp4 output".into()),
        _ => (),
    }
    if frame.is_none() && enhance {
        encode::preflight()?;
    }
    let mut metadata = look.prepare(video, board, file, frame)?;
    let mut result = if let Some(i) = frame {
        let (png, callouts) = video.png_proof(i)?;
        write_new(file, &png, |_| Ok(()))?;
        let mut proof =
            json!({"path":dest,"frame":i,"frames":frames,"size":board.size,"bytes":png.len()});
        if let Some(active) = callouts {
            proof["callouts"] = active;
        }
        proof
    } else {
        let mut audit = look.enabled().then(|| Audit::new(board));
        let bytes = encode::mp4(
            file,
            board.size,
            board.fps,
            frames,
            video.pose_bytes(),
            |i| video.pixels(i),
            |index, pixels| {
                if let Some(a) = &mut audit {
                    a.observe(index, pixels);
                }
            },
        )?;
        if let Some(a) = audit {
            metadata["audit"] = a.report();
        }
        json!({"path":dest,"bytes":bytes,"size":board.size,"fps":board.fps,
        "frames":frames,"seconds":frames as f64/board.fps as f64,"shots":board.shots.len()})
    };
    if look.enabled() {
        result["realism"] = metadata;
    }
    Ok(result)
}
