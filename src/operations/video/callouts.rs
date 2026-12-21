use serde_json::{json, Value};

pub(super) fn schema() -> Value {
    let line = json!({"type":"string","minLength":1,"maxLength":64,
        "description":"One nonblank line that fits the card and uses supported font glyphs."});
    let cue = json!({
        "type":"object","additionalProperties":false,
        "required":["part","text","slot","start","end"],
        "properties":{
            "part":{"type":"string","minLength":1,"description":"Exact part name to track."},
            "text":line,"detail":line,
            "slot":{"type":"string","enum":["topLeft","middleLeft","bottomLeft",
                "topRight","middleRight","bottomRight"]},
            "start":{"type":"integer","minimum":0,"description":"First frame, zero-based across all shots."},
            "end":{"type":"integer","minimum":1,"description":"Exclusive end frame."},
            "fade":{"type":"integer","minimum":0,"default":0,"description":"Fade duration in frames."}
        }
    });
    json!({
        "type":"object","required":["cues"],"additionalProperties":false,
        "description":"Track named parts with timed labels. Both frame dimensions must be at least 240 pixels. Read callouts for active labels and their visibility, or passInfo.callouts for a pass.",
        "properties":{
            "accent":{"type":"string","pattern":"^#[0-9a-fA-F]{6}$"},
            "cues":{"type":"array","minItems":1,"maxItems":128,"items":cue}
        },
        "examples":[{"cues":[{"part":"Lens glass","text":"Optics","slot":"topLeft","start":0,"end":24}]}]
    })
}
