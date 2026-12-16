use super::{operations, tool, worker, Fault, Session};
use serde::Deserialize;
use serde_json::{json, Value};
use std::thread;

pub(super) fn descriptor() -> Value {
    let mut result = tool("run_engineering_team",
        "Review a scene with mechanical, electrical, industrial design and manufacturing specialists. Include wire and maxSizeMm for a complete review. Optional worker backend sends the brief, mesh statistics and checks to four configured workers.",
        json!({
            "scene":{"type":"object","description":"Explicit Feta scene in metres, Y up. Defaults to the current scene."},
            "brief":{"type":"string","minLength":1,"maxLength":2048,"description":"Design intent given to the team. Numerical criteria remain explicit."},
            "backend":{"type":"string","enum":["builtin","worker"],"default":"builtin"},
            "clearanceMm":{"type":"number","minimum":0,"maximum":1e6,"default":0,"description":"Part gaps must be strictly greater than this distance, including at zero."},
            "wallMm":{"type":"number","exclusiveMinimum":0,"default":0.8},
            "overhangDeg":{"type":"number","minimum":0,"maximum":90,"default":45},
            "maxSizeMm":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"number","exclusiveMinimum":0},"description":"XYZ outer envelope."},
            "wire":{"type":"object","description":"Copper feed and return per electrical_wire_drop.",
                "required":["awg","one_way_mm","current_a","temperature_c","max_drop_mv"],
                "additionalProperties":false,"properties":{
                "awg":{"type":"integer","minimum":0,"maximum":40},
                "one_way_mm":{"type":"number","minimum":0.001,"maximum":1e6},
                "current_a":{"type":"number","minimum":1e-9,"maximum":100},
                "temperature_c":{"type":"number","minimum":-100,"maximum":250},
                "max_drop_mv":{"type":"number","minimum":0.001,"maximum":60000}}}
        }), &[]);
    result["inputSchema"]["examples"] = json!([{
        "brief":"Review the display and controller on a common print bed.",
        "scene":{"name":"Display kit","version":1,"parts":[
            {"name":"housing","shape":{"type":"box","size":[0.06,0.012,0.04],"center":[0,0.006,0]}},
            {"name":"controller","shape":{"type":"box","size":[0.02,0.01,0.03],"center":[0.046,0.005,0]}}
        ]},
        "clearanceMm":2,"maxSizeMm":[90,15,44],
        "wire":{"awg":20,"current_a":1.5,"max_drop_mv":200,"one_way_mm":1500,"temperature_c":40}
    }]);
    result
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    brief: Option<String>,
    backend: Option<String>,
    clearance_mm: Option<f64>,
    wall_mm: Option<f64>,
    overhang_deg: Option<f64>,
    max_size_mm: Option<[f64; 3]>,
    wire: Option<Value>,
}

struct Role {
    discipline: &'static str,
    specialist: &'static str,
    tool: &'static str,
    action: &'static str,
}
const ROLES: [Role;4] = [
    Role{discipline:"mechanical",specialist:"assembly",tool:"detect_interference",action:"Separate contacting parts or review intentional mates and surface-only geometry."},
    Role{discipline:"electrical",specialist:"review",tool:"electrical_wire_drop",action:"Check the wire size, current, one-way route and drop budget. Verify thermal and contact limits separately."},
    Role{discipline:"industrial",specialist:"geometry",tool:"inspect",action:"Review the measured XYZ envelope against the permitted installation volume."},
    Role{discipline:"manufacturing",specialist:"manufacturing",tool:"manufacture",action:"Review wall, topology and overhang findings before fabrication."},
];

// All four jobs see immutable inputs. Operation names come exclusively from
// ROLES. Run the native checks before contacting any external worker.
fn parallel<F>(f: F) -> Result<Vec<Value>, Fault>
where
    F: Fn(&Role) -> Result<Value, Fault> + Sync,
{
    thread::scope(|scope| {
        let mut jobs = Vec::new();
        for role in &ROLES {
            let f = &f;
            jobs.push(
                thread::Builder::new()
                    .name(format!("feta-{}", role.discipline))
                    .stack_size(8 << 20)
                    .spawn_scoped(scope, move || f(role))?,
            );
        }
        let joined: Vec<_> = jobs.into_iter().map(|job| job.join()).collect();
        joined
            .into_iter()
            .map(|reply| {
                reply.map_err(|_| Fault::from("engineering specialist stopped unexpectedly"))?
            })
            .collect()
    })
}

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

