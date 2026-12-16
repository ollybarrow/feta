use super::{
    mask::{Mask, Source},
    raster::{self, Frame, Raster, VIEWS},
    Result,
};
use crate::{
    model::{Mesh, Scene},
    session::Session,
};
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

struct Check {
    pixels: Vec<bool>,
    min_iou: f64,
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

// Register silhouettes by their own bounding centres, preserving aspect ratio.
// Camera framing and calibrated scale are evaluated as separate checks.
fn normalized(bits: &[bool], width: usize, size: usize) -> Vec<bool> {
    let mut lo = [usize::MAX; 2];
    let mut hi = [0; 2];
    for (i, &inside) in bits.iter().enumerate() {
        if inside {
            let (x, y) = (i % width, i / width);
            lo[0] = lo[0].min(x);
            lo[1] = lo[1].min(y);
            hi[0] = hi[0].max(x + 1);
            hi[1] = hi[1].max(y + 1);
        }
    }
    let mut output = vec![false; size * size];
    if hi[0] == 0 {
        return output;
    }
    let scale = (hi[0] - lo[0]).max(hi[1] - lo[1]) as f64 / size as f64;
    let coord = |i: usize, k: usize| {
        ((lo[k] + hi[k]) as f64 / 2. + (i as f64 + 0.5 - size as f64 / 2.) * scale).floor() as isize
    };
    for (i, inside) in output.iter_mut().enumerate() {
        let (x, y) = (coord(i % size, 0), coord(i / size, 1));
        if (0..width as isize).contains(&x) && (0..(bits.len() / width) as isize).contains(&y) {
            *inside = bits[y as usize * width + x as usize];
        }
    }
    output
}

impl Check {
    fn compare(&self, r: &Raster) -> Value {
        let image = normalized(&r.silhouette(), r.size, r.size);
        let mut common = 0;
        let mut missing = 0;
        let mut extra = 0;
        for (&expected, actual) in self.pixels.iter().zip(image) {
            match (expected, actual) {
                (true, true) => common += 1,
                (true, false) => missing += 1,
                (false, true) => extra += 1,
                _ => {}
            }
        }
        let iou = f64::from(common) / f64::from((common + missing + extra).max(1));
        json!({"iou":iou,"minIoU":self.min_iou,"missingPixels":missing,"extraPixels":extra,"pass":iou>=self.min_iou})
    }
}

fn extents(meshes: &[&Mesh]) -> [f64; 3] {
    let mut low = [f64::INFINITY; 3];
    let mut high = [f64::NEG_INFINITY; 3];
    for m in meshes {
        for &i in &m.indices {
            for (k, x) in m.positions[i as usize]
                .map(f64::from)
                .into_iter()
                .enumerate()
            {
                low[k] = low[k].min(x);
                high[k] = high[k].max(x);
            }
        }
    }
    std::array::from_fn(|k| high[k] - low[k])
}

impl Review {
    fn calibrate(&mut self, view: &str, width: f64, mask: &Mask) -> Result<()> {
        if !(0.01..=1_000_000.).contains(&width) || mask.border {
            return Err(
                "calibration requires widthMm from 0.01 to 1000000 and clear image borders".into(),
            );
        }
        let axes = match view {
            "front" | "rear" => [0, 1],
            "side" | "left" => [2, 1],
            "top" | "bottom" => [0, 2],
            _ => return Err("calibrate only orthographic axis views, not iso".into()),
        };
        let [x, y, r, b] = mask.bounds;
        let pitch = width / 1000. / (r - x) as f64;
        for (k, length) in axes.into_iter().zip([r - x, b - y]) {
            let measured = length as f64 * pitch;
            if let Some((prior, error)) = self.goals[k] {
                if (prior - measured).abs() > error + pitch {
                    return Err("inconsistent dimensions from calibrated references".into());
                }
                if error <= pitch {
                    continue;
                }
            }
            self.goals[k] = Some((measured, pitch));
        }
        Ok(())
    }

