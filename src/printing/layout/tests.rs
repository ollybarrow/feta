use super::*;
use crate::model::{generate, math::dot, Part, Shape};

fn block(name: &str, center: V, size: V) -> Mesh {
    generate(&Part {
        name: name.into(),
        shape: Shape::Box { center, size },
        color: Some("#FF8822".into()),
        material: None,
    })
    .unwrap()
}

fn bounds(m: &Mesh) -> (V, V) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for [x, y, z] in &m.positions {
        for (i, value) in [*x, -z, *y]
            .map(|v| f64::from(v) * 1000.)
            .into_iter()
            .enumerate()
        {
            lo[i] = lo[i].min(value);
            hi[i] = hi[i].max(value);
        }
    }
    (lo, hi)
}

fn near(a: V, b: V) {
    assert!(sub(a, b).iter().all(|x| x.abs() < 0.0001), "{a:?} vs {b:?}");
}

#[test]
fn centred_scaled_assembly_stays_together_or_splits() {
    let base = block("base", [1., 2., -2.], [0.02; 3]);
    let cap = block("cap", [1., 2.02, -2.], [0.02; 3]);
    let mut opts = Settings {
        scale: 2.,
        ..Default::default()
    };
    let (m, layout) = arrange(&[&base, &cap], &opts).unwrap();
    assert_eq!(layout["placements"].as_array().unwrap().len(), 1);
    near(bounds(&m[0]).0, [90., 90., 0.]);
    near(bounds(&m[1]).1, [130., 130., 80.]);
    opts.separate = true;
    opts.copies = 2;
    let (parts, layout) = arrange(&[&base, &cap], &opts).unwrap();
    assert_eq!(layout["placements"].as_array().unwrap().len(), 4);
    assert_eq!(parts[0].name, "base");
    assert_eq!(parts[3].name, "cap (2)");
    for (i, part) in parts.iter().enumerate() {
        let (lo, hi) = bounds(part);
        assert!(lo[2].abs() < 1e-6);
        for previous in &parts[..i] {
            let (a, b) = bounds(previous);
            assert!((0..2).any(|k| (lo[k] - b[k]).max(a[k] - hi[k]) >= opts.gap_mm - 0.0001));
        }
    }
}

#[test]
fn signed_axes_remain_right_handed_and_keep_finish() {
    let mut block = block("tilt", [0.; 3], [0.01, 0.02, 0.03]);
    block.tangents = vec![[0., 0., 1., -1.]; block.positions.len()];
    for (a, axis) in ["x", "y", "z"].iter().enumerate() {
        for sign in ['+', '-'] {
            let opts = Settings {
                orientation: format!("{sign}{axis}"),
                ..Default::default()
            };
            let (out, _) = arrange(&[&block], &opts).unwrap();
            let m = &out[0];
            assert_eq!(m.color, block.color);
            assert!(m.tangents.iter().all(|t| t[3] == -1.));
            let index = a * 8 + if sign == '+' { 4 } else { 0 };
            assert_eq!(m.normals[index], [0., 1., 0.]);
            for face in m.indices.as_chunks::<3>().0 {
                let [p, q, r] = face.map(|i| m.positions[i as usize].map(f64::from));
                assert!(
                    dot(
                        cross(sub(q, p), sub(r, p)),
                        m.normals[face[0] as usize].map(f64::from)
                    ) > 0.
                );
            }
        }
    }
}

#[test]
fn auto_finds_a_flat_base_and_uses_a_quarter_turn_to_fit() {
    let block = block("plate", [0.; 3], [0.01, 0.08, 0.04]);
    let opts = Settings {
        orientation: "auto".into(),
        bed_mm: [50., 90., 20.],
        ..Default::default()
    };
    let (out, placement) = arrange(&[&block], &opts).unwrap();
    let info = &placement["placements"][0];
    assert_eq!(info["up"], "+x");
    assert_eq!(info["turn_deg"], 90);
    assert!((info["contact_mm2"].as_f64().unwrap() - 3200.).abs() < 0.001);
    near(bounds(&out[0]).0, [5., 5., 0.]);
    near(bounds(&out[0]).1, [45., 85., 10.]);
    assert!(arrange(
        &[&block],
        &Settings {
            orientation: "keep".into(),
            ..opts
        }
    )
    .is_err());
}

#[test]
fn overhang_cost_can_select_an_inverted_build() {
    let foot = block("stem", [0.; 3], [0.01, 0.02, 0.01]);
    let top = block("top", [0., 0.015, 0.], [0.05, 0.01, 0.05]);
    let (_, info) = arrange(
        &[&foot, &top],
        &Settings {
            orientation: "auto".into(),
            ..Default::default()
        },
    )
    .unwrap();
    let p = &info["placements"][0];
    assert_eq!(p["up"], "-y");
    assert!(p["overhang_mm2"].as_f64().unwrap() < 101.);
}

#[test]
fn exact_fit_copies_require_the_requested_clearance() {
    let block = block("plate", [0.; 3], [0.04, 0.01, 0.02]);
    let mut opts = Settings {
        bed_mm: [50., 52., 10.],
        copies: 2,
        gap_mm: 2.,
        ..Default::default()
    };
    let (placed, _) = arrange(&[&block], &opts).unwrap();
    near(bounds(&placed[0]).0, [5., 5., 0.]);
    near(bounds(&placed[1]).1, [45., 47., 10.]);
    opts.gap_mm = 3.;
    assert!(arrange(&[&block], &opts).is_err());
    opts.copies = usize::MAX;
    assert!(arrange(&[&block], &opts).unwrap_err().contains("512"));
}

#[test]
fn separate_parts_turn_to_share_a_bed_with_brims() {
    let a = block("a", [0.; 3], [0.035, 0.01, 0.020]);
    let b = block("b", [0.; 3], [0.020, 0.01, 0.035]);
    let mut opts = Settings {
        bed_mm: [47., 56., 10.],
        gap_mm: 2.,
        brim_mm: 1.,
        separate: true,
        ..Default::default()
    };
    let (out, info) = arrange(&[&a, &b], &opts).unwrap();
    assert_eq!(info["effective_margin_mm"], 6.);
    assert_eq!(info["effective_gap_mm"], 4.);
    assert_eq!(info["placements"][1]["turn_deg"], 90);
    near(bounds(&out[0]).0, [6., 6., 0.]);
    near(bounds(&out[1]).1, [41., 50., 10.]);
    opts.brim_mm = 1.1;
    assert!(arrange(&[&a, &b], &opts).is_err());
}

#[test]
fn copies_avoid_name_collisions_and_preserve_utf8() {
    let a = block("a", [0.; 3], [0.005; 3]);
    let b = block("a (2)", [0.; 3], [0.005; 3]);
    let c = block(&"é".repeat(64), [0.; 3], [0.005; 3]);
    let (placed, _) = arrange(
        &[&a, &b, &c],
        &Settings {
            copies: 2,
            ..Default::default()
        },
    )
    .unwrap();
    let names: HashSet<_> = placed.iter().map(|m| &m.name).collect();
    assert_eq!(names.len(), 6);
    assert!(names.iter().all(|n| crate::model::valid_name(n)));
}
