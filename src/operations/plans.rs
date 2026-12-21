//! Build a variant on a copy of the current session for either agent transport.
use super::Fault;
use crate::{
    glb,
    inspect::import,
    mechanics,
    motion::{self, Bindings, ClipFormat},
    params,
    project::Snapshot,
    session::Session,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::hash::{DefaultHasher, Hasher};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    plan: Value,
    #[serde(default)]
    overrides: Bindings,
    #[serde(default)]
    repair: bool,
    #[serde(default)]
    standard: bool,
    format: Option<String>,
}

pub(super) fn run(s: &Session, op: &str, args: Map<String, Value>) -> Result<Value, Fault> {
    variant(s, op, args, true)
}
pub(super) fn simulate(
    s: &Session,
    args: Map<String, Value>,
    include: bool,
) -> Result<Value, Fault> {
    variant(s, "animate", args, include)
}

/// All plans accept the same optional checkout groups on the current scene.
pub(super) fn snapshot(s: &Session, groups: Option<Value>) -> Result<Snapshot, Fault> {
    let groups = match groups {
        Some(value) => {
            if value
                .as_object()
                .is_none_or(|g| g.values().any(|v| !v.is_object()))
            {
                return Err("expected an object for each group".into());
            }
            serde_json::from_value(value)?
        }
        None => Default::default(),
    };
    Ok(Snapshot {
        scene: s.scene(),
        groups,
    })
}

fn variant(
    s: &Session,
    op: &str,
    mut args: Map<String, Value>,
    include: bool,
) -> Result<Value, Fault> {
    let source = snapshot(s, args.remove("groups"))?;
    let req: Request = serde_json::from_value(Value::Object(args))?;
    if op == "parametric" {
        let (model, values) = params::variant(&source, &req.plan, &req.overrides)?;
        return Ok(json!({"revision":s.revision,"parameters":values,
            "scene":model.scene,"groups":model.groups}));
    }
    let format = match (req.format.as_deref().unwrap_or("glb"), req.standard) {
        ("glb", false) => ClipFormat::Packed,
        ("glb", true) => ClipFormat::Standard,
        ("fbx", false) => ClipFormat::Fbx,
        ("fbx", true) => return Err("standard is only valid for GLB animation".into()),
        _ => return Err("animation format must be glb or fbx".into()),
    };
    let out = motion::animate_as(&source, &req.plan, &req.overrides, req.repair, format)?;
    if !include && out.model.is_some() {
        return Ok(json!({"revision":s.revision,"report":out.report,"plan":out.plan}));
    }
    clip(s, out, None)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Inference {
    glb_base64: Option<String>,
    #[serde(default)]
    animate: bool,
}

// Analyze the exact Packed geometry a caller would receive, or a supplied
// static file. In neither case does the input replace the editable session.
pub(super) fn understand(s: &Session, args: Map<String, Value>) -> Result<Value, Fault> {
    let request: Inference = serde_json::from_value(Value::Object(args))?;
    let bytes = match request.glb_base64 {
        Some(data) => STANDARD
            .decode(data)
            .map_err(|_| "glbBase64 expects a base64-encoded GLB")?,
        None => glb::packed(&s.meshes())?,
    };
    let imported = mechanics::prepare(import::glb(&bytes)?)?;
    let (assembly, plan) = mechanics::analyze(&imported.meshes)?;
    if let (true, Some(proposal)) = (request.animate, plan.as_ref()) {
        let out = motion::animate_glb(
            &imported.base,
            &imported.meshes,
            proposal,
            &Bindings::new(),
            true,
        )?;
        return clip(s, out, Some(assembly));
    }
    Ok(json!({"revision":s.revision,"assembly":assembly,"plan":plan}))
}

fn clip<T>(
    s: &Session,
    mut out: motion::Output<T>,
    assembly: Option<Value>,
) -> Result<Value, Fault> {
    let Some(bytes) = out.model else {
        if let Some(assembly) = assembly {
            out.report["assembly"] = assembly;
            out.report["plan"] = out.plan;
        }
        return Err(Fault {
            code: "motion_failed".into(),
            message:
                "No animation passed all checks. See report.attempts for failed joints and checks."
                    .into(),
            report: Some(out.report),
        });
    };
    let mut result = json!({"revision":s.revision});
    if let Some(assembly) = assembly {
        result["assembly"] = assembly;
    }
    result["report"] = out.report;
    // Distinct clips can share the same live revision. Give each its own URI.
    let mut hash = DefaultHasher::new();
    hash.write(&bytes);
    let profile = result["report"]["profile"].as_str().unwrap_or("source");
    let (extension, mime) = if profile == "fbx" {
        ("fbx", crate::exchange::Format::Fbx.mime_type())
    } else {
        ("glb", "model/gltf-binary")
    };
    result["filename"] = json!(format!(
        "animation-{profile}-{:016x}.{extension}",
        hash.finish()
    ));
    result["mimeType"] = json!(mime);
    result["bytes"] = json!(bytes.len());
    result["plan"] = out.plan;
    result["dataBase64"] = Value::String(STANDARD.encode(bytes));
    Ok(result)
}
