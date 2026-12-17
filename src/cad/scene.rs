//! Validated scene operation plans for analytic STEP and IGES builds.
use super::{build_job, Fault};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    operations: Vec<Operation>,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Operation {
    Union {
        target: String,
        tool: String,
        #[serde(default)]
        keep_tool: bool,
    },
    #[serde(alias = "difference")]
    Subtract {
        target: String,
        tool: String,
        #[serde(default)]
        keep_tool: bool,
    },
    #[serde(alias = "intersection")]
    Intersect {
        target: String,
        tool: String,
        #[serde(default)]
        keep_tool: bool,
    },
    Fillet {
        target: String,
        radius_mm: f64,
        axis: Option<String>,
    },
    Hollow {
        target: String,
        thickness_mm: f64,
        opening: Option<String>,
    },
}

pub(super) fn operations(value: Option<Value>) -> Result<Vec<Operation>, Fault> {
    let Some(value) = value else {
        return Ok(vec![]);
    };
    if !value.is_object() {
        return Err("expected a CAD operations plan object".into());
    }
    let plan: Plan = serde_json::from_value(value)?;
    if plan.operations.len() > 512 {
        return Err("CAD plan exceeds 512 operations".into());
    }
    for op in &plan.operations {
        match op {
            Operation::Fillet {
                radius_mm, axis, ..
            } if *radius_mm <= 0.
                || axis
                    .as_deref()
                    .is_some_and(|s| !matches!(s, "x" | "y" | "z")) =>
            {
                return Err("fillet needs a positive radius_mm and optional x, y or z axis".into())
            }
            Operation::Hollow {
                thickness_mm,
                opening,
                ..
            } if *thickness_mm <= 0.
                || opening
                    .as_deref()
                    .is_some_and(|s| !matches!(s, "+x" | "-x" | "+y" | "-y" | "+z" | "-z")) =>
            {
                return Err(
                    "hollow needs a positive thickness_mm and optional opening such as +y".into(),
                )
            }
            _ => {}
        }
    }
    Ok(plan.operations)
}

pub(super) fn build_scene(
    scene: crate::model::Scene,
    plan: Vec<Operation>,
    ext: &str,
) -> Result<(Vec<u8>, Value), Fault> {
    if scene.parts.is_empty() {
        return Err("no CAD parts to export".into());
    }
    let parts: Vec<_> = scene
        .parts
        .iter()
        .map(|p| json!({"name":p.name,"shape":p.shape}))
        .collect();
    let (bytes, report) = build_job(json!({"parts":parts,"operations":plan}), ext)?;
    Ok((
        bytes,
        json!({"format":ext,"operations":plan.len(),"parts":report}),
    ))
}
