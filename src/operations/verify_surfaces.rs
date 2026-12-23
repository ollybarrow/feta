//! Verify a set of independently registered samples against a single export.
//! Keep each nearest-triangle query scoped to its requested part.
use super::{
    delivery,
    surface_error::{self, Check, MAX_POINTS},
    tool, Fault, Session,
};
use crate::inspect::import;
use serde_json::{json, Value};
use std::{collections::HashSet, fs::File, io::Read, path::Path};

const MAX_GROUPS: usize = 32;

pub(super) fn descriptors() -> Vec<Value> {
    let mut fields = surface_error::descriptors()[0]["inputSchema"]["properties"].clone();
    let props = fields.as_object_mut().unwrap();
    props.remove("ifRevision");
    props.remove("includeSamples");
    let glb = props.remove("glbBase64").unwrap();
    let mut d = tool(
        "verify_surfaces",
        "Verify assembly surfaces against registered world XYZ points. Up to 32 distinct named parts and 16384 points total. Returns measure_surface_error reports in request order. Pass requires every point within its part tolerance on both native and decoded Packed geometry, or only on the supplied GLB. Does not check unsampled areas.",
        json!({
            "checks":{"type":"array","minItems":1,"maxItems":MAX_GROUPS,
              "items":{"type":"object","properties":fields,"additionalProperties":false,
                       "required":["name","points","tolerance"]}},
            "glbBase64":glb
        }), &["checks"]);
    d["inputSchema"]["examples"] = json!([{"checks":[
        {"name":"bar","unit":"mm","points":[[0,50,0],[240,50,15]],"tolerance":0.1},
        {"name":"cap","unit":"mm","points":[[600,0,0]],"tolerance":0.2}
    ]}]);
    vec![d]
}

pub(super) fn run(s: &Session, _: &str, mut args: Value) -> Result<Value, Fault> {
    let checks = parse_checks(args["checks"].take())?;
    measure(s, &args, &checks)
}

pub(super) fn parse_checks(raw: Value) -> Result<Vec<Check>, Fault> {
    let groups = raw.as_array().ok_or("expected an array of checks")?;
    if !groups.iter().all(Value::is_object) {
        return Err("each surface check must be an object".into());
    }
    let mut checks: Vec<Check> = serde_json::from_value(raw)?;
    if !(1..=MAX_GROUPS).contains(&checks.len()) {
        return Err("supply 1 to 32 named surface checks".into());
    }
    let points = checks.iter().map(|c| c.points.len()).sum::<usize>();
    if points > MAX_POINTS {
        return Err("supply at most 16384 reference points in total".into());
    }
    let mut seen = HashSet::new();
    for check in &mut checks {
        check.normalize()?;
        if !seen.insert(&check.name) {
            return Err(format!("duplicate surface check for {:?}", check.name).into());
        }
    }

    Ok(checks)
}

fn measure(s: &Session, args: &Value, checks: &[Check]) -> Result<Value, Fault> {
    let live = args.get("glbBase64").is_none().then(|| s.meshes());
    let glb = import::glb(&delivery::model(s, args, false)?)?;
    report(live.as_deref(), &glb.meshes, checks)
}

pub(super) fn report(
    live: Option<&[&crate::model::Mesh]>,
    packed: &[crate::model::Mesh],
    checks: &[Check],
) -> Result<Value, Fault> {
    let points = checks.iter().map(|c| c.points.len()).sum::<usize>();
    let reports = checks
        .iter()
        .map(|c| c.compare(live, packed, false))
        .collect::<Result<Vec<_>, _>>()?;
    let failed = reports.iter().filter(|r| r["pass"] == false).count();
    Ok(
        json!({"pass":failed==0,"pointCount":points,"partCount":reports.len(),
        "failedParts":failed,"parts":reports}),
    )
}

/// Always measure the scene being displayed, never accept a precomputed report.
pub(super) fn for_viewer(
    s: &Session,
    before: Option<&Session>,
    path: &Path,
) -> Result<(Value, Option<Value>), Fault> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(super::MAX_SCENE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > super::MAX_SCENE_BYTES {
        return Err("checks exceed 8 MiB".into());
    }
    let mut args = crate::protocol::parse_unique(&bytes)?;
    if !args
        .as_object()
        .is_some_and(|o| o.len() == 1 && o.contains_key("checks"))
    {
        return Err("expected a JSON object containing only checks".into());
    }
    let checks = parse_checks(args["checks"].take())?;
    let current = measure(s, &args, &checks)?;
    let previous = before.map(|old| measure(old, &args, &checks)).transpose()?;
    Ok((current, previous))
}
