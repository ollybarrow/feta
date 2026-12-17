mod calibration;
mod report;
#[cfg(test)]
mod tests;

use super::{
    mask::Source,
    raster::{Frame, VIEWS},
    Result,
};
use crate::{model::Scene, session::Session};
use calibration::Check;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    scene: Option<Scene>,
    views: Option<Vec<String>>,
    size: Option<usize>,
    min_margin_px: Option<usize>,
    frame_width_m: Option<f64>,
    target: Option<[f64; 3]>,
    #[serde(default)]
    required_parts: Vec<String>,
    min_visible_fraction: Option<f64>,
    #[serde(default)]
    references: Vec<Reference>,
    #[serde(default)]
    images: bool,
    #[serde(default)]
    auto_correct: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Reference {
    view: String,
    width_mm: Option<f64>,
    #[serde(rename = "minIoU")]
    min_iou: Option<f64>,
    #[serde(flatten)]
    image: Source,
}

struct Review {
    size: usize,
    margin: usize,
    required: Vec<String>,
    fraction: f64,
    checks: BTreeMap<String, Check>,
    // Target extent and one pixel of calibration tolerance per world axis.
    goals: [Option<(f64, f64)>; 3],
    images: bool,
    budget: usize,
}

/// Reuse the calibrated reference masks and a single raster work allowance
/// across all candidate scenes in a design search or review.
pub(in crate::operations) struct Inspection {
    review: Review,
    views: Vec<String>,
    frame: Frame,
}

impl Inspection {
    pub fn new(args: Value) -> Result<Self> {
        if !args.is_object() {
            return Err("visual inspection settings must be an object".into());
        }
        for key in ["scene", "ifRevision", "autoCorrect", "images"] {
            if args.get(key).is_some() {
                return Err(format!("{key} is unavailable in a design inspection").into());
            }
        }
        Self::compile(serde_json::from_value(args)?)
    }

    fn compile(req: Request) -> Result<Self> {
        let views = req
            .views
            .unwrap_or_else(|| VIEWS[..4].iter().map(|&s| s.to_string()).collect());
        if views.is_empty()
            || views.len() > VIEWS.len()
            || views.iter().any(|v| !VIEWS.contains(&v.as_str()))
            || views.iter().collect::<HashSet<_>>().len() != views.len()
        {
            return Err("expected 1 to 7 distinct views".into());
        }
        let mut review = Review {
            size: req.size.unwrap_or(128),
            margin: req.min_margin_px.unwrap_or(1),
            required: req.required_parts,
            fraction: req.min_visible_fraction.unwrap_or(0.15),
            checks: BTreeMap::new(),
            goals: [None; 3],
            images: req.images,
            budget: 150_000_000,
        };
        if !(64..=384).contains(&review.size)
            || review.margin > 32
            || review.margin * 2 >= review.size
        {
            return Err(
                "size must be 64..384 and minMarginPx at most 32 and below half the size".into(),
            );
        }
        if !(0.0..=1.).contains(&review.fraction)
            || req
                .frame_width_m
                .is_some_and(|v| !(1e-6..=1e6).contains(&v))
            || req.target.is_some_and(|p| p.iter().any(|v| v.abs() > 1e9))
        {
            return Err("invalid minVisibleFraction, frameWidthM or target".into());
        }
        if review.required.iter().collect::<HashSet<_>>().len() != review.required.len() {
            return Err("requiredParts must contain distinct, existing part names".into());
        }
        review.add_references(&views, req.references)?;
        let frame = Frame {
            width: req.frame_width_m,
            target: req.target,
        };
        Ok(Self {
            review,
            views,
            frame,
        })
    }

    pub fn evaluate(&mut self, source: &Session) -> Result<Value> {
        let meshes = source.meshes();
        if meshes.is_empty() {
            return Err("load a scene or supply scene to inspect_views".into());
        }
        if !self.review.required.is_empty() {
            let names = meshes.iter().map(|m| &m.name).collect::<HashSet<_>>();
            if !self.review.required.iter().all(|name| names.contains(name)) {
                return Err("requiredParts must contain distinct, existing part names".into());
            }
        }
        self.review.run(&meshes, &self.views, self.frame)
    }
}

pub(super) fn inspect(active: &Session, args: Value) -> Result<Value> {
    let mut req: Request = serde_json::from_value(args)?;
    let mut supplied = Session::default();
    let source = if let Some(scene) = req.scene.take() {
        supplied.load(scene)?;
        &supplied
    } else {
        active
    };
    let auto_correct = req.auto_correct;
    let mut inspection = Inspection::compile(req)?;
    let mut report = inspection.evaluate(source)?;
    if auto_correct && report["pass"] == false {
        // Keep the original verdict immutable, even when the trial passes.
        let mut trial = Session::default();
        let mut proposal = json!({});
        let mut angles = inspection.views;
        if report["missingParts"]
            .as_array()
            .is_some_and(|v| !v.is_empty())
        {
            for view in VIEWS {
                if !angles.iter().any(|name| name == view) {
                    angles.push(view.into());
                }
            }
        }
        let candidate = if let Some(size) = report.get("suggestedSizeM") {
            let mut edit =
                super::super::modelling::run(source, "scene_resize", json!({"size":size}))?;
            trial.load(serde_json::from_value(edit["scene"].clone())?)?;
            proposal["scene"] = edit["scene"].take();
            proposal["bakedParts"] = edit["bakedParts"].take();
            proposal["warning"]=json!("This resizes the whole assembly. Check fits, stock, wall thickness and tolerances before adopting.");
            trial.meshes()
        } else {
            source.meshes()
        };
        proposal["report"] = inspection
            .review
            .run(&candidate, &angles, Frame::default())?;
        report["proposal"] = proposal;
    }
    Ok(report)
}
