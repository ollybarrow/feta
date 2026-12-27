//! Recover native construction geometry, validating each fit independently.
mod basic;
mod batch;
mod controls;
mod groups;
mod radial;
mod sweep;
mod turned;
mod verify;
use crate::{
    glb,
    inspect::{import, recover},
    model::{self, Mesh, MeshBuffer, Part, Scene, Shape},
    project::{self, Snapshot},
};
use basic::Bounds;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const DEFAULT_MM: f64 = 0.1;
pub struct Recovery {
    pub snapshot: Snapshot,
    pub report: Value,
    pub parameters: Value,
    pub model: Vec<u8>,
}

fn check(m: &Mesh, shape: Shape, limit: f64) -> Option<(Shape, f64)> {
    let test = Part {
        name: "fit".into(),
        shape,
        color: None,
        material: None,
    };
    let generated = model::generate(&test).ok()?;
    let error = verify::error(m, &generated, limit)?;
    Some((test.shape, error))
}
fn primitive(m: &Mesh, b: Bounds, limit: f64) -> Option<(Shape, f64)> {
    let fit = |s| check(m, s, limit);
    b.block(m)
        .and_then(fit)
        .or_else(|| b.ellipse(m).and_then(fit))
        .or_else(|| sweep::fit(m).and_then(fit))
        .or_else(|| turned::fit(m).and_then(fit))
        .or_else(|| sweep::sections(m).and_then(fit))
}
fn kind(shape: &Shape) -> &'static str {
    match shape {
        Shape::Box { .. } => "box",
        Shape::Ellipsoid { .. } => "ellipsoid",
        Shape::Lathe(_) => "lathe",
        Shape::Loft { .. } => "loft",
        Shape::SectionLoft(_) => "section_loft",
        Shape::SplineSurface(_) => "spline_surface",
        Shape::SplinePanel { .. } => "spline_panel",
        Shape::ProfileExtrusion(_) => "profile_extrusion",
        Shape::RadialPattern(_) => "radial_pattern",
        Shape::Mesh(_) | Shape::MeshBuffer(_) => "mesh",
    }
}

fn reconstruct(mut p: Part, mm: f64) -> Result<(Part, Value), String> {
    let m = model::generate(&p)?;
    let b = Bounds::new(&m);
    let tolerance = (mm / 1000.).min(b.span * 0.002);
    let mapped = !m.colors.is_empty() || !m.texcoords.is_empty();
    let fit = if mapped {
        turned::aligned(&m, tolerance).and_then(|s| check(&m, s, tolerance))
    } else {
        primitive(&m, b, tolerance)
            .or_else(|| radial::fit(&m, tolerance).and_then(|s| check(&m, s, tolerance)))
    };
    let mut result =
        json!({"name":p.name,"center":b.center,"size":b.size,"triangles":m.indices.len()/3});
    if let Some((shape, error)) = fit {
        p.shape = shape;
        result["sampledGapMm"] = json!(error * 1000.);
        result["limitMm"] = json!(tolerance * 1000.);
    } else {
        if m.positions.len() > 32 {
            p.shape = Shape::MeshBuffer(MeshBuffer::encode(&m, b.center)?);
        }
        result["retained"] = json!(if mapped {
            "preserve mapped surface"
        } else {
            "no verified native fit"
        });
    }
    result["kind"] = json!(kind(&p.shape));
    Ok((p, result))
}

pub fn reconstruct_glb(data: &[u8], mm: f64, split: bool) -> Result<Recovery, String> {
    if !mm.is_finite() || mm <= 0. {
        return Err("tolerance in millimetres must be finite and positive".into());
    }
    let input = import::glb(data)?;
    let input = if split { import::split(input)? } else { input };
    if input.meshes.len() > crate::session::MAX_PARTS {
        return Err(
            "reverse supports at most 512 parts. Isolate one assembly or omit --split.".into(),
        );
    }
    let mut parts = Vec::new();
    let mut details = vec![];
    let mut counts = BTreeMap::new();
    let mut retained = 0;
    let mut worst = 0f64;
    for (part, info) in batch::map(recover::parts(&input)?, |p| reconstruct(p, mm))? {
        let k = kind(&part.shape);
        *counts.entry(k).or_insert(0) += 1;
        if k == "mesh" {
            retained += 1;
        }
        worst = worst.max(info["sampledGapMm"].as_f64().unwrap_or(0.));
        parts.push(part);
        details.push(info);
    }
    let scene = Scene {
        version: 1,
        name: "Reconstruction".to_string(),
        parts,
    };
    let mut summary = json!({"counts":counts,"parts":scene.parts.len(),"recovered":scene.parts.len()-retained,
        "retained":retained,"toleranceMm":mm,"maxSampledGapMm":worst});
    let mut snapshot = Snapshot {
        scene,
        groups: Default::default(),
    };
    let assembly = groups::infer(&mut snapshot, &input.meshes);
    let parameters = controls::bind(&snapshot, &mut details);
    if serde_json::to_vec(&parameters)
        .map_err(|e| e.to_string())?
        .len() as u64
        > project::MAX_PROJECT_INPUT
    {
        return Err(
            "generated parameter plan exceeds the replay budget, isolate a smaller assembly".into(),
        );
    }
    let pack = |source: &Snapshot| glb::packed(&project::portable_session(source)?.meshes());
    let mut model = pack(&snapshot)?;
    let initial = verify::packed(&input.meshes, &model, &mut details)?;
    // Quantization is independent per part. Keep original float positions
    // only where a second grid would consume the remaining tolerance.
    let mut protected = 0;
    for (p, info) in snapshot.scene.parts.iter_mut().zip(&mut details) {
        let allowed = info["limitMm"].as_f64().unwrap_or(mm);
        if info["packedGapMm"]
            .as_f64()
            .is_some_and(|gap| gap > allowed)
        {
            p.material
                .get_or_insert_with(Default::default)
                .keep_positions = true;
            info["keptPositions"] = json!(true);
            protected += 1;
        }
    }
    let mut final_gap = initial;
    if protected > 0 {
        model = pack(&snapshot)?;
        final_gap = verify::packed(&input.meshes, &model, &mut details)?;
    }
    if final_gap > mm {
        return Err(format!(
            "packed output exceeds the requested sampled tolerance ({final_gap} mm)"
        ));
    }
    summary["keptPositions"] = json!(protected);
    summary["maxPackedGapMm"] = json!(final_gap);
    summary["controls"] = json!(parameters["parameters"].as_object().unwrap().len());
    let report = json!({"summary":summary,"parts":details,"assembly":assembly});
    Ok(Recovery {
        snapshot,
        model,
        parameters,
        report,
    })
}
