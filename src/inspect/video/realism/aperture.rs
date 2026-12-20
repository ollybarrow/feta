//! Depth is measured relative to the named target. Use two tent filters and
//! keep the original coverage at every edge, including protected markings.
use super::Image;

pub(super) fn focus(image: &mut Image, depths: &[f32], pixel: f32, locked: impl Fn(usize) -> bool) {
    let w = image.w;
    let radius = |z: f32| (z.abs() / pixel - w as f32 * 0.045).max(0.) * 0.041;
    let mut temp = image.pixels.clone();
    for (stride, length) in [(1, w), (w, image.h)] {
        for (i, dst) in temp.iter_mut().enumerate() {
            let z = depths[i];
            // The background has no triangle ID or finite depth.
            if !z.is_finite() || radius(z) < 0.1 || locked(i) {
                continue;
            }
            let r = radius(z).min(22.);
            let n = r.ceil() as usize;
            let coord = (i / stride) % length;
            let mut sum = [0.; 3];
            let mut total = 0.;
            for x in coord.saturating_sub(n)..=(coord + n).min(length - 1) {
                let j = i - coord * stride + x * stride;
                // Reject samples across the focus plane or a depth discontinuity.
                if (depths[j] - z).abs() > z.abs() * 0.5 || locked(j) {
                    continue;
                }
                let weight = 1. + r - x.abs_diff(coord) as f32;
                total += weight;
                for (s, channel) in sum.iter_mut().zip(image.pixels[j]) {
                    *s += weight * channel as f32;
                }
            }
            for (out, s) in dst.iter_mut().zip(sum) {
                *out = (s / total).round() as u8;
            }
        }
        std::mem::swap(&mut image.pixels, &mut temp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn depth_controls_blur_without_moving_markings_or_silhouettes() {
        let mut image = Image::new(9, 1, [0, 0, 0, 255]);
        for x in [1, 4, 7] {
            image.pixels[x] = [255; 4];
        }
        image.pixels[8] = [0; 4];
        let mut z = [50.; 9];
        z[4] = 0.;
        z[8] = f32::NEG_INFINITY;
        focus(&mut image, &z, 1., |i| i == 7);
        assert!(image.pixels[1][0] < 255 && image.pixels[0][0] > 0);
        assert_eq!(image.pixels[4], [255; 4]);
        assert_eq!(image.pixels[7], [255; 4]);
        assert_eq!(image.pixels[6], [0, 0, 0, 255]);
        assert_eq!(image.pixels[8], [0; 4]);
    }
}
