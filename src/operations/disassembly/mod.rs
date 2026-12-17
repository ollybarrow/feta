//! Remove one closed, rigid part at a time. Plan in the assembled rest frame,
//! then park earlier parts outside every subsequent swept bounding box.
mod cli;
mod planner;
mod sweep;
mod template;

use super::{tool, Fault};
use crate::{model::Scene, semantic::Transform, session::Session};
pub use cli::run_cli;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const MAX_PARTS: usize = 120;
const DIRECTIONS: [&str; 6] = ["+y", "-y", "+x", "-x", "+z", "-z"];

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
struct Options {
    scene: Option<Scene>,
    anchor: Option<String>,
    preferred_direction: Option<String>,
    directions: BTreeMap<String, Vec<String>>,
    fasteners: Option<Vec<String>>,
    before: Vec<[String; 2]>,
    gap_mm: Option<f64>,
    progress: Option<f64>,
}

pub(super) fn descriptors() -> Vec<Value> {
    let axis = json!({"type":"string","enum":DIRECTIONS});
    let name = json!({"type":"string","minLength":1,"maxLength":128});
    let mut properties = json!({
        "scene":{"type":"object","description":"Optional Y-up scene in metres. Defaults to the session. Use 2–120 named closed solids and up to 400000 triangles."},
        "anchor":{"type":"string","description":"Stationary part. Defaults to a named base or the largest non-fastener by bounding volume."},
        "preferredDirection":{"type":"string","enum":DIRECTIONS,"description":"Prefer this world direction when possible. Use directions for a mandatory restriction."},
        "directions":{"type":"object","additionalProperties":{"type":"array","items":axis,"minItems":1,"maxItems":6,"uniqueItems":true},"description":"Map exact part names to allowed extraction directions."},
        "fasteners":{"type":"array","items":name,"maxItems":MAX_PARTS,"uniqueItems":true,"description":"Prioritise these accessible parts. Omit for a name heuristic, or supply [] to disable it."},
        "before":{"type":"array","maxItems":4096,"uniqueItems":true,"items":{"type":"array","minItems":2,"maxItems":2,"items":name},"description":"Required ordering pairs [first,second]."},
        "gapMm":{"type":"number","minimum":0.01,"maximum":100000,"description":"Exploded spacing in millimetres. Defaults to 15% of the largest scene span. This is not a running clearance."}
    });
    let example = json!({"scene":{"name":"Cover","version":1,"parts":[
      {"name":"base","shape":{"type":"box","center":[0,0.003,0],"size":[0.08,0.006,0.06]}},
      {"name":"spacer","shape":{"type":"box","center":[0,0.009,0],"size":[0.04,0.006,0.04]}},
      {"name":"lid","shape":{"type":"box","center":[0,0.014,0],"size":[0.08,0.004,0.06]}}]},
      "anchor":"base","preferredDirection":"+y","gapMm":12});
    let mut plan = tool("plan_disassembly","Find a straight removal sequence and a replayable slider motion plan. Check continuous axis sweeps against remaining parts and report blockers or ordering conflicts.",properties.clone(),&[]);
    plan["inputSchema"]["examples"] = json!([example]);
    properties["progress"] = json!({"type":"number","minimum":0,"maximum":1,"default":1,"description":"Fraction along the removal sequence. Zero is assembled, one is fully exploded."});
    let mut view=tool("exploded_view","Return a collision-screened, separated scene and animated motion plan. The anchor and original session stay fixed. Blocked assemblies return diagnostics without geometry.",properties,&[]);
    view["inputSchema"]["examples"] = json!([example]);
    vec![plan, view]
}

