//! Camera-aligned product film layers for external compositing and conditioning.
mod data;
#[cfg(test)]
mod tests;
use super::{callouts::Tracker, Frame, Video, World};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};

const LAYERS: [&str; 7] = [
    "beauty", "depth", "normal", "parts", "mask", "clean", "overlay",
];

/// PNGs keyed by layer name and the matching camera and ID legend.
pub struct RenderPasses {
    pub images: BTreeMap<&'static str, Vec<u8>>,
    pub metadata: Value,
}

impl Video {
    /// Get a single layer for an agent without encoding the other four.
    pub fn pass(
        &self,
        index: usize,
        kind: &str,
        mask: &[String],
        depth_range: Option<f32>,
    ) -> Result<(Vec<u8>, Value), String> {
        if !LAYERS.contains(&kind) {
            return Err(format!("unknown video pass {kind:?}, expected {LAYERS:?}"));
        }
        if matches!(kind, "clean" | "overlay") && self.callouts.is_none() {
            return Err("clean and overlay passes require callouts".into());
        }
        if (kind != "mask" && !mask.is_empty()) || (kind != "depth" && depth_range.is_some()) {
            return Err("use mask with the mask pass and depthRange with depth".into());
        }
        let mut bundle = self.layers(index, Some(kind), mask, depth_range)?;
        let image = bundle.images.remove(kind).ok_or("missing video pass")?;
        Ok((image, bundle.metadata))
    }

    /// Render the unlabelled plate and picking map from one animated pose.
    /// The editor owns the labels, so skip tracking and overlay composition here.
    pub fn editor_frame(&self, index: usize) -> Result<RenderPasses, String> {
        self.with_frame(index, |frame| {
            let mut bundle =
                data::maps(frame, self.size, Some("parts"), &[], self.world.size, None)?;
            let mut png = Vec::new();
            frame.render(self.size)?.encode_png(&mut png, false)?;
            bundle.images.insert("clean", png);
            Ok(bundle)
        })
    }

    /// Resolve camera tracking, joint motion and lighting once for all outputs.
    pub fn passes(
        &self,
        index: usize,
        mask: &[String],
        depth_range: Option<f32>,
    ) -> Result<RenderPasses, String> {
        self.layers(index, None, mask, depth_range)
    }

    fn layers(
        &self,
        index: usize,
        kind: Option<&str>,
        mask: &[String],
        depth_range: Option<f32>,
    ) -> Result<RenderPasses, String> {
        // Never normalize independently per frame. Use the initial model scale
        // even through a cut, a tight zoom or an explosion of the assembly.
        let range = depth_range.unwrap_or(self.world.size);
        if !range.is_finite() || range <= 0. {
            return Err("depth range must be a positive finite distance in metres".into());
        }
        let mut result = self.with_frame(index, |frame| {
            let mut tracker = self.tracker(index);
            let mut bundle = data::maps(frame, self.size, kind, mask, range, tracker.as_mut())?;
            let overlay = tracker.map(Tracker::finish);
            let wants = |name| kind.is_none() || kind == Some(name);
            if wants("beauty") || wants("clean") {
                let mut plate = frame.render(self.size)?;
                if let Some(layer) = &overlay {
                    if wants("clean") {
                        let mut png = Vec::new();
                        plate.encode_png(&mut png, false)?;
                        bundle.images.insert("clean", png);
                    }
                    if wants("beauty") {
                        layer.composite(&mut plate);
                    }
                }
                if wants("beauty") {
                    let mut png = Vec::new();
                    plate.encode_png(&mut png, false)?;
                    bundle.images.insert("beauty", png);
                }
            }
            if let Some(layer) = overlay {
                if wants("overlay") {
                    let mut png = Vec::new();
                    layer.image.encode_png(&mut png, true)?;
                    bundle.images.insert("overlay", png);
                }
                bundle.metadata["callouts"] = layer.report;
            }
            Ok(bundle)
        })?;
        if let Some(t) = self.playback_time(index) {
            result.metadata["motionTimeSeconds"] = json!(t);
        }
        Ok(result)
    }
}

fn selection(world: &World, names: &[String]) -> Result<Vec<bool>, String> {
    let mut wanted = HashSet::new();
    for name in names {
        if name.trim().is_empty() || !wanted.insert(name.as_str()) {
            return Err(format!("empty or repeated mask part {name:?}"));
        }
    }
    let mut found = HashSet::new();
    let mut selected = Vec::with_capacity(world.meshes.len());
    for mesh in &world.meshes {
        let included = wanted.contains(mesh.name.as_str());
        if included && !found.insert(mesh.name.as_str()) {
            return Err(format!("ambiguous mask part {:?}", mesh.name));
        }
        selected.push(names.is_empty() || included);
    }
    for name in names {
        if !found.contains(name.as_str()) {
            return Err(format!("unknown mask part {name:?}"));
        }
    }
    Ok(selected)
}
