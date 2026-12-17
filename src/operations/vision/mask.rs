use super::{Fault, Result};
use crate::inspect::image::Image;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};

#[derive(Default, Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Mode {
    #[default]
    Auto,
    Alpha,
    Dark,
    Light,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Source {
    image_base64: String,
    #[serde(default)]
    mode: Mode,
    threshold: Option<u8>,
    crop: Option<[usize; 4]>,
}

pub(super) struct Mask {
    pub width: usize,
    pub height: usize,
    pub bits: Vec<bool>,
    pub mode: Mode,
    pub threshold: u8,
    pub bounds: [usize; 4],
    pub border: bool,
}

impl Source {
    pub fn decode(&self) -> Result<Mask> {
        let image = decode_image(&self.image_base64, None)?;
        Mask::segment(&image, self.mode, self.threshold, self.crop, false)
    }
}

pub(super) fn decode_image(encoded: &str, expected: Option<[usize; 2]>) -> Result<Image> {
    let data = STANDARD
        .decode(encoded)
        .map_err(|_| "invalid base64 image")?;
    Ok(Image::decode_sized(&data, expected)?)
}

impl Mask {
    pub(super) fn segment(
        image: &Image,
        mut mode: Mode,
        threshold: Option<u8>,
        crop: Option<[usize; 4]>,
        allow_uniform_alpha: bool,
    ) -> Result<Self> {
        let [left, top, w, h] = crop.unwrap_or([0, 0, image.w, image.h]);
        if w < 2
            || h < 2
            || left.saturating_add(w) > image.w
            || top.saturating_add(h) > image.h
            || w * h > 4_194_304
        {
            return Err("crop must fit inside the image, each dimension ≥2 and at most 4,194,304 pixels total".into());
        }
        let pixels = image
            .pixels
            .chunks_exact(image.w)
            .skip(top)
            .take(h)
            .flat_map(|row| row[left..left + w].iter().copied());
        if mode == Mode::Auto && pixels.clone().any(|p| p[3] < 128) {
            mode = Mode::Alpha;
        }
        let values: Vec<u8> = pixels
            .map(|[r, g, b, a]| {
                if mode == Mode::Alpha {
                    return a;
                }
                // Flatten transparent ink over white before thresholding brightness.
                let luma = (77 * u32::from(r) + 150 * u32::from(g) + 29 * u32::from(b) + 128) / 256;
                (255 - (255 - luma) * u32::from(a) / 255) as u8
            })
            .collect();
        let low = *values.iter().min().unwrap();
        let high = *values.iter().max().unwrap();
        // Aligned comparisons can use a fully covered or blank alpha mask.
        // Tracing and normalized comparisons still need a measurable outline.
        let uniform_valid = allow_uniform_alpha && mode == Mode::Alpha;
        if low == high && !uniform_valid {
            return Err("uniform image has no measurable silhouette".into());
        }
        let threshold = threshold.unwrap_or_else(|| {
            if mode == Mode::Alpha {
                128
            } else {
                (u16::from(low) + u16::from(high)).div_ceil(2) as u8
            }
        });
        if mode == Mode::Auto {
            let mut bright = 0;
            for x in 0..w {
                bright += usize::from(values[x] >= threshold)
                    + usize::from(values[(h - 1) * w + x] >= threshold);
            }
            for y in 1..h - 1 {
                bright += usize::from(values[y * w] >= threshold)
                    + usize::from(values[(y + 1) * w - 1] >= threshold);
            }
            mode = if bright >= w + h - 2 {
                Mode::Dark
            } else {
                Mode::Light
            };
        }
        let mut bounds = [w, h, 0, 0];
        let mut count = 0;
        let bits = values
            .into_iter()
            .enumerate()
            .map(|(i, v)| {
                let inside = if mode == Mode::Dark {
                    v < threshold
                } else {
                    v >= threshold
                };
                if inside {
                    let (x, y) = (i % w, i / w);
                    bounds[0] = bounds[0].min(x);
                    bounds[1] = bounds[1].min(y);
                    bounds[2] = bounds[2].max(x + 1);
                    bounds[3] = bounds[3].max(y + 1);
                    count += 1;
                }
                inside
            })
            .collect();
        if (count == 0 || count == w * h) && !uniform_valid {
            return Err(Fault::from(
                "threshold must separate foreground and background",
            ));
        }
        let border = bounds[0] == 0 || bounds[1] == 0 || bounds[2] == w || bounds[3] == h;
        if count == 0 {
            bounds = [0; 4];
        }
        Ok(Mask {
            width: w,
            height: h,
            bits,
            mode,
            threshold,
            bounds,
            border,
        })
    }
}
