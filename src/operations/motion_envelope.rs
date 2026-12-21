//! Return reusable keep-out geometry without adding it to the live assembly.
use super::{motion_review::literal_plan_schema, plans::snapshot, tool, Fault, Session};
use crate::{motion::envelope, protocol::motion_groups_schema};
use serde::Deserialize;
use serde_json::{json, Value};

pub(super) fn descriptors() -> Vec<Value> {
    let mut descriptor = tool(
        "motion_envelope",
        "Return a conservative swept volume as an editable keep-out scene, with cell and margin in metres. Reserve space for moving parts using their rest bounding boxes throughout the interpolated hinge and slider motion. Read grid bounds in metres and occupied volume in cubic metres in report. Use simulate_motion for plan checks. This layout estimate cannot certify machine safety.",
        json!({
            "plan":literal_plan_schema(),
            "cell":{"type":"number","exclusiveMinimum":0,"maximum":1e9,
                "description":"Grid cell edge length in metres. Increase it if the sweep exceeds its budget."},
            "margin":{"type":"number","minimum":0,"maximum":1e9,"default":0,
                "description":"Additional clearance in metres around the moving boxes."},
            "parts":{"type":"array","minItems":1,"maxItems":1024,
                "items":{"type":"string","minLength":1},
                "description":"Select joint-owned parts by name, prefix*, @group or role:ROLE. Defaults to all joint-owned parts."},
            "groups":motion_groups_schema()
        }),
        &["plan", "cell"],
    );
    descriptor["inputSchema"]["examples"] = json!([{
        "cell":0.01,"margin":0.005,"parts":["carriage"],
        "plan":{"name":"Travel","duration":1,"fps":12,
            "joints":[{"id":"slide","kind":"slider","parts":["carriage"],"axis":[1,0,0],
                "keys":[[0,0],[1,0.4]]}]}
    }]);
    vec![descriptor]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    plan: Value,
    cell: f64,
    #[serde(default)]
    margin: f64,
    parts: Option<Vec<String>>,
    groups: Option<Value>,
}

pub(super) fn run(s: &Session, _: &str, args: Value) -> Result<Value, Fault> {
    let req: Request = serde_json::from_value(args)?;
    let source = snapshot(s, req.groups)?;
    let out = envelope::native(&source, req.plan, req.cell, req.margin, req.parts)?;
    let mut result = json!({});
    result["scene"] = out.scene;
    result["report"] = out.report;
    Ok(result)
}
