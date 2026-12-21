//! Plan waits for several rigid payloads moving on a shared clock.
use super::{plans::snapshot, tool, Fault, Session};
use crate::{motion::route::coordinate, protocol::motion_groups_schema};
use serde_json::{json, Value};

fn xyz(description: &str) -> Value {
    json!({"type":"array","minItems":3,"maxItems":3,
        "items":{"type":"number","minimum":-1e9,"maximum":1e9},"description":description})
}

fn limits_schema() -> Value {
    let positive =
        |description: &str| json!({"type":"number","exclusiveMinimum":0,"description":description});
    json!({
        "type":"object","additionalProperties":false,"minProperties":1,
        "description":"Use a quintic ramp from rest to rest on each leg. Set the linear pair for translations and the angular pair for rotations. This payload can wait only at the start or a waypoint.",
        "properties":{
            "speed":positive("Maximum translation speed of the pivot in m/s."),
            "acceleration":positive("Maximum translation acceleration and braking of the pivot in m/s²."),
            "angularSpeed":positive("Maximum rotation speed in degrees/s."),
            "angularAcceleration":positive("Maximum angular acceleration and braking in degrees/s².")
        },
        "dependentRequired":{
            "speed":["acceleration"],"acceleration":["speed"],
            "angularSpeed":["angularAcceleration"],"angularAcceleration":["angularSpeed"]
        }
    })
}

fn request_schema() -> Value {
    let selectors = json!({"type":"array","maxItems":1024,"items":{"type":"string","minLength":1}});
    let mut parts = selectors.clone();
    parts["minItems"] = json!(1);
    parts["description"] = json!("Move this selection as one rigid body. Use part names, prefix*, @group or role:ROLE. Payloads must be disjoint.");
    let mut obstacles = selectors;
    obstacles["description"] = json!("Stationary selectors to avoid. Omit for all stationary parts or pass [] to ignore them. Moving payloads always avoid each other.");
    let mut axis = xyz("Nonzero XYZ direction for right-handed turns. Feta normalizes it.");
    axis["not"] = json!({"const":[0,0,0]});
    let turn = json!({
        "type":"object","additionalProperties":false,"required":["axis","pivot"],
        "description":"Rotate in place or while translating. Set angle on every waypoint for this payload.",
        "properties":{
            "axis":axis,
            "pivot":xyz("World XYZ point in metres at rest. The pivot moves with the payload.")
        }
    });
    let waypoint = json!({
        "type":"object","additionalProperties":false,"required":["offset"],
        "properties":{
            "offset":xyz("Destination XYZ offset in metres from rest. Start at zero. Repeat an offset only to change the angle."),
            "angle":{"type":"number","minimum":-3600,"maximum":3600,
                "description":"Signed degrees from rest, starting at zero. Change by at most 90 degrees per travel frame. Omit for payloads without turn."},
            "frames":{"type":"integer","minimum":1,"maximum":240,
                "description":"Travel frames from the previous pose, excluding waits. Required without limits. With limits, an optional minimum. Feta uses at least four frames per ramp."}
        }
    });
    // Paths start at zero, so any nonzero target requires the corresponding
    // pair of limits when the payload opts into automatic timing.
    let payload = json!({
        "type":"object","additionalProperties":false,"required":["id","parts","waypoints"],
        "properties":{
            "id":{"type":"string","minLength":1,"maxLength":100,
                "description":"Unique payload name of at most 100 UTF-8 bytes without outer whitespace or control characters."},
            "parts":parts,"turn":turn,"limits":limits_schema(),
            "waypoints":{"type":"array","minItems":1,"maxItems":16,"items":waypoint,
                "description":"Ordered poses totalling at most 240 travel frames for this payload."}
        },
        "anyOf":[
            {"required":["limits"]},
            {"properties":{"waypoints":{"items":{"required":["frames"]}}}}
        ],
        "allOf":[
            {
                "if":{"properties":{"waypoints":{"contains":{"properties":{"offset":{"not":{"const":[0,0,0]}}}}}}},
                "then":{"properties":{"limits":{"required":["speed","acceleration"]}}}
            },
            {
                "if":{"properties":{"waypoints":{"contains":{"required":["angle"],"properties":{"angle":{"not":{"const":0}}}}}}},
                "then":{"properties":{"limits":{"required":["angularSpeed","angularAcceleration"]}}}
            }
        ],
        "if":{"required":["turn"]},
        "then":{"properties":{"waypoints":{"items":{"required":["angle"]}}}},
        "else":{"properties":{"waypoints":{"items":{"not":{"required":["angle"]}}}}}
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
        "Minimize completion time for two to four payloads on fixed paths with translations and optional turns. Add limits to calculate travel times with smooth acceleration and braking. Read planned peaks in schedule.payloads[].profile.legs. GLB playback interpolates frame samples. Insert whole-frame waits to avoid collisions using conservative swept boxes for up to 32,768 part pairs. Read schedule for timing and compare baseline (simultaneous starts, may collide) with motion (scheduled). Pass motion as plan to simulate_motion or animate for mesh checks.",
        json!({"request":request_schema(),"groups":motion_groups_schema()}),
        &["request"]);
    descriptor["inputSchema"]["examples"] = json!([{"request":{
        "payloads":[
            {"id":"Red","parts":["Red *"],"waypoints":[{"offset":[0.6,0,0],"frames":12}]},
            {"id":"Blue","parts":["Blue *"],"waypoints":[{"offset":[0,0,0.6],"frames":12}]}
        ],
        "clearance":0.008,"fps":12,"probe":0.05
    }},{"request":{
        "payloads":[
            {"id":"Red","parts":["Red *"],"turn":{"axis":[0,1,0],"pivot":[-0.15,0,0]},
                "waypoints":[{"offset":[0,0.03,0],"angle":-360,"frames":24}]},
            {"id":"Blue","parts":["Blue *"],"turn":{"axis":[0,1,0],"pivot":[0,0,-0.15]},
                "waypoints":[{"offset":[0,0.03,0],"angle":360,"frames":24}]}
        ],
        "clearance":0.008,"fps":12,"probe":0.05
    }},{"request":{
        "payloads":[
            {"id":"Red","parts":["Red *"],"turn":{"axis":[0,1,0],"pivot":[-0.3,0,0]},
                "limits":{"speed":0.6,"acceleration":0.9,"angularSpeed":180,"angularAcceleration":300},
                "waypoints":[{"offset":[0.6,0,0],"angle":-180}]},
            {"id":"Blue","parts":["Blue *"],"limits":{"speed":0.6,"acceleration":0.9},
                "waypoints":[{"offset":[0,0,0.6],"frames":12}]}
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
