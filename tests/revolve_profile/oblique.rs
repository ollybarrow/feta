use super::{adopt, json, run, Session, FRAC_PI_2, TAU};
use std::f64::consts::{FRAC_1_SQRT_2 as S, SQRT_2};

#[test]
fn round_where_a_cylinder_meets_a_cone_on_a_tilted_axis() {
    let mut session = Session::default();
    let proposal = adopt(
        &mut session,
        json!({
            "name":"nose","axis":[0,1,1],"origin_mm":[3,-12,24],
            "profile_mm":[[0,0],[0,12],[8,12],[16,4],[16,0]],
            "fillets_mm":[0,0,2,0,0]
        }),
    );
    // The taper is 45 degrees. Offset the two lines by 2 mm to find the
    // centre of their tangent arc in the station-radius plane.
    let centre = 8. - 2. * (SQRT_2 - 1.);
    let mut points = vec![];
    for i in 0..17 {
        let angle = FRAC_PI_2 * (1. - (i as f64 + 0.3) / 34.);
        let z = centre + 2. * angle.cos();
        let radius = 10. + 2. * angle.sin();
        for j in 0..19 {
            let (s, c) = (TAU * (j as f64 + 0.17) / 19.).sin_cos();
            points.push([
                3. + radius * c,
                -12. + (z + radius * s) * S,
                24. + (z - radius * s) * S,
            ]);
        }
    }
    let check = run(
        &mut session,
        "measure_surface_error",
        json!({
            "name":"nose","unit":"mm","points":points,
            "tolerance":proposal["measurements"]["errorBoundMm"]
        }),
    )
    .unwrap();
    assert_eq!(check["pass"], true, "{check}");
}
