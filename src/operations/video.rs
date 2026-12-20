//! Session-only video planning and individual PNG proofs. Encoding stays in the CLI.
use super::{tool, Fault, Session};
use crate::inspect::video::{preset, Storyboard, Video};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub(super) fn descriptors() -> Vec<Value> {
    let motion = crate::protocol::motion_schema();
    let size = json!({"type":"array","minItems":2,"maxItems":2,
        "items":{"type":"integer","minimum":64,"maximum":4096,"multipleOf":2},
        "description":"Even width and height in pixels, up to 4096 × 2160 total pixels."});
    let fps = json!({"type":"integer","minimum":1,"maximum":60,"default":24});
    let focus = json!({"type":"string","minLength":1,"description":"Exact part name. Omit to frame the entire scene."});
    let background = json!({"type":"string","description":"studio or an opaque #RRGGBB colour."});
    let mut plan = tool("plan_video",
        "Plan a 3D product video with optional inline joint motion. Returns an editable camera storyboard for feta video --storyboard MP4 export. Keep motion separate and pass it again to video_frame.",
        json!({
            "preset":{"type":"string","enum":["showcase","orbit","push"],"default":"showcase"},
            "seconds":{"type":"number","exclusiveMinimum":0,"maximum":600,"default":6},
            "fps":fps,"size":size,"focus":focus,"background":background,"motion":motion
        }), &[]);
    plan["inputSchema"]["examples"] = json!([{"preset":"orbit","size":[640,360],"seconds":4}]);
    let key = json!({"type":"array","minItems":3,"maxItems":3,"items":{"type":"number"},
        "description":"Camera yaw and pitch in degrees, then zoom."});
    let shot = json!({"type":"object","additionalProperties":false,"required":["frames","from","to"],
    "properties":{
        "frames":{"type":"integer","minimum":1,"maximum":36000},"from":key,"to":key,
        "anchor":{"type":"array","minItems":2,"maxItems":2,"items":{"type":"number","minimum":0,"maximum":1}},
        "easing":{"type":"string","enum":["smooth","linear"]},"focus":focus,"background":background
    }});
    let mut frame = tool("video_frame",
        "Render a PNG with optional joint motion and realistic keyframe preview. Pass the storyboard from plan_video, the same inline motion plan and a zero-based frame index. Uses local shading only.",
        json!({
            "storyboard":{"type":"object","additionalProperties":false,"required":["fps","size","shots"],
                "properties":{"fps":fps,"size":size,"shots":{"type":"array","minItems":1,"maxItems":128,"items":shot}}},
            "frame":{"type":"integer","minimum":0},
            "motion":motion,
            "realism":{"type":"string","enum":["commercial","cinematic"],
                "description":"Enable realistic lighting. Defaults to commercial when style, finishes or protect is supplied."},
            "style":{"type":"string","enum":["luxury"]},
            "finishes":{"type":"object","description":"Map exact part names to temporary surface finishes.",
                "additionalProperties":{"type":"string","enum":["optical","leather","rubber","satin"]}},
            "protect":{"type":"array","items":{"type":"string","minLength":1},
                "description":"Keep the original shading on these exact part names."}
        }), &["storyboard","frame"]);
    frame["inputSchema"]["examples"] = json!([{"frame":12,"storyboard":{
        "fps":24,"size":[320,180],"shots":[{"frames":48,"from":[0,15,1],"to":[45,5,1.2]}]
    }}]);
    vec![plan, frame]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    motion: Option<Value>,
    preset: Option<String>,
    seconds: Option<f64>,
    fps: Option<u32>,
    size: Option<[usize; 2]>,
    focus: Option<String>,
    background: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Style {
    Luxury,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame {
    storyboard: Storyboard,
    motion: Option<Value>,
    frame: usize,
    realism: Option<String>,
    style: Option<Style>,
    finishes: Option<BTreeMap<String, String>>,
    protect: Option<Vec<String>>,
}

fn prepare(s: &Session, board: &Storyboard, motion: Option<&Value>) -> Result<Video, String> {
    match motion {
        Some(plan) => Video::from_motion(s, board, plan),
        None => Video::from_session(s, board),
    }
}

pub(super) fn run(s: &Session, op: &str, args: Value) -> Result<Value, Fault> {
    match op {
        "plan_video" => {
            let options: Plan = serde_json::from_value(args)?;
            let mut board = preset(
                options.preset.as_deref().unwrap_or("showcase"),
                options.seconds.unwrap_or(6.),
                options.fps.unwrap_or(24),
            )?;
            if let Some(size) = options.size {
                board.size = size;
            }
            for shot in &mut board.shots {
                shot.focus.clone_from(&options.focus);
                if let Some(color) = &options.background {
                    shot.background.clone_from(color);
                }
            }
            let video = prepare(s, &board, options.motion.as_ref())?;
            Ok(json!({"storyboard":board,"frames":video.frame_count()}))
        }
        "video_frame" => {
            let Frame {
                storyboard,
                motion,
                frame,
                realism,
                style,
                finishes,
                protect,
            } = serde_json::from_value(args)?;
            let mut video = prepare(s, &storyboard, motion.as_ref())?;
            if realism.is_some() || style.is_some() || finishes.is_some() || protect.is_some() {
                video.enable_realism(
                    realism.as_deref().unwrap_or("commercial"),
                    style.is_some(),
                    &finishes.unwrap_or_default(),
                    &protect.unwrap_or_default(),
                )?;
            }
            let png = video.png(frame)?;
            let mut result = json!({"frame":frame,"frames":video.frame_count(),"size":storyboard.size,
                "fps":storyboard.fps,"pngBase64":STANDARD.encode(png)});
            if let Some(seconds) = video.playback_time(frame) {
                result["motionTimeSeconds"] = json!(seconds);
            }
            Ok(result)
        }
        _ => Err("unknown video operation".into()),
    }
}
