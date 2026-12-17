use super::*;
use std::collections::BTreeMap;
use std::f64::consts::FRAC_PI_2;

fn parse(raw: Value) -> Result<Rules, String> {
    let indices = BTreeMap::from([("a".into(), 0), ("b".into(), 1), ("c".into(), 2)]);
    Rules::parse(raw, &indices)
}

fn assert_close(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (a, b) in actual.iter().zip(expected) {
        assert!((a - b).abs() < 1e-12, "{a} != {b}");
    }
}

#[test]
fn signed_dimensions_and_split_equations() {
    let rules = parse(json!([
        {"type":"fix","points":["a"],"at_mm":[1,4],"label":"datum"},
        {"type":"coincident","points":["a","c"]},
        {"type":"midpoint","points":["c","a","b"]},
        {"type":"delta_u","points":["b","a"],"value_mm":-3},
        {"type":"delta_v","points":["a","b"],"value_mm":4},
        {"type":"horizontal","points":["a","b"]},
        {"type":"vertical","points":["b","a"]},
        {"type":"distance","points":["a","b"],"value_mm":5},
        {"type":"on_line","points":["c","a","b"]}
    ]))
    .unwrap();
    let residuals = rules.evaluate(&[0., 0., 3., 4., 1.5, 2.]).unwrap();
    assert_close(
        &residuals,
        &[-1., -4., 1.5, 2., 0., 0., 0., 0., 4., -3., 0., 0.],
    );
    let report = rules.report(&residuals);
    assert_eq!(
        report[0],
        json!({"label":"datum","type":"fix","residual":4.,"unit":"mm"})
    );
    assert_eq!(report[1]["residual"], 2.);
    assert_eq!(report[5]["residual"], 4.);
    assert_eq!(report[6]["residual"], 3.);
}

#[test]
fn angles_wrap_and_offsets_depend_on_line_orientation() {
    let rules = parse(json!([
        {"type":"parallel","points":["a","b","b","a"]},
        {"type":"perpendicular","points":["a","c","a","b"]},
        {"type":"angle","points":["a","b","a","c"],"value_deg":-270},
        {"type":"angle","points":["a","c","a","b"],"value_deg":-90},
        {"type":"angle","points":["a","b","a","c"],"value_deg":180},
        {"type":"equal_length","points":["a","b","a","c"]},
        {"type":"point_line_distance","points":["c","a","b"],"value_mm":4},
        {"type":"point_line_distance","points":["c","b","a"],"value_mm":-4}
    ]))
    .unwrap();
    let residuals = rules.evaluate(&[0., 0., 4., 0., 0., 4.]).unwrap();
    assert_close(&residuals, &[0., 0., 0., 0., -FRAC_PI_2, 0., 0., 0.]);
    assert_eq!(rules.report(&residuals)[4]["unit"], "rad");
}

#[test]
fn analytic_rows_match_central_differences_at_shared_vertices() {
    let rules = parse(json!([
        {"type":"fix","points":["b"],"at_mm":[1,2]},
        {"type":"horizontal","points":["a","b"]},
        {"type":"vertical","points":["a","c"]},
        {"type":"coincident","points":["a","c"]},
        {"type":"distance","points":["b","c"],"value_mm":3},
        {"type":"delta_u","points":["a","b"],"value_mm":4},
        {"type":"delta_v","points":["c","a"],"value_mm":-2},
        {"type":"midpoint","points":["a","b","c"]},
        {"type":"on_line","points":["c","a","b"]},
        {"type":"point_line_distance","points":["b","c","a"],"value_mm":-0.75},
        {"type":"parallel","points":["a","b","b","c"]},
        {"type":"perpendicular","points":["a","c","a","b"]},
        {"type":"angle","points":["a","b","a","c"],"value_deg":-20},
        {"type":"equal_length","points":["a","c","b","c"]}
    ]))
    .unwrap();
    let x = [-3., 1., 2., 4., 1., -2.];
    let rows = rules.jacobian(&x).unwrap();
    assert_eq!(rows.len(), rules.evaluate(&x).unwrap().len());
    let h = 1e-5;
    for i in 0..x.len() {
        let mut trial = x;
        trial[i] += h;
        let plus = rules.evaluate(&trial).unwrap();
        trial[i] -= 2. * h;
        let minus = rules.evaluate(&trial).unwrap();
        for (k, row) in rows.iter().enumerate() {
            let slope = (plus[k] - minus[k]) / (2. * h);
            assert!(
                (slope - row[i]).abs() < 1e-8,
                "wrong derivative at [{k},{i}]"
            );
        }
    }
}

#[test]
fn short_lines_are_translation_invariant_and_cusps_have_zero_gradient() {
    let rules = parse(json!([
        {"type":"angle","points":["a","b","a","c"],"value_deg":90},
        {"type":"point_line_distance","points":["b","a","c"],"value_mm":1},
        {"type":"distance","points":["a","b"],"value_mm":1}
    ]))
    .unwrap();
    let h = 1. / 4096.;
    let x = [0., 0., h, 0., 0., h];
    let rows = rules.jacobian(&x).unwrap();
    assert_eq!(rows, rules.jacobian(&x.map(|v| v + 1e9)).unwrap());
    assert_close(&rows[0], &[1. / h, 1. / h, 0., -1. / h, -1. / h, 0.]);
    assert!(rules.jacobian(&[0.; 6]).is_err());
    assert!(rules.jacobian(&[]).is_err());
    let cusp = parse(json!([{"type":"distance","points":["a","b"],"value_mm":3}])).unwrap();
    assert_eq!(cusp.jacobian(&[0.; 6]).unwrap(), [vec![0.; 6]]);
}

#[test]
fn invalid_references_fields_and_directions_are_rejected() {
    for bad in [
        json!({"type":"distance","points":["a","b"],"value_mm":0}),
        json!({"type":"distance","points":["a","b"],"value_mm":-1}),
        json!({"type":"delta_u","points":["a","b"],"value_mm":null}),
        json!({"type":"fix","points":["a","b"],"at_mm":[0,0]}),
        json!({"type":"fix","points":["x"],"at_mm":[0,0]}),
        json!({"type":"vertical","points":["a","a"]}),
        json!({"type":"horizontal","points":["a","b"],"value_mm":1}),
        json!({"type":"parallel","points":["a","b","c","c"]}),
        json!({"type":"on_line","points":["b","a","c"],"label":""}),
    ] {
        assert!(parse(json!([bad])).is_err(), "accepted {bad}");
    }
    let line = json!({"type":"on_line","points":["a","b","c"],"label":"reference"});
    assert!(parse(json!([line, line])).is_err());
    let rules = parse(json!([line])).unwrap();
    assert!(rules.evaluate(&[0.; 6]).unwrap_err().contains("reference"));
    assert!(rules.evaluate(&[f64::NAN; 6]).is_err());
    assert!(rules.evaluate(&[]).is_err());
    assert!(parse(json!([]))
        .unwrap()
        .evaluate(&[0.; 6])
        .unwrap()
        .is_empty());
}
