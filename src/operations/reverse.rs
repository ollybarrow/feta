use super::Fault;
use crate::{reverse, session::Session};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Deserialize;
use serde_json::{json, Map, Value};

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Request {
    glb_base64: String,
    #[serde(default)]
    split: bool,
    tolerance_mm: Option<f64>,
}
pub(super) fn run(s: &Session, fields: Map<String, Value>) -> Result<Value, Fault> {
    let req: Request = serde_json::from_value(Value::Object(fields))?;
    let bytes = STANDARD
        .decode(req.glb_base64)
        .map_err(|_| "glbBase64 expects a base64-encoded GLB")?;
    let out = reverse::reconstruct_glb(
        &bytes,
        req.tolerance_mm.unwrap_or(reverse::DEFAULT_MM),
        req.split,
    )?;
    Ok(
        json!({"revision":s.revision,"scene":out.snapshot.scene,"groups":out.snapshot.groups,
        "report":out.report,"plan":out.parameters}),
    )
}
