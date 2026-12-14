//! A tie encloses the actual wire envelopes across its full width. Dimensions
//! here are millimetres, converted to metres when creating editable sections.
use super::spec::{range, Tie};
use crate::model::{
    math::{add, cross, dot, scale, sub, unit, V},
    parse_color, Part, Sections, Shape,
};
use serde_json::{json, Value};
use std::{collections::HashSet, f64::consts::TAU};

type Route<'a> = (&'a str, &'a [V], f64);
const SIDES: usize = 32;

fn length(v: V) -> f64 {
    dot(v, v).sqrt()
}

fn station(path: &[V], at: f64) -> Result<(V, V), String> {
    let mut distance = at
        * path
            .windows(2)
            .map(|p| length(sub(p[1], p[0])))
            .sum::<f64>();
    for p in path.windows(2) {
        let segment = sub(p[1], p[0]);
        let size = length(segment);
        if distance <= size {
            let axis = unit(segment).ok_or("degenerate tie segment")?;
            return Ok((add(p[0], scale(axis, distance)), axis));
        }
        distance -= size;
    }
    Err("invalid tie station".into())
}

struct Band {
    origin: V,
    axis: V,
    half: f64,
    normal: [V; SIDES],
    reach: [f64; SIDES],
}

impl Band {
    fn new(origin: V, axis: V, width: f64) -> Self {
        let up = if axis[1].abs() < 0.99 {
            [0., 1., 0.]
        } else {
            [0., 0., 1.]
        };
        let right = unit(cross(up, axis)).unwrap();
        let top = cross(axis, right);
        Self {
            origin,
            axis,
            half: width * 0.5,
            normal: std::array::from_fn(|i| {
                let (s, c) = (i as f64 * TAU / SIDES as f64).sin_cos();
                sub(scale(top, c), scale(right, s))
            }),
            reach: [f64::NEG_INFINITY; SIDES],
        }
    }

    fn enclose(&mut self, (name, path, radius): Route<'_>) -> Result<(), String> {
        let z = |p| dot(sub(p, self.origin), self.axis);
        let Some((&start, &end)) = path.first().zip(path.last()) else {
            return Err(format!("empty route for {name:?}"));
        };
        if z(start).abs() <= self.half || z(end).abs() <= self.half || z(start) * z(end) >= 0. {
            return Err(format!(
                "wire {name:?} must cross the full tie width away from either endpoint"
            ));
        }
        let sign = z(end).signum();
        for p in path.windows(2) {
            let (a, b) = (sign * z(p[0]), sign * z(p[1]));
            if a.min(b) >= self.half || a.max(b) <= -self.half {
                continue;
            }
            let d = sub(p[1], p[0]);
            let cos = (b - a) / length(d);
            if !(0.8660254..=1.000001).contains(&cos) {
                return Err(format!(
                    "wire {name:?} must cross the tie once and within 30 degrees of its axis"
                ));
            }
            // Enclose each projected ellipse by its major radius and clip
            // each centreline segment at both edges of the band.
            let clipped = |h: f64| {
                sub(
                    add(p[0], scale(d, ((h - a) / (b - a)).clamp(0., 1.))),
                    self.origin,
                )
            };
            let (first, last) = (clipped(-self.half), clipped(self.half));
            for (&n, r) in self.normal.iter().zip(&mut self.reach) {
                *r = r.max(dot(n, first).max(dot(n, last)) + radius / cos + 0.05);
            }
        }
        Ok(())
    }

    // Adjacent supporting lines bound a convex polygon. Offsetting all lines
    // equally gives the same strap thickness around long runs and tight bends.
    fn corner(&self, i: usize, offset: f64) -> V {
        let j = (i + 1) % SIDES;
        let n = self.normal[i];
        let (s, c) = (TAU / SIDES as f64).sin_cos();
        let d = self.reach[i] + offset;
        let shift = (self.reach[j] + offset - d * c) / s;
        add(
            self.origin,
            add(scale(n, d), scale(cross(self.axis, n), shift)),
        )
    }

    fn point(&self, p: V, z: f64) -> V {
        scale(add(p, scale(self.axis, z)), 0.001)
    }

    fn strap(&self, thick: f64) -> Shape {
        let sections = (0..=SIDES)
            .map(|i| {
                let inner = self.corner(i % SIDES, 0.);
                let outer = self.corner(i % SIDES, thick);
                vec![
                    self.point(inner, -self.half),
                    self.point(inner, self.half),
                    self.point(outer, self.half),
                    self.point(outer, -self.half),
                ]
            })
            .collect();
        // The identical start and end sections close the loop.
        loft(sections, false)
    }

    fn latch(&self, thick: f64) -> Shape {
        let mid = scale(
            add(self.corner(0, thick), self.corner(SIDES - 1, thick)),
            0.5,
        );
        let up = self.normal[0];
        let right = cross(up, self.axis);
        let base = sub(mid, scale(up, thick * 0.35));
        let h = self.half;
        let profile = [
            [-h, 0.],
            [h, 0.],
            [h, h * 0.75],
            [h * 0.65, h * 1.1],
            [-h * 0.65, h * 1.1],
            [-h, h * 0.75],
        ];
        let sections = [-h * 1.35, h * 1.35]
            .into_iter()
            .map(|z| {
                profile
                    .map(|[x, y]| self.point(add(base, add(scale(right, x), scale(up, y))), z))
                    .to_vec()
            })
            .collect();
        loft(sections, true)
    }
}

