//! Plan waits for several rigid payloads moving on a shared clock.
use super::{plans::snapshot, tool, Fault, Session};
use crate::{motion::route::coordinate, protocol::motion_groups_schema};
use serde_json::{json, Value};

fn request_schema() -> Value {
    let selectors = json!({"type":"array","maxItems":1024,"items":{"type":"string","minLength":1}});
    let mut parts = selectors.clone();
    parts["minItems"] = json!(1);
    parts["description"] = json!("Move this selection as one rigid body. Use part names, prefix*, @group or role:ROLE. Payloads must be disjoint.");
    let mut obstacles = selectors;
    obstacles["description"] = json!("Stationary selectors to avoid. Omit for all stationary parts or pass [] to ignore them. Moving payloads always avoid each other.");
    let waypoint = json!({
        "type":"object","additionalProperties":false,"required":["offset","frames"],
        "properties":{
            "offset":{"type":"array","minItems":3,"maxItems":3,
                "items":{"type":"number","minimum":-1e9,"maximum":1e9},
                "description":"Destination XYZ offset in metres from rest. Zero is the implicit start. Each offset must differ from the previous one."},
            "frames":{"type":"integer","minimum":1,"maximum":240,
                "description":"Travel frames from the previous offset, excluding waits."}
        }
    });
    let payload = json!({
        "type":"object","additionalProperties":false,"required":["id","parts","waypoints"],
        "properties":{
            "id":{"type":"string","minLength":1,"maxLength":100,
                "description":"Unique payload name of at most 100 UTF-8 bytes without outer whitespace or control characters."},
            "parts":parts,
            "waypoints":{"type":"array","minItems":1,"maxItems":16,"items":waypoint,
                "description":"Straight translations in order, totalling at most 240 travel frames for this payload."}
        }
    });
    json!({
        "type":"object","additionalProperties":false,"required":["payloads","clearance"],
        "properties":{
            "payloads":{"type":"array","minItems":2,"maxItems":4,"items":payload},
            "obstacles":obstacles,
            "clearance":{"type":"number","minimum":0,"maximum":1e9,
                "description":"Minimum gap in metres between payloads and to selected obstacles. Contact blocks motion."},
            "probe":{"type":"number","minimum":0,
                "description":"Search radius in metres for sampled mesh checks, at least clearance."},
            "fps":{"type":"integer","minimum":1,"maximum":120,"default":24}
        }
    })
}

pub(super) fn descriptors() -> Vec<Value> {
    let mut descriptor = tool("coordinate_motion",
        "Minimize completion time for two to four payloads on fixed translation paths. Insert whole-frame waits to avoid collisions using conservative swept boxes for up to 32,768 part pairs. Read schedule for timing and compare baseline (simultaneous starts, may collide) with motion (scheduled). Pass motion as plan to simulate_motion or animate for mesh checks.",
        json!({"request":request_schema(),"groups":motion_groups_schema()}),
        &["request"]);
    descriptor["inputSchema"]["examples"] = json!([{"request":{
        "payloads":[
            {"id":"Red","parts":["Red *"],"waypoints":[{"offset":[0.6,0,0],"frames":12}]},
            {"id":"Blue","parts":["Blue *"],"waypoints":[{"offset":[0,0,0.6],"frames":12}]}
        ],
        "clearance":0.008,"fps":12,"probe":0.05
    }}]);
    vec![descriptor]
}

pub(super) fn run(s: &Session, _: &str, mut args: Value) -> Result<Value, Fault> {
    let source = snapshot(s, args.get_mut("groups").map(Value::take))?;
    let result = coordinate::native(&source, &args["request"])?;
    let mut out = json!({});
    out["motion"] = result.motion;
    out["baseline"] = result.baseline;
    out["schedule"] = result.report;
    Ok(out)
}
