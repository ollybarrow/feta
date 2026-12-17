//! Review one image in a single coordinate system. Measurements, selections
//! and reference differences always use the pixels before any annotations.
mod contrast;
mod overlay;
mod parts;
mod reference;
mod schema;
pub(super) use schema::descriptor;

use super::{
    raster::{self, Diagnostics, Frame, EMPTY, VIEWS},
    Result,
};
use crate::{model::Scene, session::Session};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    scene: Option<Scene>,
    view: Option<String>,
    size: Option<usize>,
    frame_width_m: Option<f64>,
    target: Option<[f64; 3]>,
    point: Option<[usize; 2]>,
    region: Option<[usize; 4]>,
    #[serde(default)]
    required_parts: Vec<String>,
    min_visible_fraction: Option<f64>,
    min_edge_contrast: Option<u8>,
    min_visible_pixels: Option<usize>,
    reference: Option<reference::Reference>,
    images: Option<bool>,
    #[serde(default)]
    annotate: bool,
    #[serde(default)]
    compact: bool,
}

impl Request {
    fn validate(&self, size: usize, view: &str) -> Result<()> {
        if !(64..=384).contains(&size) || !VIEWS.contains(&view) {
            return Err("expected size 64..384 and a named orthographic view".into());
        }
        if self
            .frame_width_m
            .is_some_and(|v| !(1e-6..=1e6).contains(&v))
            || self.target.is_some_and(|p| p.iter().any(|v| v.abs() > 1e9))
        {
            return Err("invalid frameWidthM or target in metres".into());
        }
        if self.point.is_some_and(|[x, y]| x >= size || y >= size) {
            return Err("point must be inside the image".into());
        }
        if self.region.is_some_and(|[x, y, w, h]| {
            w == 0 || h == 0 || x >= size || y >= size || w > size - x || h > size - y
        }) {
            return Err("region must be a nonempty rectangle inside the image".into());
        }
        if self
            .min_visible_fraction
            .is_some_and(|f| !(0.0..=1.0).contains(&f))
            || self
                .min_visible_pixels
                .is_some_and(|n| !(1..=size * size).contains(&n))
        {
            return Err("invalid minVisibleFraction or minVisiblePixels".into());
        }
        if self.annotate && self.images == Some(false) {
            return Err("annotate requires images".into());
        }
        Ok(())
    }
}

pub(super) fn run(active: &Session, args: Value) -> Result<Value> {
    let mut req: Request = serde_json::from_value(args)?;
    let view = req.view.as_deref().unwrap_or("front");
    let size = req.size.unwrap_or(256);
    req.validate(size, view)?;
    let mut supplied = Session::default();
    let source = if let Some(scene) = req.scene.take() {
        supplied.load(scene)?;
        &supplied
    } else {
        active
    };
    let meshes = source.meshes();
    if meshes.is_empty() {
        return Err("load a scene or supply scene to visual_review".into());
    }
    let names = meshes.iter().map(|m| &m.name).collect::<HashSet<_>>();
    let required = req.required_parts.iter().collect::<HashSet<_>>();
    if required.len() != req.required_parts.len() || !required.is_subset(&names) {
        return Err("requiredParts must contain distinct, existing part names".into());
    }

    let frame = Frame {
        target: req.target,
        width: req.frame_width_m,
    };
    let mut budget = 150_000_000;
    let d = raster::diagnose(&meshes, view, size, frame, &mut budget)?;
    let r = &d.raster;
    let mut report = parts::report(&meshes, &d, &req);
    report["view"] = json!(view);
    report["size"] = json!(size);
    report["frameWidthM"] = json!(r.width);
    report["target"] = json!(r.center);
    report["scope"] = json!("Opaque geometry with diagnostic shading. Check textures, translucency and lighting in a final render.");
    if let Some([x, y]) = req.point {
        let i = y * size + x;
        let id = r.pixels[i];
        report["point"] = json!({
            "pixel":[x,y], "part":meshes.get(id).map(|m| &m.name),
            "worldM":d.world(x,y), "rgba":d.shaded[i]
        });
    }
    if let Some(bounds) = req.region {
        report["region"] = region(&d, &meshes, bounds);
    }
    if let Some(minimum) = req.min_edge_contrast {
        let contrast = contrast::check(&d, &meshes, minimum);
        if contrast["pass"] == false {
            report["pass"] = json!(false);
        }
        report["contrast"] = contrast;
    }
    if let Some(input) = &req.reference {
        let comparison = reference::compare(input, &meshes, r, &d.shaded)?;
        if comparison["pass"] == false {
            report["pass"] = json!(false);
        }
        report["comparison"] = comparison;
    }
    if req.images.unwrap_or(true) {
        overlay::attach(&mut report, d.shaded, size, req.annotate)?;
    }
    if req.compact {
        compact(&mut report);
    }
    Ok(report)
}

// Filter only the final part table. Gates, diagnostics and image data are
// computed identically in both modes.
fn compact(report: &mut Value) {
    let mut names = HashSet::new();
    let mut keep = |name: &Value| {
        if let Some(s) = name.as_str() {
            names.insert(s.to_owned());
        }
    };
    let r = &*report;
    keep(&r["point"]["part"]);
    for owner in r["region"]["parts"].as_array().into_iter().flatten() {
        keep(&owner["name"]);
    }
    for issue in r["issues"].as_array().into_iter().flatten() {
        keep(&issue["part"]);
        keep(&issue["primaryBlocker"]["name"]);
    }
    for area in r["comparison"]["regions"].as_array().into_iter().flatten() {
        for owner in area["parts"].as_array().into_iter().flatten() {
            keep(&owner["name"]);
        }
    }
    for pair in r["contrast"]["weakPairs"].as_array().into_iter().flatten() {
        for name in pair["parts"].as_array().into_iter().flatten() {
            keep(name);
        }
    }
    let parts = report["parts"].as_array_mut().unwrap();
    let count = parts.len();
    parts.retain(|p| p["required"] == true || names.contains(p["name"].as_str().unwrap()));
    let omitted = count - parts.len();
    report["omittedParts"] = json!(omitted);
}

fn region(d: &Diagnostics, meshes: &[&crate::model::Mesh], bounds: [usize; 4]) -> Value {
    let [x, y, w, h] = bounds;
    let mut hits = vec![0; meshes.len()];
    let mut background = 0;
    for row in d.raster.pixels.chunks_exact(d.raster.size).skip(y).take(h) {
        for &id in &row[x..x + w] {
            if id == EMPTY {
                background += 1;
            } else {
                hits[id] += 1;
            }
        }
    }
    json!({"bounds":bounds,"backgroundPixels":background,"parts":parts::ranked(meshes, hits.into_iter().enumerate(), meshes.len())})
}