fn loft(sections: Vec<Vec<V>>, capped: bool) -> Shape {
    Shape::SectionLoft(Sections {
        sections,
        cap_start: capped,
        cap_end: capped,
        flat_sides: true,
    })
}

pub(super) fn build(tie: &Tie, routes: &[Route<'_>]) -> Result<(Vec<Part>, Value), String> {
    if tie.wires.len() < 2 || tie.wires.len() > routes.len() {
        return Err("a tie requires two or more distinct wires from this plan".into());
    }
    if !(0. < tie.at && tie.at < 1.) {
        return Err("tie at must be a fraction strictly between 0 and 1".into());
    }
    let color = tie.color.as_deref().unwrap_or("#252C36");
    parse_color(Some(color))?;
    let width = range(tie.width_mm.unwrap_or(2.5), 0.5, 50., "width_mm")?;
    let thick = (width * 0.16).clamp(0.18, 1.6);
    let mut seen = HashSet::new();
    let mut selected = Vec::new();
    for wire in &tie.wires {
        if !seen.insert(wire) {
            return Err(format!("repeated wire {wire:?} in tie"));
        }
        selected.push(
            *routes
                .iter()
                .find(|r| r.0 == wire)
                .ok_or_else(|| format!("unknown tie wire {wire:?}"))?,
        );
    }
    let (origin, axis) = station(selected[0].1, tie.at)?;
    let mut band = Band::new(origin, axis, width);
    for route in selected {
        band.enclose(route)?;
    }
    let mut center = [0.; 3];
    let mut perimeter = 0.;
    for i in 0..SIDES {
        let p = band.corner(i, thick * 0.5);
        center = add(center, scale(p, 1. / SIDES as f64));
        perimeter += length(sub(p, band.corner((i + 1) % SIDES, thick * 0.5)));
    }
    let part = |suffix: &str, shape| Part {
        name: format!("{} · {suffix}", tie.name),
        color: Some(color.into()),
        material: None,
        shape,
    };
    let parts = vec![
        part("band", band.strap(thick)),
        part("latch", band.latch(thick)),
    ];
    Ok((
        parts,
        json!({"name":tie.name,"wires":tie.wires,"center_mm":center,
        "width_mm":width,"length_mm":perimeter,"color":color}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{exchange::Format, model::generate};

    fn tie() -> Tie {
        Tie {
            name: "T1".into(),
            wires: vec!["signal".into(), "return".into()],
            at: 0.25,
            color: None,
            width_mm: None,
        }
    }

    #[test]
    fn reversed_polarity_stadium_is_closed_and_lengths_follow_arclength() {
        let a = [[0., 0., 0.], [3., 0., 0.], [40., 0., 0.]];
        let b = [[40., 0., 5.], [0., 0., 5.]];
        let (parts, report) = build(&tie(), &[("signal", &a, 1.), ("return", &b, 1.)]).unwrap();
        let center: V = serde_json::from_value(report["center_mm"].clone()).unwrap();
        assert!(length(sub(center, [10., 0., 2.5])) < 1e-9);
        let expected = 10. + TAU * 1.25;
        assert!((report["length_mm"].as_f64().unwrap() - expected).abs() < 0.04);
        assert_eq!(parts.len(), 2);
        let meshes = parts
            .iter()
            .map(|p| generate(p).unwrap())
            .collect::<Vec<_>>();
        Format::Step
            .encode(&meshes.iter().collect::<Vec<_>>())
            .unwrap();
    }

    #[test]
    fn vertical_axis_and_mixed_sizes() {
        let a = [[0., 0., 0.], [0., 40., 0.]];
        let b = [[0., 0., 4.], [0., 10., 4.], [0., 40., 3.]];
        let (parts, report) = build(&tie(), &[("signal", &a, 0.5), ("return", &b, 1.2)]).unwrap();
        assert!(report["center_mm"][2].as_f64().unwrap() > 2.);
        for p in &parts {
            generate(p).unwrap();
        }
    }

    #[test]
    fn requires_distinct_named_wires_and_a_single_parallel_pass() {
        let a = [[0., 0., 0.], [40., 0., 0.]];
        let test =
            |t: &Tie, b: &[V]| build(t, &[("signal", &a, 1.), ("return", b, 1.)]).unwrap_err();
        for at in [0., 0.01, 1., 2.] {
            test(&Tie { at, ..tie() }, &a);
        }
        let mut t = tie();
        t.wires[1] = "signal".into();
        assert!(test(&t, &a).contains("repeated"));
        t.wires[1] = "unknown".into();
        assert!(test(&t, &a).contains("unknown"));
        test(&tie(), &[[0., 0., 1.], [10., 0., 1.]]);
        test(&tie(), &[[0., 0., 1.], [40., 0., 50.]]);
        test(
            &tie(),
            &[[0., 0., 1.], [40., 0., 1.], [0., 0., 2.], [40., 0., 2.]],
        );
    }
}
