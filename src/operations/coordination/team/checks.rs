use super::{json, Fault, Request, Role, Session, Value};
use crate::operations;

fn envelope(s: &Session, limit: Option<[f64; 3]>) -> Result<Value, Fault> {
    let stats = s.inspect(None)?;
    let parts = stats["meshes"]
        .as_array()
        .ok_or("mesh statistics unavailable")?;
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for p in parts {
        for i in 0..3 {
            min[i] = min[i].min(p["min"][i].as_f64().ok_or("missing mesh bound")?);
            max[i] = max[i].max(p["max"][i].as_f64().ok_or("missing mesh bound")?);
        }
    }
    let size = [0, 1, 2].map(|i| (max[i] - min[i]) * 1000.);
    let margins = limit.map(|allowed| [0, 1, 2].map(|i| allowed[i] - size[i]));
    // Account for the precision of mesh coordinates stored as f32.
    let pass = margins.map(|m| m.iter().all(|x| *x >= -0.0001));
    Ok(json!({"sizeMm":size,"marginsMm":margins,"maxSizeMm":limit,"pass":pass}))
}

pub(super) fn check(s: &Session, r: &Request, role: &Role) -> Result<Value, Fault> {
    let mut local = Session::default();
    let mut evidence = match role.discipline {
        "industrial" => envelope(s, r.max_size_mm)?,
        "electrical" => match &r.wire {
            Some(wire) => operations::run(&mut local, role.tool, wire.clone())?,
            None => json!({"missing":"wire"}),
        },
        _ => {
            local.load(s.scene())?;
            local.revision = s.revision;
            if role.discipline == "mechanical" {
                let mut contacts = operations::run(
                    &mut local,
                    role.tool,
                    json!({"clearance":r.clearance_mm.unwrap_or(0.)/1000.,"limit":16}),
                )?;
                contacts["pass"] =
                    json!(contacts["count"] == 0 && contacts["surfaceOnly"] == json!([]));
                contacts
            } else {
                operations::run(
                    &mut local,
                    role.tool,
                    json!({"wallMm":r.wall_mm.unwrap_or(0.8),"overhangDeg":r.overhang_deg.unwrap_or(45.)}),
                )?
            }
        }
    };
    evidence.as_object_mut().unwrap().remove("revision");
    let status = match evidence["pass"].as_bool() {
        Some(true) => "pass",
        Some(false) => "revise",
        None => "missing_input",
    };
    Ok(json!({"discipline":role.discipline,"tool":role.tool,"status":status,"evidence":evidence}))
}
