use feta::model::Mesh;

// All four test wheels use module 2 mm. Each tooth at pitch should
// span pi mm minus its half of the 0.2 mm total circular backlash.
fn pitch(mesh: &Mesh, center: [f64; 2], radius: f64) {
    use std::f64::consts::{PI, TAU};
    let bearing = 40_f64.atan2(30.);
    let phase = if mesh.name == "Driver" {
        bearing
    } else {
        bearing + PI + PI / radius
    };
    let mut flanks = vec![false; 2 * radius as usize];
    for &[x, _, z] in &mesh.positions {
        let x = f64::from(x) * 1000. - center[0];
        let z = f64::from(z) * 1000. - center[1];
        if (x.hypot(z) - radius).abs() > 0.0001 {
            continue;
        }
        let distance = (z.atan2(x) - phase) * radius;
        let arc = (distance + PI).rem_euclid(TAU) - PI;
        assert!(
            (2. * arc.abs() - (PI - 0.1)).abs() < 0.0001,
            "flank at {arc} mm"
        );
        let tooth = (distance / TAU).round().rem_euclid(radius) as usize;
        flanks[tooth * 2 + usize::from(arc > 0.)] = true;
    }
    assert!(flanks.into_iter().all(|found| found));
}

// Check radial and axial extents directly on delivered vertices, without
// using any of the reported dimensions as reference values.
pub(super) fn wheel(mesh: &Mesh, center: [f64; 2], bore: f64, tip: f64) {
    pitch(mesh, center, tip - 2.);
    let (mut inner, mut outer) = (f64::INFINITY, 0_f64);
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for &[x, y, z] in &mesh.positions {
        let r = (f64::from(x) * 1000. - center[0]).hypot(f64::from(z) * 1000. - center[1]);
        inner = inner.min(r);
        outer = outer.max(r);
        lo = lo.min(f64::from(y) * 1000.);
        hi = hi.max(f64::from(y) * 1000.);
    }
    assert!((inner - bore).abs() < 0.05, "bore radius {inner}");
    assert!((outer - tip).abs() < 0.01, "outside radius {outer}");
    assert!(
        (lo + 2.5).abs() < 0.01 && (hi - 3.5).abs() < 0.01,
        "{lo} to {hi}"
    );
}