    fn run(&mut self, meshes: &[&Mesh], views: &[String], frame: Frame) -> Result<Value> {
        let mut issues = Vec::new();
        let mut corrections = Vec::new();
        let mut records = Vec::new();
        let mut seen = HashSet::new();
        for view in views {
            let r = raster::draw(
                meshes,
                view,
                self.size,
                self.margin,
                frame,
                &mut self.budget,
            )?;
            let total: usize = r.visible.iter().sum();
            if total == 0 || r.clipped || r.margin < self.margin {
                issues.push(format!("{view}: empty, clipped or inadequate margin"));
                corrections.push(format!(
                    "Refit {view} around the projected geometry or change angle."
                ));
            }
            let mut parts = Vec::new();
            for (i, m) in meshes.iter().enumerate() {
                let fraction = r.visible[i] as f64 / r.projected[i].max(1) as f64;
                if r.visible[i] > 0 && fraction >= self.fraction {
                    seen.insert(&m.name);
                }
                let mut part = json!({"name":m.name,"visiblePixels":r.visible[i],"projectedPixels":r.projected[i],"visibleFraction":fraction});
                if self.images {
                    part["rgb"] = json!(raster::colour(i));
                }
                parts.push(part);
            }
            let mut row = json!({"view":view,"parts":parts,"target":r.center,"frameWidthM":r.width,
                "marginPx":r.margin,"clipped":r.clipped,"coverage":total as f64/(self.size*self.size) as f64});
            if let Some(reference) = self.checks.get(view) {
                let comparison = reference.compare(&r);
                if comparison["pass"] == false {
                    issues.push(format!(
                        "{view}: silhouette overlap is below the reference minimum"
                    ));
                    corrections.push(format!(
                        "Compare {view} cutouts and outline, or check reference segmentation."
                    ));
                }
                row["comparison"] = comparison;
            }
            if self.images {
                row["imageBase64"] = json!(r.png()?);
            }
            records.push(row);
        }
        let missing = self
            .required
            .iter()
            .filter(|n| !seen.contains(*n))
            .collect::<Vec<_>>();
        for name in &missing {
            issues.push(format!(
                "{name}: insufficient visible area in every requested view"
            ));
            corrections.push(format!("Try the opposite angle or a cutaway for {name}."));
        }
        let mut dimensions = Vec::new();
        let mut size = extents(meshes);
        let mut resize = false;
        for (k, goal) in self.goals.iter().enumerate() {
            if let Some((target, tolerance)) = goal {
                let delta = size[k] - target;
                let ok = delta.abs() <= *tolerance;
                let axis = ["x", "y", "z"][k];
                dimensions.push(
                    json!({"axis":axis,"actualMm":size[k]*1000.,"targetMm":target*1000.,
                    "errorMm":delta*1000.,"toleranceMm":tolerance*1000.,"pass":ok}),
                );
                if !ok {
                    issues.push(format!(
                        "{axis}: outside one reference pixel of calibrated size"
                    ));
                    corrections.push(format!(
                        "Resize {axis} to {:.4} mm and recheck tolerances.",
                        target * 1000.
                    ));
                    size[k] = *target;
                    resize = true;
                }
            }
        }
        let mut report = json!({"pass":issues.is_empty(),"views":records,"missingParts":missing,"issues":issues,
            "corrections":corrections,"dimensions":dimensions,"size":self.size,
            "assumptions":["Orthographic opaque geometry. Occlusion ignores material opacity and shading.",
                           "Visible fraction uses projected pixels inside the frame. A clipped or empty view fails.",
                           "Shape comparisons centre and fit each silhouette separately. Calibration uses its physical width."]});
        if resize {
            report["suggestedSizeM"] = json!(size);
        }
        Ok(report)
    }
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
        if req.references.len() > views.len() {
            return Err("only one reference per view".into());
        }
        for reference in req.references {
            let min_iou = reference.min_iou.unwrap_or(0.85);
            if !views.contains(&reference.view)
                || review.checks.contains_key(&reference.view)
                || !(0.0..=1.).contains(&min_iou)
            {
                return Err(
                    "invalid minIoU, duplicate reference or reference outside selected views"
                        .into(),
                );
            }
            let mask = reference.image.decode()?;
            if let Some(width) = reference.width_mm {
                review.calibrate(&reference.view, width, &mask)?;
            }
            let pixels = normalized(&mask.bits, mask.width, review.size);
            if !pixels.contains(&true) {
                return Err("reference vanishes at the requested resolution".into());
            }
            review
                .checks
                .insert(reference.view, Check { pixels, min_iou });
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn design_inspection_rejects_standalone_options() {
        for args in [
            json!({"scene":null}),
            json!({"ifRevision":0}),
            json!({"autoCorrect":false}),
            json!({"images":false}),
            json!({"views":["unknown"]}),
        ] {
            assert!(Inspection::new(args).is_err());
        }
    }

    #[test]
    fn trials_share_calibration_and_work_limit() {
        let args = json!({"views":["front"],"size":64,"requiredParts":["plate"],
            "references":[{"view":"front","imageBase64":super::super::FRONT,"widthMm":32}]});
        let mut evaluator = Inspection::new(args.clone()).unwrap();
        let plate = |width: f64| {
            let mut source = Session::default();
            let scene = json!({"version":1,"name":"Test","parts":[{"name":"plate",
                "shape":{"type":"box","size":[width,0.02,0.004]}}]});
            source.load(serde_json::from_value(scene).unwrap()).unwrap();
            source
        };
        let large = plate(0.064);
        let correct = plate(0.032);
        let report = evaluator.evaluate(&large).unwrap();
        assert_eq!(report["pass"], false);
        assert_eq!(report["dimensions"][0]["targetMm"], 32.0);
        let before = evaluator.review.budget;
        let report = evaluator.evaluate(&correct).unwrap();
        assert_eq!(report["pass"], true);
        assert_eq!(report, inspect(&correct, args).unwrap());
        // Leave just enough budget for one more trial.
        evaluator.review.budget = before - evaluator.review.budget;
        assert_eq!(evaluator.evaluate(&correct).unwrap(), report);
        assert_eq!(evaluator.review.budget, 0);
        assert_eq!(
            evaluator.evaluate(&correct).unwrap_err().code,
            "inspection_budget"
        );
        assert_eq!(
            evaluator.evaluate(&large).unwrap_err().code,
            "inspection_budget"
        );
    }
}
