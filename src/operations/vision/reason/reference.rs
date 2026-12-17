//! Compare an already aligned target directly in review coordinates. Registering
//! the two silhouettes independently would hide scale and placement errors.
mod regions;
#[cfg(test)]
mod tests;

use crate::{
    model::Mesh,
    operations::vision::{
        image_fields,
        mask::{decode_image, Mask, Mode},
        raster::{Raster, EMPTY},
        Result,
    },
};
use regions::Difference;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Reference {
    image_base64: String,
    #[serde(default)]
    mode: Mode,
    threshold: Option<u8>,
    color_tolerance: Option<u8>,
    min_region_pixels: Option<usize>,
}

pub(super) fn schema() -> Value {
    let mut fields = image_fields();
    fields.as_object_mut().unwrap().remove("crop");
    fields["colorTolerance"] = json!({
        "type":"integer","minimum":0,"maximum":255,
        "description":"Optional maximum absolute difference in any RGB channel on shared foreground. Use matching lighting."
    });
    fields["minRegionPixels"] = json!({
        "type":"integer","minimum":1,"maximum":384*384,"default":1,
        "description":"Fail for any four-connected mismatch of this many pixels or more. Limited to the frame area."
    });
    json!({
        "type":"object","properties":fields,"additionalProperties":false,"required":["imageBase64"],
        "description":"An aligned square image at the same size, view, target and frame width. The comparison preserves pixel coordinates."
    })
}

pub(super) fn compare(
    input: &Reference,
    meshes: &[&Mesh],
    raster: &Raster,
    shaded: &[[u8; 4]],
) -> Result<Value> {
    let min = input.min_region_pixels.unwrap_or(1);
    let size = raster.size;
    if !(1..=size * size).contains(&min) {
        return Err("minRegionPixels must be between 1 and the frame area".into());
    }
    let image = decode_image(&input.image_base64, Some([size; 2]))?;
    let mask = Mask::segment(&image, input.mode, input.threshold, None, true)?;
    let mut errors = vec![None; size * size];
    let (mut common, mut missing, mut extra, mut appearance) = (0usize, 0, 0, 0);
    for (i, slot) in errors.iter_mut().enumerate() {
        match (mask.bits[i], raster.pixels[i] != EMPTY) {
            (false, false) => {}
            (true, false) => {
                missing += 1;
                *slot = Some(Difference::Missing);
            }
            (false, true) => {
                extra += 1;
                *slot = Some(Difference::Extra);
            }
            (true, true) => {
                common += 1;
                if input
                    .color_tolerance
                    .is_some_and(|t| (0..3).any(|k| image.pixels[i][k].abs_diff(shaded[i][k]) > t))
                {
                    appearance += 1;
                    *slot = Some(Difference::Appearance);
                }
            }
        }
    }
    let (count, regions) = regions::largest(&mut errors, meshes, raster, min);
    let union = common + missing + extra;
    let iou = if union == 0 {
        1.
    } else {
        common as f64 / union as f64
    };
    Ok(json!({
        "pass":count==0, "mode":mask.mode, "threshold":mask.threshold,
        "colorTolerance":input.color_tolerance, "minRegionPixels":min,
        "iou":iou,
        "commonPixels":common, "missingPixels":missing,
        "extraPixels":extra, "appearancePixels":appearance,
        "regionCount":count, "truncated":count>regions.len(), "regions":regions
    }))
}
