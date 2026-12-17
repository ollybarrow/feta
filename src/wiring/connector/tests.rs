use super::*;
use crate::model::{
    generate,
    math::{dot, sub},
    valid_name,
};
use std::collections::{HashMap, HashSet};

fn sample(kind: &str) -> Connector {
    Connector {
        kind: kind.into(),
        name: "J1".into(),
        at_mm: [30., 40., 50.],
        exit: [1., 0., 0.],
        up: [0., 1., 0.],
        rows: 2,
        pitch_mm: 4.,
        pins: ["A1", "A2", "B1", "B2"].map(str::to_owned).to_vec(),
        part: None,
        color: Some("#2293BD".into()),
    }
}

#[test]
fn anchor_grid_is_centered_and_follows_the_exit_frame() {
    let (parts, pins) = build(&sample("anchor")).unwrap();
    assert!(parts.is_empty());
    assert_eq!(
        pins,
        [
            [30., 42., 52.],
            [30., 42., 48.],
            [30., 38., 52.],
            [30., 38., 48.]
        ]
    );
}

#[test]
fn rejects_incomplete_or_invalid_pin_grids() {
    let mut c = sample("plug");
    c.pins.pop();
    assert!(build(&c).is_err());
    c.rows = 0;
    assert!(build(&c).is_err());
    c.rows = 1;
    c.pitch_mm = 0.;
    assert!(build(&c).is_err());
    assert!(build(&sample("unknown")).is_err());
}

#[test]
fn every_housing_uses_named_closed_solids_behind_the_pin_plane() {
    for kind in ["plug", "socket", "header", "terminal", "splice"] {
        let mut c = sample(kind);
        c.exit = [0.6, 0., 0.8];
        let (parts, pins) = build(&c).unwrap();
        assert_eq!(parts[0].color, c.color);
        assert!(parts.len() <= 5 + 2 * pins.len());
        assert!(parts.iter().any(|p| p.name.ends_with("B2")));
        let mut names = HashSet::new();
        for part in &parts {
            assert!(valid_name(&part.name) && names.insert(&part.name));
            let mesh = generate(part).unwrap();
            for p in &mesh.positions {
                let along = dot(sub(scale(p.map(f64::from), 1000.), c.at_mm), c.exit);
                assert!(along < 1e-4, "{kind}: {}", part.name);
            }
            // Hard edges and lathe seams duplicate vertex positions.
            let mut edges = HashMap::new();
            let mut volume = 0.;
            for f in mesh.indices.as_chunks::<3>().0 {
                let [a, b, d] = f.map(|i| mesh.positions[i as usize]);
                volume += dot(a.map(f64::from), cross(b.map(f64::from), d.map(f64::from)));
                for (u, v) in [(a, b), (b, d), (d, a)] {
                    *edges
                        .entry((u.map(f32::to_bits), v.map(f32::to_bits)))
                        .or_insert(0) += 1;
                }
            }
            assert!(volume > 0., "{kind}: {}", part.name);
            for (&(a, b), &count) in &edges {
                assert_eq!(count, 1);
                assert_eq!(edges.get(&(b, a)), Some(&1), "{kind}: {}", part.name);
            }
        }
    }
}
