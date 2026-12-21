use crate::realism_cli;
use serde_json::{json, Value};

pub(super) const USAGE: &str = "feta video SCENE.json|MODEL.glb [--motion JOINTS.json | --play] [--callouts CUES.json] [--preset showcase|orbit|push --seconds N --fps N | --storyboard PLAN.json] [--focus PART] [--background studio|#RRGGBB] [--size WxH | --4k] [--plan [-o NEW.json] | --frame INDEX -o NEW.png | --director NEW.html | --editor NEW.html [--frame INDEX | --range START:END] | --passes NEW_DIR [--frame INDEX | --range START:END] [--mask PART]... [--depth-range METRES] | -o NEW.mp4]";

pub(super) fn describe() -> Value {
    json!({
        "usage": USAGE,
        "guide": "docs/video.md",
        "motionGuide": "docs/animated-films.md",
        "director": "Edit shots offline in 3D and export the storyboard. Apply callouts and realism when rendering.",
        "directorGuide": "docs/video-director.md",
        "editorGuide": "docs/video-editor.md",
        "passGuide": "docs/render-passes.md",
        "calloutGuide": "docs/video-callouts.md",
        "realism": realism_cli::HELP,
        "realismGuide": "docs/realism.md",
        "defaults": {"preset":"showcase","seconds":6,"fps":24,"size":[1280,720]},
        "encoding": "MP4 requires FFmpeg with libx264. Plans and PNGs work without it."
    })
}