fn check(s: &Session, r: &Request, role: &Role) -> Result<Value, Fault> {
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

pub(super) fn run(s: &Session, mut args: Value) -> Result<Value, Fault> {
    let mut explicit = Session::default();
    let snapshot = if let Some(scene) = args.as_object_mut().and_then(|m| m.remove("scene")) {
        explicit.load(serde_json::from_value(scene)?)?;
        explicit.revision = s.revision;
        &explicit
    } else {
        s
    };
    if snapshot.summary()["parts"] == 0 {
        return Err("provide a non-empty scene or load one before review".into());
    }
    let r: Request = serde_json::from_value(args)?;
    if r.brief
        .as_ref()
        .is_some_and(|b| b.trim().is_empty() || b.chars().count() > 2048)
    {
        return Err("brief must contain 1 to 2048 characters".into());
    }
    if !(0.0..=1e6).contains(&r.clearance_mm.unwrap_or(0.))
        || r.max_size_mm.is_some_and(|a| a.iter().any(|v| *v <= 0.))
    {
        return Err("invalid clearanceMm or maxSizeMm".into());
    }
    if r.wire
        .as_ref()
        .is_some_and(|w| w.get("ifRevision").is_some())
    {
        return Err("use ifRevision only at the top level".into());
    }
    let backend = r.backend.as_deref().unwrap_or("builtin");
    if !matches!(backend, "builtin" | "worker") {
        return Err("backend must be builtin or worker".into());
    }
    let mut reports = parallel(|role| check(snapshot, &r, role))?;
    let complete = reports.iter().all(|v| v["status"] != "missing_input");
    let evidence_pass = reports.iter().all(|v| v["status"] == "pass");
    if backend == "worker" {
        let statuses: Vec<_> = reports
            .iter()
            .map(|v| json!({"discipline":v["discipline"],"status":v["status"]}))
            .collect();
        let recommendations = parallel(|role| {
            let evidence = reports
                .iter()
                .find(|v| v["discipline"] == role.discipline)
                .unwrap();
            let mut local = Session::default();
            local.load(snapshot.scene())?;
            local.revision = snapshot.revision;
            let report=worker(&mut local,role.specialist,
                "Review your discipline's evidence in the context of the team checks. Return a JSON summary, a decision (accept, revise or abstain), and any corrective advice in the summary.",
                json!({"kind":"engineering_review","discipline":role.discipline,"brief":r.brief,"review":evidence,"team":statuses}))?;
            let decision = report["decision"].as_str().unwrap_or("abstain");
            if !matches!(decision, "accept" | "revise" | "abstain") {
                return Err("worker decision must be accept, revise or abstain".into());
            }
            Ok(json!({"decision":decision,"summary":report["summary"]}))
        })?;
        for (report, recommendation) in reports.iter_mut().zip(recommendations) {
            report["worker"] = recommendation;
        }
    }
    let mut actions = Vec::new();
    for (role, v) in ROLES.iter().zip(&reports) {
        if v["status"] != "pass" || (backend == "worker" && v["worker"]["decision"] != "accept") {
            let action = if v["status"] == "missing_input" {
                if role.discipline == "industrial" {
                    "Supply maxSizeMm to evaluate the installation envelope."
                } else {
                    "Supply wire to evaluate round-trip voltage drop."
                }
            } else {
                role.action
            };
            actions.push(json!({"discipline":role.discipline,"action":action}));
        }
    }
    Ok(
        json!({"backend":backend,"brief":r.brief,"complete":complete,"evidencePass":evidence_pass,
        "pass":actions.is_empty(),"reports":reports,"nextActions":actions,
        "scope":"Clearance, wire voltage drop, outer dimensions and mesh manufacturing checks only. Worker advice is untrusted."}),
    )
}
