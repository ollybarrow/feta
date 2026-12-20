use super::{Image, Transfer};

#[test]
fn learns_distinct_families_across_resolutions_and_excludes_background() {
    let mut s = Image::new(32, 16, [0; 4]);
    let mut r = Image::new(64, 32, [255; 4]);
    for y in 0..16 {
        for x in 8..24 {
            let (source, target) = if x < 16 {
                ([160, 64, 32, 255], [180, 70, 30, 255])
            } else {
                ([32, 64, 160, 255], [12, 56, 170, 255])
            };
            s.pixels[y * 32 + x] = source;
            for dy in 0..2 {
                let i = (2 * y + dy) * 64 + 2 * x;
                r.pixels[i..i + 2].fill(target);
            }
        }
    }
    let t = Transfer::learn(&s, &r).unwrap();
    assert_eq!(t.apply([160, 64, 32, 73]), [180, 70, 30, 73]);
    assert_eq!(t.apply([32, 64, 160, 255]), [12, 56, 170, 255]);
    assert_eq!(t.apply([32, 64, 160, 0]), [32, 64, 160, 0]);
    let report = t.report();
    assert_eq!(report["samples"], 256);
    assert_eq!(report["inliers"], 256);
    assert_eq!(report["meanAbsoluteErrorAfter"], 0.);
}

#[test]
fn suppresses_glare_and_limits_shift_without_color_steps_at_bin_edges() {
    let mut s = Image::new(32, 32, [32, 64, 64, 255]);
    let mut r = Image::new(32, 32, [92, 64, 64, 255]);
    s.pixels[512..].fill([192, 32, 32, 255]);
    r.pixels[512..].fill([255, 32, 32, 255]);
    r.pixels[240..272].fill([255; 4]);
    r.pixels[700..790].fill([160, 32, 32, 255]);
    let t = Transfer::learn(&s, &r).unwrap();
    assert!(t.report()["inlierFraction"].as_f64().unwrap() < 1.);
    assert_eq!(t.apply([32, 64, 64, 255])[0], 80);
    for v in 191..=193 {
        assert_eq!(t.apply([v, 32, 32, 255])[0], v + 48);
    }
}

#[test]
fn rejects_empty_transparent_wrong_aspect_and_spatially_reversed_pairs() {
    let dark = [64, 32, 32, 255];
    let light = [144, 72, 72, 255];
    let mut s = Image::new(32, 32, dark);
    s.pixels[512..].fill(light);
    let mut r = Image::new(32, 32, light);
    r.pixels[512..].fill(dark);
    assert!(Transfer::learn(&s, &r).is_err());
    assert!(Transfer::learn(&s, &Image::new(34, 32, dark)).is_err());
    let blank = Image::new(32, 32, [0; 4]);
    assert!(Transfer::learn(&blank, &r).is_err());
    assert!(Transfer::learn(&s, &blank).is_err());
}

#[test]
fn identity_matches_every_channel_including_edge_values() {
    let mut s = Image::new(32, 8, [0; 4]);
    for (v, p) in (0..=255).zip(&mut s.pixels) {
        *p = [v, 255 - v, v / 2, 255];
    }
    let t = Transfer::learn(&s, &s).unwrap();
    for p in s.pixels {
        assert_eq!(t.apply(p), p);
    }
}
