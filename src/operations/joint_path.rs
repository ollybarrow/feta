//! Plan a detour through joint space on the current scene without mutating it.
use super::{motion_review::clearance_plan_schema, plans::snapshot, tool, Fault, Session};
use crate::{motion::joint_path, protocol::motion_groups_schema};
use serde_json::{json, Value};

pub(super) fn descriptors() -> Vec<Value> {
    let mut plan = clearance_plan_schema();
    plan["properties"]["checks"]["description"] = json!("Add at least one clearance check between disjoint selections. Only declared pairs constrain the route. The finished plan must pass all checks.");
    let mut descriptor = tool(
        "plan_joint_path",
        "Route an articulated arm around obstacles using bounded hinge and slider controls. Keep the joint poses at all control key times and generate coordinated moves between them. Inspect report.pass and report.status. Failure returns motion=null. On success pass motion as plan to animate with the same groups and revision. Surface checks do not guarantee machine safety.",
        json!({
            "plan":plan,
            "controls":{"type":"array","minItems":1,"maxItems":12,"uniqueItems":true,
                "items":{"type":"string","minLength":1},
                "description":"IDs of directly keyed joints with explicit limits and nonzero travel ranges. Other joints must be constant or driven. Use degrees for hinges and metres for sliders."},
            "ease":{"type":"string","enum":["linear","smooth"],"default":"linear","description":"Use one timing curve for all controls on each edge. Smooth eases into each key."},
            "iterations":{"type":"integer","minimum":1,"maximum":4096,"default":512,
                "description":"Maximum search iterations per leg between required poses."},
            "substeps":{"type":"integer","minimum":1,"maximum":16,"default":4,
                "description":"Number of subdivisions per baked interval for the final clearance check."},
            "groups":motion_groups_schema()
        }),
        &["plan", "controls"],
    );
    descriptor["inputSchema"]["examples"] = json!([{
        "controls":["feed","lift"],
        "plan":{"name":"Clear the stop","duration":2,"fps":12,
            "joints":[
                {"id":"feed","kind":"slider","axis":[1,0,0],"limits":[0,0.36],"keys":[[0,0],[2,0.36]]},
                {"id":"lift","kind":"slider","parent":"feed","axis":[0,1,0],"parts":["carriage"],
                 "limits":[0,0.18],"keys":[[0,0],[2,0]]}
            ],
            "checks":[{"kind":"clearance","a":["carriage"],"b":["stop"],"min":0.005,"probe":0.05}]
        }
    }]);
    vec![descriptor]
}

pub(super) fn run(s: &Session, _: &str, mut args: Value) -> Result<Value, Fault> {
    let fields = args
        .as_object_mut()
        .ok_or("expected plan_joint_path arguments")?;
    let source = snapshot(s, fields.remove("groups"))?;
    let route = joint_path::native(&source, args)?;
    let mut result = json!({});
    result["report"] = route.report;
    result["motion"] = route.motion.unwrap_or(Value::Null);
    Ok(result)
}
