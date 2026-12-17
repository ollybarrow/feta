use super::super::raster;
use super::{Frame, Result, Review};
use crate::model::Mesh;
use serde_json::{json, Value};
use std::collections::HashSet;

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
    pub(super) fn run(
        &mut self,
        meshes: &[&Mesh],
        views: &[String],
        frame: Frame,
    ) -> Result<Value> {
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