pub(super) fn run(active: &Session, op: &str, args: Value) -> Result<Value, Fault> {
    let mut options: Options = serde_json::from_value(args)?;
    let progress = options.progress.unwrap_or(1.);
    if !(0.0..=1.).contains(&progress) {
        return Err("progress must be between 0 and 1".into());
    }
    let mut supplied = Session::default();
    let source = if let Some(scene) = options.scene.take() {
        supplied.load(scene)?;
        &supplied
    } else {
        active
    };
    let plan = planner::plan(source, &options)?;
    let pass = plan.blocked.is_empty();
    let mut report = json!({
        "pass":pass,"status":if pass{"complete"}else{"blocked"},
        "anchor":plan.anchor,"steps":plan.steps,"blocked":plan.blocked,
        "gapMm":plan.gap*1000.,
        "units":{"offset":"m","distanceMm":"mm","gapMm":"mm","time":"s"},
        "assumptions":[
            "One rigid part per name. Tests use closed tessellated surfaces, straight world-axis motion and floating-point contact tolerance. Sliding contact is allowed.",
            "Fastener priority is a sequencing hint. Verify threads, tool access, wiring, joints, gravity and support separately.",
            "Offsets are for staging the exploded view. A blocked result only rules out the tested straight moves under these constraints."
        ]
    });
    if pass {
        report["motion"] = motion(&plan.steps);
        if op == "exploded_view" {
            let scene = pose(source, &plan.steps, progress)?;
            report["scene"] = serde_json::to_value(scene)?;
            report["progress"] = json!(progress);
        }
    }
    Ok(report)
}

// At most 119 moving parts. Twelve samples per step stays inside the motion
// engine's 200,000 joint-sample limit even for a full assembly.
fn motion(steps: &[planner::Step]) -> Value {
    let joints: Vec<_> = steps
        .iter()
        .enumerate()
        .map(|(i, step)| {
            let axis = step.offset.map(|v| if v == 0. { 0. } else { v.signum() });
            json!({
                "id":format!("remove-{}", i+1), "kind":"slider",
                "parts":[format!("part:{}",step.part)], "axis":axis, "ease":"smooth",
                "keys":[[i as f64 * 0.5, 0.], [(i+1) as f64 * 0.5, step.distance_mm * 0.001]]
            })
        })
        .collect();
    json!({"name":"Disassembly","joints":joints,"fps":24,"duration":steps.len() as f64*0.5})
}

fn pose(source: &Session, steps: &[planner::Step], progress: f64) -> Result<Scene, Fault> {
    let mut scene = source.scene();
    for (index, step) in steps.iter().enumerate() {
        let t = (progress * steps.len() as f64 - index as f64).clamp(0., 1.);
        if t == 0. {
            break;
        }
        let easing = t * t * (3. - 2. * t);
        Transform {
            pivot: [0.; 3],
            scale: 1.,
            offset: step.offset.map(|v| v * easing),
        }
        .apply(&mut scene.parts[step.index].shape);
    }
    // Revalidate generated geometry and make sure the scene can be loaded
    // in a single request, even when the input came from a large session.
    if serde_json::to_vec(&scene)?.len() > crate::protocol::MAX_INPUT - 1024 {
        return Err("exploded scene exceeds the load size limit. Simplify the assembly".into());
    }
    let mut check = Session::default();
    check.load(scene)?;
    Ok(check.scene())
}

#[derive(Serialize)]
struct ViewerPart<'a> {
    name: &'a str,
    color: &'a str,
    positions: &'a [[f32; 3]],
    indices: &'a [u32],
}
#[derive(Serialize)]
struct Viewer<'a> {
    name: &'a str,
    parts: Vec<ViewerPart<'a>>,
    steps: &'a Value,
    pass: &'a Value,
    blocked: &'a Value,
    anchor: &'a Value,
}

fn viewer(session: &Session, result: &Value) -> Result<String, Fault> {
    let scene = session.scene();
    let parts = session
        .meshes()
        .into_iter()
        .zip(&scene.parts)
        .map(|(mesh, part)| ViewerPart {
            name: &mesh.name,
            color: part.color.as_deref().unwrap_or("#aec7c9"),
            positions: &mesh.positions,
            indices: &mesh.indices,
        })
        .collect();
    let data = Viewer {
        name: &scene.name,
        parts,
        steps: &result["steps"],
        pass: &result["pass"],
        blocked: &result["blocked"],
        anchor: &result["anchor"],
    };
    let safe = serde_json::to_string(&data)?.replace('<', "\\u003c");
    Ok(template::HTML.replacen("__FETA_EXPLOSION__", &safe, 1))
}
