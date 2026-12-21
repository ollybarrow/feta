//! Plan from the live scene. Baking and sampled checks stay with animate.
use super::{tool, Fault, Session};
use crate::{motion::route, project::Snapshot, protocol::motion_groups_schema};
use serde_json::{json, Value};

fn turn_schema(xyz: &Value) -> Value {
    let mut axis = xyz.clone();
    axis["not"] = json!({"const":[0,0,0]});
    axis["description"] =
        json!("Nonzero XYZ direction for right-handed turns. Feta normalizes it.");
    let mut pivot = xyz.clone();
    pivot["description"] =
        json!("World XYZ point in metres at rest. The pivot moves with the assembly.");
    json!({
        "type":"object","additionalProperties":false,"required":["axis","pivot","angles"],
        "description":"Allow turns in place between translations. The assembly starts at zero degrees.",
        "properties":{
            "axis":axis,"pivot":pivot,
            "angles":{"type":"array","minItems":1,"maxItems":8,"uniqueItems":true,
                "items":{"type":"number","minimum":-180,"maximum":180,"not":{"const":0}},
                "description":"Extra orientations for translation in degrees from rest. Zero is always allowed."},
            "atWaypoints":{"type":"array","minItems":1,"maxItems":16,
                "items":{"type":"number","minimum":-180,"maximum":180},
                "description":"One required orientation per waypoint, either zero or an entry in angles. Omit for zero at every waypoint."}
        }
    })
}

pub(super) fn descriptors() -> Vec<Value> {
    let xyz = json!({"type":"array","minItems":3,"maxItems":3,"items":{"type":"number","minimum":-1e9,"maximum":1e9}});
    let selectors = json!({"type":"array","minItems":1,"maxItems":1024,"items":{"type":"string","minLength":1}});
    let mut parts = selectors.clone();
    parts["description"] =
        json!("Move these parts together. Use names, prefix*, @group or role:ROLE.");
    let mut obstacles = selectors;
    obstacles["description"] =
        json!("Stationary selectors to avoid. Omit to include every other part.");
    let request = json!({
        "type":"object","additionalProperties":false,"required":["parts","waypoints","clearance"],
        "properties":{
            "parts":parts,"obstacles":obstacles,
            "waypoints":{"type":"array","minItems":1,"maxItems":16,"items":xyz,
                "description":"Ordered XYZ offsets in metres from the rest pose. Start at an implicit zero. Repeat an offset only to change orientation."},
            "bounds":{"type":"array","minItems":2,"maxItems":2,"items":xyz,
                "description":"Allowed offsets in metres as [minimum XYZ, maximum XYZ]. Include the origin and every waypoint."},
            "turn":turn_schema(&xyz),
            "clearance":{"type":"number","minimum":0,"maximum":1e9,"description":"Required gap to obstacles in metres."},
            "duration":{"type":"number","minimum":0.001,"maximum":120,"default":3,"description":"Clip length in seconds."},
            "fps":{"type":"integer","minimum":1,"maximum":120,"default":24}
        }
    });
    let mut plan = tool("plan_motion_path",
        "Plan a translation path around obstacles in the current scene. Use request.turn for in-place rotation through narrow gaps. Feta sweeps conservative boxes for up to 32,768 moving and obstacle pairs. Returns the route and editable motion. Pass motion as plan to simulate_motion or animate for sampled mesh checks.",
        json!({"request":request,"groups":motion_groups_schema()}),
        &["request"]);
    plan["inputSchema"]["examples"] = json!([{"request":{
        "parts":["carriage"],"waypoints":[[0.4,0,0]],"clearance":0.002,
        "bounds":[[0,0,0],[0.4,0.2,0]]
    }},{"request":{
        "parts":["carriage"],"waypoints":[[0.4,0,0]],"clearance":0.002,
        "bounds":[[0,0,0],[0.4,0,0]],
        "turn":{"axis":[0,1,0],"pivot":[0,0,0],"angles":[90],"atWaypoints":[0]}
    }}]);
    vec![plan]
}

pub(super) fn run(s: &Session, _: &str, mut args: Value) -> Result<Value, Fault> {
    let groups = match args.get_mut("groups") {
        Some(value) => {
            if value
                .as_object()
                .is_none_or(|g| g.values().any(|v| !v.is_object()))
            {
                return Err("expected an object for each group".into());
            }
            serde_json::from_value(value.take())?
        }
        None => Default::default(),
    };
    let source = Snapshot {
        scene: s.scene(),
        groups,
    };
    let result = route::native(&source, &args["request"])?;
    Ok(json!({"motion":result.motion,"route":result.report}))
}
