//! Solve a tool path against the current assembly without editing the session.
use super::{motion_review::literal_plan_schema, plans::snapshot, tool, Fault, Session};
use crate::{motion::ik, protocol::motion_groups_schema};
use serde_json::{json, Value};

pub(super) fn descriptors() -> Vec<Value> {
    let mut descriptor = tool(
        "solve_motion",
        "Use inverse kinematics to follow timed world positions and optional tool orientations. Solve bounded hinge and slider keys in a literal motion plan. Check report.pass, report.maxError in metres and, for poses, report.maxAngleError in degrees. A target miss returns motion=null. On success pass motion as plan to simulate_motion or animate at the same revision. Plan checks are preserved and run separately.",
        json!({
            "plan":literal_plan_schema(),
            "part":{"type":"string","minLength":1,"description":"Exact name of the moving part."},
            "point":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"number"},
                "description":"Point attached to the part, in rest world XYZ metres."},
            "controls":{"type":"array","minItems":1,"maxItems":16,"uniqueItems":true,
                "items":{"type":"string","minLength":1},
                "description":"IDs of keyed joints the solver may adjust. Each needs limits in degrees for hinges or metres for sliders. Exclude driven joints."},
            "targets":{"type":"array","minItems":2,"maxItems":1024,
                "items":{"type":"array","minItems":4,"maxItems":4,"items":{"type":"number"}},
                "description":"Increasing [seconds,x,y,z] rows in world metres. Start at zero seconds and end at the plan duration."},
            "orientations":{"type":"array","minItems":2,"maxItems":1024,
                "items":{"type":"array","minItems":4,"maxItems":4,"items":{"type":"number"},"not":{"const":[0,0,0,0]}},
                "description":"One nonzero [x,y,z,w] quaternion per target giving the part's world rotation from rest. Feta normalizes each and follows the shortest arc using ease. Add intermediate targets to choose the turn direction at 180 degrees or specify longer turns."},
            "angleTolerance":{"type":"number","exclusiveMinimum":0,"maximum":180,"default":0.5,
                "description":"Maximum sampled orientation error in degrees. Use only with orientations."},
            "refine":{"type":"boolean","default":false,"description":"Check three intermediate poses per interval and insert additional keys where needed, up to six refinement rounds."},
            "ease":{"type":"string","enum":["linear","smooth"],"default":"linear",
                "description":"Interpolate the target between consecutive rows."},
            "tolerance":{"type":"number","exclusiveMinimum":0,"maximum":1e9,"default":0.001,
                "description":"Maximum allowed position error in metres at each sample."},
            "groups":motion_groups_schema()
        }),
        &["plan", "part", "point", "controls", "targets"],
    );
    descriptor["inputSchema"]["dependentRequired"] = json!({"angleTolerance":["orientations"]});
    descriptor["inputSchema"]["examples"] = json!([{
        "part":"carriage","point":[0,0,0],"controls":["feed","lift"],
        "targets":[[0,0,0,0],[0.5,0.08,0.06,0],[1,0.16,0,0]],
        "plan":{"name":"Gantry","duration":1,"fps":8,"joints":[
            {"id":"feed","kind":"slider","axis":[1,0,0],"limits":[0,0.2],"keys":[[0,0]]},
            {"id":"lift","kind":"slider","axis":[0,1,0],"parent":"feed",
             "parts":["carriage"],"limits":[0,0.1],"keys":[[0,0]]}
        ]}
    },{
        "part":"carriage","point":[0,0,0],"controls":["feed","wrist"],
        "targets":[[0,0,0,0],[1,0.1,0,0]],
        "orientations":[[0,0,0,1],[0,0,1,1]],"angleTolerance":0.1,"refine":true,
        "plan":{"name":"Quarter turn","duration":1,"fps":8,"joints":[
            {"id":"feed","kind":"slider","axis":[1,0,0],"limits":[0,0.2],"keys":[[0,0]]},
            {"id":"wrist","kind":"hinge","axis":[0,0,1],"pivot":[0,0,0],"parent":"feed",
             "parts":["carriage"],"limits":[-100,100],"keys":[[0,0]]}
        ]}
    }]);
    vec![descriptor]
}

pub(super) fn run(s: &Session, _: &str, mut args: Value) -> Result<Value, Fault> {
    let fields = args
        .as_object_mut()
        .ok_or("expected solve_motion arguments")?;
    let source = snapshot(s, fields.remove("groups"))?;
    let solution = ik::native(&source, args)?;
    let mut result = json!({});
    result["report"] = solution.report;
    result["motion"] = solution.motion.unwrap_or(Value::Null);
    Ok(result)
}
