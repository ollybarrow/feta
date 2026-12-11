use feta::operations::Fault;
use serde::Deserialize;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Registration {
    reference: usize,
    world_anchor: [f64; 3],
    pixel_anchor: [f64; 2],
    right: [f64; 3],
    up: [f64; 3],
    pixels_per_unit: f64,
}

pub(super) struct FrozenRegistration {
    pub file: PathBuf,
    pub reference_image: PathBuf,
}

impl FrozenRegistration {
    pub fn capture(
        source: &Path,
        round: &Path,
        references: &[PathBuf],
    ) -> Result<Option<Self>, Fault> {
        let input = source.join("registration.json");
        if !input.try_exists()? {
            return Ok(None);
        }
        let metadata = fs::symlink_metadata(&input)?;
        if !metadata.is_file() || metadata.len() > 64 * 1024 {
            return Err("registration.json must be a regular JSON file within 64 KiB".into());
        }
        let bytes = fs::read(input)?;
        let reg: Registration = serde_json::from_slice(&bytes)
            .map_err(|e| format!("invalid registration.json: {e}"))?;
        let index = reg
            .reference
            .checked_sub(1)
            .and_then(|i| references.get(i))
            .ok_or("registration reference must select a supplied image, counting from 1")?;
        let norm = |v: [f64; 3]| v[0].hypot(v[1]).hypot(v[2]);
        let (right_len, up_len) = (norm(reg.right), norm(reg.up));
        let dot: f64 = reg
            .right
            .iter()
            .zip(reg.up)
            .map(|(r, u)| (r / right_len) * (u / up_len))
            .sum();
        let anchors_finite = reg
            .world_anchor
            .iter()
            .chain(&reg.pixel_anchor)
            .all(|x| x.is_finite());
        if !anchors_finite
            || !reg.pixels_per_unit.is_finite()
            || reg.pixels_per_unit <= 0.0
            || !right_len.is_finite()
            || !up_len.is_finite()
            || !dot.is_finite()
            || dot.abs() > 1e-3
        {
            return Err("registration requires finite anchors, positive pixels_per_unit, and nonzero orthogonal right and up directions".into());
        }
        let file = round.join("registration.json");
        fs::write(&file, bytes)?;
        Ok(Some(Self {
            file,
            reference_image: index.clone(),
        }))
    }
}
