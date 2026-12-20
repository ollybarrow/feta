use super::V;
// Adjacent translucent triangles must cover their shared edge exactly once.
// Edge functions relative to the sample have opposite signs in the two
// triangles. For a tie, assign the edge to just one direction of traversal.
fn half_open(p: [V; 3], x: i32, y: i32, positive: bool) -> bool {
    let [a, b, c] = p.map(|v| {
        (
            f64::from(v.0) - (f64::from(x) + 0.5),
            f64::from(v.1) - (f64::from(y) + 0.5),
        )
    });
    [(a, b), (b, c), (c, a)].into_iter().all(|(s, e)| {
        let edge = s.0 * e.1 - s.1 * e.0;
        let inside = if edge == 0. { s < e } else { edge > 0. };
        inside == positive
    })
}

pub(super) fn raster<F: FnMut(usize, f32, [f32; 3])>(
    p: [V; 3],
    w: usize,
    h: usize,
    blend: bool,
    mut put: F,
) {
    let [a, b, c] = p;
    let ab = b - a;
    let ac = c - a;
    let area = ab.0 * ac.1 - ab.1 * ac.0;
    if !area.is_finite() || area.abs() < 1e-7 {
        return;
    }
    let (x0, x1, y0, y1) = (
        (a.0.min(b.0).min(c.0) - 0.5).ceil().max(0.) as i32,
        (a.0.max(b.0).max(c.0) - 0.5).floor().min(w as f32 - 1.) as i32,
        (a.1.min(b.1).min(c.1) - 0.5).ceil().max(0.) as i32,
        (a.1.max(b.1).max(c.1) - 0.5).floor().min(h as f32 - 1.) as i32,
    );
    if x1 < x0 || y1 < y0 {
        return;
    }
    let inv = 1. / area;
    let dx = x0 as f32 + 0.5 - a.0;
    let db = ac.1 * inv;
    let dc = -ab.1 * inv;
    for y in y0..=y1 {
        let dy = y as f32 + 0.5 - a.1;
        let mut wb = (dx * ac.1 - dy * ac.0) * inv;
        let mut wc = (ab.0 * dy - ab.1 * dx) * inv;
        let row = y as usize * w;
        for x in x0..=x1 {
            let pixel = row + x as usize;
            let wa = 1. - wb - wc;
            let covered = if blend {
                half_open(p, x, y, area > 0.)
            } else {
                wa >= -1e-6 && wb >= -1e-6 && wc >= -1e-6
            };
            if covered {
                put(pixel, a.2 + wb * ab.2 + wc * ac.2, [wa, wb, wc])
            }
            wb += db;
            wc += dc;
        }
    }
}
