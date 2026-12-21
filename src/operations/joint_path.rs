//! Plan a detour through joint space on the current scene without mutating it.
use super::{motion_review::clearance_plan_schema, plans::snapshot, tool, Fault, Session};
use crate::{motion::joint_path, protocol::motion_groups_schema};
use serde_json::{json, Value};

fn goals_schema() -> Value {
    json!({
        "type":"object","additionalProperties":false,
        "description":"Solve the tool pose at each timed goal, then route freely between goals. Control keys serve only as guesses. Inspect report.goals for errors and any adjusted stop times.",
        "required":["part","point","targets"],
        "dependentRequired":{"angleTolerance":["orientations"]},
        "properties":{
            "part":{"type":"string","minLength":1,"description":"Exact name of the moving part."},
            "point":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"number"},
                "description":"Point attached to the part, in rest world XYZ metres."},
            "targets":{"type":"array","minItems":2,"maxItems":256,
                "items":{"type":"array","minItems":4,"maxItems":4,"items":{"type":"number"}},
                "description":"Increasing [seconds,x,y,z] rows in world metres from time zero to plan duration."},
            "orientations":{"type":"array","minItems":2,"maxItems":256,
                "items":{"type":"array","minItems":4,"maxItems":4,"items":{"type":"number"},"not":{"const":[0,0,0,0]}},
                "description":"One nonzero [x,y,z,w] quaternion per target giving the part's world rotation from rest."},
            "tolerance":{"type":"number","exclusiveMinimum":0,"maximum":1e9,"default":0.001,
                "description":"Maximum position error in metres at each goal."},
            "angleTolerance":{"type":"number","exclusiveMinimum":0,"maximum":180,"default":0.5,
                "description":"Maximum orientation error in degrees at each goal. Requires orientations."}
        }
    })
}

fn timing_schema() -> Value {
    json!({
        "type":"object","additionalProperties":false,"required":["limits"],
        "description":"Synchronize cubic moves from rest to rest. Inspect report.timing for planned peaks and limiting joints. GLB playback interpolates samples.",
        "properties":{
            "mode":{"type":"string","enum":["fixed","stretch"],"default":"fixed",
                "description":"Fixed preserves stop times or returns timing_failed. Stretch adds whole frames to short legs, shifting later stops and preserving holds. Read scheduledTime on report.stops."},
            "limits":{"type":"object","minProperties":1,"maxProperties":120,
                "description":"Key by joint ID. Include every control and optionally its driven followers.",
                "additionalProperties":{
                    "type":"object","additionalProperties":false,"required":["speed","acceleration"],
                    "properties":{
                        "speed":{"type":"number","exclusiveMinimum":0,
                            "description":"Maximum speed in degrees/s for a hinge or m/s for a slider."},
                        "acceleration":{"type":"number","exclusiveMinimum":0,
                            "description":"Maximum acceleration and braking in degrees/s² for a hinge or m/s² for a slider."}
                    }
                }
            }
        }
    })
}

pub(super) fn descriptors() -> Vec<Value> {
    let mut plan = clearance_plan_schema();
    plan["properties"]["checks"]["description"] = json!("Add at least one clearance check between disjoint selections. Only declared pairs constrain the route. The finished plan must pass all checks.");
    let mut descriptor = tool(
        "plan_joint_path",
        "Route an articulated arm around obstacles with optional joint speed and acceleration limits. By default keep poses at all control key times. Supply goals to route between timed world positions and optional orientations instead. Set timing to check or stretch stop times. Inspect report.pass and report.status. Failure returns motion=null. On success pass motion as plan to animate with the same groups and revision. Surface checks do not guarantee machine safety.",
        json!({
            "plan":plan,
            "goals":goals_schema(),
            "timing":timing_schema(),
            "controls":{"type":"array","minItems":1,"maxItems":12,"uniqueItems":true,
                "items":{"type":"string","minLength":1},
                "description":"IDs of directly keyed joints with explicit limits and nonzero travel ranges. Other joints must be constant or driven. Use degrees for hinges and metres for sliders."},
            "ease":{"type":"string","enum":["linear","smooth"],"description":"Use one curve for all controls per edge. Defaults to linear. With timing, omit ease or choose smooth."},
            "iterations":{"type":"integer","minimum":1,"maximum":4096,"default":512,
                "description":"Maximum search iterations per leg between required poses."},
            "substeps":{"type":"integer","minimum":1,"maximum":16,"default":4,
                "description":"Number of subdivisions per baked interval for the final clearance check."},
            "groups":motion_groups_schema()
        }),
        &["plan", "controls"],
    );
    let joint_example = json!({
        "controls":["feed","lift"],
        "plan":{"name":"Clear the stop","duration":2,"fps":12,
            "joints":[
                {"id":"feed","kind":"slider","axis":[1,0,0],"limits":[0,0.36],"keys":[[0,0],[2,0.36]]},
                {"id":"lift","kind":"slider","parent":"feed","axis":[0,1,0],"parts":["carriage"],
                 "limits":[0,0.18],"keys":[[0,0],[2,0]]}
            ],
            "checks":[{"kind":"clearance","a":["carriage"],"b":["stop"],"min":0.005,"probe":0.05}]
        }
    });
    let mut world_example = joint_example.clone();
    world_example["plan"]["joints"][0]["keys"] = json!([[0, 0]]);
    world_example["plan"]["joints"][1]["keys"] = json!([[0, 0]]);
    world_example["goals"] = json!({
        "part":"carriage","point":[0,0,0],"targets":[[0,0,0,0],[2,0.36,0,0]]
    });
    let mut timed = world_example.clone();
    timed["timing"] = json!({"mode":"stretch","limits":{
        "feed":{"speed":0.18,"acceleration":0.5},
        "lift":{"speed":0.15,"acceleration":0.7}
    }});
    let schema = &mut descriptor["inputSchema"];
    schema["if"] = json!({"required":["timing"]});
    schema["then"] = json!({"properties":{"ease":{"const":"smooth","default":"smooth"}}});
    schema["else"] = json!({"properties":{"ease":{"default":"linear"}}});
    schema["examples"] = json!([joint_example, world_example, timed]);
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
