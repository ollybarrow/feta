use super::super::{mask::Mask, raster::Raster};
use super::{Reference, Result, Review};
use serde_json::{json, Value};

pub(super) struct Check {
    pixels: Vec<bool>,
    min_iou: f64,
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
    pub(super) fn compare(&self, r: &Raster) -> Value {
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

    pub(super) fn add_references(
        &mut self,
        views: &[String],
        references: Vec<Reference>,
    ) -> Result<()> {
        if references.len() > views.len() {
            return Err("only one reference per view".into());
        }
        for reference in references {
            let min_iou = reference.min_iou.unwrap_or(0.85);
            if !views.contains(&reference.view)
                || self.checks.contains_key(&reference.view)
                || !(0.0..=1.).contains(&min_iou)
            {
                return Err(
                    "invalid minIoU, duplicate reference or reference outside selected views"
                        .into(),
                );
            }
            let mask = reference.image.decode()?;
            if let Some(width) = reference.width_mm {
                self.calibrate(&reference.view, width, &mask)?;
            }
            let pixels = normalized(&mask.bits, mask.width, self.size);
            if !pixels.contains(&true) {
                return Err("reference vanishes at the requested resolution".into());
            }
            self.checks
                .insert(reference.view, Check { pixels, min_iou });
        }
        Ok(())
    }
}
