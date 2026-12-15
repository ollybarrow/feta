//! Straight cable tray. Three separate boxes keep the open channel available
//! to the same world-aligned clearance checks used for scene parts.
use super::spec::{point, range};
use crate::model::{
    math::{add, cross, dot, scale, sub, unit, V},
    parse_color, Part, Shape,
};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Tray {
    pub name: String,
    start_mm: V,
    end_mm: V,
    up: Option<V>,
    width_mm: f64,
    height_mm: f64,
    wall_mm: f64,
    color: Option<String>,
}

fn direction(v: V, label: &str) -> Result<V, String> {
    unit(v)
        .filter(|_| v.into_iter().filter(|x| *x != 0.).count() == 1)
        .ok_or_else(|| format!("tray {label} must follow a single X, Y or Z axis"))
}

pub(super) fn build(tray: &Tray) -> Result<(Vec<Part>, Value), String> {
    let color = tray.color.as_deref().unwrap_or("#8092A8");
    parse_color(Some(color))?;
    point(tray.start_mm)?;
    point(tray.end_mm)?;
    let delta = sub(tray.end_mm, tray.start_mm);
    let axis = direction(delta, "from start_mm to end_mm")?;
    let default_up = if axis[1] == 0. {
        [0., 1., 0.]
    } else {
        [0., 0., 1.]
    };
    let up = direction(tray.up.unwrap_or(default_up), "up")?;
    if dot(axis, up) != 0. {
        return Err("tray up must be perpendicular to the run".into());
    }
    let right = cross(up, axis);
    let length = range(dot(delta, axis), 0.1, 10_000_000., "length_mm")?;
    let width = range(tray.width_mm, 0.1, 100_000., "width_mm")?;
    let height = range(tray.height_mm, 0.1, 100_000., "height_mm")?;
    let wall = range(tray.wall_mm, 0.05, 10_000., "wall_mm")?;
    let inner_width = width - 2. * wall;
    let depth = height - wall;
    if inner_width + 1e-10 < 0.1 || depth + 1e-10 < 0.1 {
        return Err("tray wall_mm must leave at least 0.1 mm inside width and depth".into());
    }

    // The endpoints are the centres of the outer end rectangles. The floor
    // spans the full width. Each side stands on its top face without overlap.
    let centre = scale(add(tray.start_mm, tray.end_mm), 0.5);
    let across = |x, y| add(scale(right, x), scale(up, y));
    let size = |w, h| add(delta, across(w, h)).map(f64::abs);
    let half = scale(size(width, height), 0.5);
    point(add(centre, half))?;
    point(sub(centre, half))?;
    let piece = |suffix: &str, x, y, w, h| Part {
        name: format!("{} · {suffix}", tray.name),
        color: Some(color.into()),
        material: None,
        shape: Shape::Box {
            center: scale(add(centre, across(x, y)), 0.001),
            size: scale(size(w, h), 0.001),
        },
    };
    let offset = (width - wall) * 0.5;
    let parts = vec![
        piece("floor", 0., -depth * 0.5, width, wall),
        piece("left", -offset, wall * 0.5, wall, depth),
        piece("right", offset, wall * 0.5, wall, depth),
    ];
    let report = json!({
        "name": tray.name, "color": color, "start_mm": tray.start_mm,
        "end_mm": tray.end_mm, "up": up, "length_mm": length,
        "width_mm": width, "height_mm": height, "wall_mm": wall,
        "inner_width_mm": inner_width, "depth_mm": depth,
    });
    Ok((parts, report))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::generate,
        wiring::clearance::{check, Cable},
    };

    fn sample() -> Value {
        json!({
            "name":"Track","start_mm":[0,0,0],"end_mm":[70,0,0],
            "width_mm":16,"height_mm":10,"wall_mm":1
        })
    }

    #[test]
    fn floor_and_walls_leave_the_top_and_both_ends_open() {
        let (parts, report) = build(&serde_json::from_value(sample()).unwrap()).unwrap();
        assert_eq!(report["inner_width_mm"], 14.);
        assert_eq!(report["depth_mm"], 9.);
        assert_eq!(report["length_mm"], 70.);
        assert_eq!(parts.len(), 3);
        let meshes = parts
            .iter()
            .map(|p| generate(p).unwrap())
            .collect::<Vec<_>>();
        let obstacles = meshes.iter().collect::<Vec<_>>();
        let clear = |points: &[V]| {
            let cable = Cable {
                name: "lead",
                points,
                radius: 1.,
                ignore: &[],
            };
            check(&[cable], &obstacles, 1.).is_empty()
        };
        assert!(clear(&[[-10., -2., 5.], [80., -2., 5.]]));
        assert!(clear(&[[35., 0., 0.], [35., 20., 0.]]));
        for end in [[35., -3., 0.], [35., 0., 6.], [35., 0., -6.]] {
            assert!(!clear(&[[35., 0., 0.], end]));
        }
    }

    #[test]
    fn reversed_vertical_and_sideways_runs_orient_the_floor() {
        for (end, hint, up) in [
            ([0., -70., 0.], None, [0., 0., 1.]),
            ([0., 0., 70.], Some([-2., 0., 0.]), [-1., 0., 0.]),
            ([-70., 0., 0.], None, [0., 1., 0.]),
        ] {
            let tray = Tray {
                end_mm: end,
                up: hint,
                ..serde_json::from_value(sample()).unwrap()
            };
            let (parts, report) = build(&tray).unwrap();
            assert_eq!(report["up"], json!(up));
            let Shape::Box { center, size } = parts[0].shape else {
                panic!("expected box")
            };
            let expected = sub(scale(end, 0.5), scale(up, 4.5));
            let error = sub(scale(center, 1000.), expected);
            assert!(dot(error, error) < 1e-18);
            assert_eq!(dot(size, up).abs(), 0.001);
        }
    }

    #[test]
    fn rejects_invalid_frames_thickness_and_extents() {
        for (key, value) in [
            ("end_mm", json!([0, 0, 0])),
            ("end_mm", json!([2, 3, 0])),
            ("up", json!([0, 0, 0])),
            ("up", json!([1, 0, 0])),
            ("up", json!([0, 1, -1])),
            ("wall_mm", json!(0)),
            ("wall_mm", json!(8)),
            ("height_mm", json!(1)),
            ("width_mm", json!(1e9)),
            ("color", json!("bad")),
        ] {
            let mut invalid = sample();
            invalid[key] = value;
            assert!(build(&serde_json::from_value(invalid).unwrap()).is_err());
        }
        let mut invalid = sample();
        invalid["start_mm"] = json!([0, 1e7, 0]);
        invalid["end_mm"] = json!([70, 1e7, 0]);
        assert!(build(&serde_json::from_value(invalid).unwrap()).is_err());
        let mut invalid = sample();
        invalid["walls_mm"] = json!(5);
        assert!(serde_json::from_value::<Tray>(invalid).is_err());
    }
}
