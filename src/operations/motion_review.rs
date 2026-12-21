//! Sample clearance on a copy of the session, including between baked frames.
use super::{plans::snapshot, tool, Fault, Session};
use crate::{
    motion::review,
    protocol::{motion_groups_schema, motion_schema},
};
use serde_json::{json, Value};

pub(super) fn literal_plan_schema() -> Value {
    // Start from the animation vocabulary, but accept only literal motion.
    let mut plan = motion_schema();
    let fields = plan["properties"].as_object_mut().unwrap();
    fields.retain(|name, _| {
        matches!(
            name.as_str(),
            "name" | "duration" | "fps" | "joints" | "checks"
        )
    });
    fields["duration"] =
        json!({"type":"number","minimum":0.001,"maximum":120,"description":"Seconds."});
    fields["fps"] = json!({"type":"integer","minimum":1,"maximum":120});
    let joint = &mut fields["joints"]["items"];
    joint["required"] = json!(["id", "kind", "axis"]);
    joint["additionalProperties"] = json!(false);
    joint["if"] = json!({"properties":{"kind":{"const":"hinge"}}});
    joint["then"] = json!({"required":["pivot"]});
    joint["anyOf"] = json!([{"required":["keys"]},{"required":["drive"]}]);
    let props = joint["properties"].as_object_mut().unwrap();
    props.remove("end");
    props.remove("to");
    props["kind"] = json!({"enum":["hinge","slider"]});
    let pair = json!({"type":"array","minItems":2,"maxItems":2,"items":{"type":"number"}});
    props["keys"]["items"] = pair;
    for key in ["pivot", "axis"] {
        props[key]["minItems"] = json!(3);
        props[key]["maxItems"] = json!(3);
        props[key]["items"] = json!({"type":"number"});
    }
    props["pivot"]["description"] = json!("Rest world point in metres, required for hinges.");
    props["keys"]["description"] = json!("Increasing [seconds, degrees for hinges or metres for sliders] pairs. Omit for driven joints.");
    plan
}

pub(super) fn clearance_plan_schema() -> Value {
    let mut plan = literal_plan_schema();
    plan["required"] = json!(["name", "duration", "fps", "joints", "checks"]);
    let selectors = json!({"type":"array","minItems":1,"items":{"type":"string"}});
    let checks = &mut plan["properties"]["checks"];
    checks["description"] = json!("Include at least one clearance check between disjoint selections. Only clearance checks produce tracks. Use simulate_motion for other checks.");
    checks["minItems"] = json!(1);
    checks["contains"] = json!({"type":"object","required":["kind","a","b","min"],"additionalProperties":false,
    "properties":{
        "kind":{"const":"clearance"},"a":selectors,"b":selectors,
        "min":{"type":"number","minimum":0,"description":"Required gap in metres. Contact always fails."},
        "probe":{"type":"number","minimum":0,"description":"Search radius in metres, at least min. Defaults to min."}
    }});
    plan
}

pub(super) fn descriptors() -> Vec<Value> {
    let mut descriptor = tool("review_motion",
        "Trace clearance over time on Packed triangles. Increase substeps to inspect gaps between frames. Pass a literal hinge or slider plan with clearance checks, such as motion from plan_motion_path. Read report.clearancePass and tracks by checkIndex. Each track gives the closest pair and points in metres per sample, or null beyond probe. Violation indices are zero-based offsets into times in seconds. Contacts can fall between samples.",
        json!({
            "plan":clearance_plan_schema(),
            "groups":motion_groups_schema(),
            "substeps":{"type":"integer","minimum":1,"maximum":16,"default":1,
                "description":"Subdivide each interval between frames and joint keys using baked interpolation."}
        }), &["plan"]);
    descriptor["inputSchema"]["examples"] = json!([{
        "substeps":2,
        "plan":{"name":"Transfer","duration":1,"fps":1,
            "joints":[{"id":"slide","kind":"slider","parts":["carriage"],"axis":[1,0,0],"keys":[[0,0],[1,0.4]]}],
            "checks":[{"kind":"clearance","a":["carriage"],"b":["stop"],"min":0.002,"probe":0.05}]}
    }]);
    vec![descriptor]
}

pub(super) fn run(s: &Session, _: &str, mut args: Value) -> Result<Value, Fault> {
    let source = snapshot(s, args.get_mut("groups").map(Value::take))?;
    let substeps = args
        .get_mut("substeps")
        .map(|v| serde_json::from_value(v.take()))
        .transpose()?
        .unwrap_or(1);
    let mut output = json!({});
    output["report"] = review::native(&source, &args["plan"], substeps)?;
    Ok(output)
}
