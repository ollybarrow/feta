//! Dimensioned sketch generators. Native circles stay analytic. Curved sections
//! use explicit chords so the editable sketch agrees with the measured outline.
use super::{tool, Fault};
use crate::session::Session;
use serde_json::{json, Value};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

type Point = [f64; 2];

struct Spec {
    name: &'static str,
    description: &'static str,
    dimensions: &'static [(&'static str, f64)],
    build: fn(&Value) -> Result<Sketch, Fault>,
}

// Keep the schema, example and geometry together. Every named dimension is
// required and checked before a builder can consume it.
macro_rules! profile {
    ($name:ident($($dim:ident = $example:literal),+ $(,)?), $description:literal, $body:block) => {
        Spec {
            name: concat!("profile_", stringify!($name)),
            description: $description,
            dimensions: &[$((stringify!($dim), $example as f64)),+],
            build: |args| {
                $(let $dim = dimension(args, stringify!($dim))?;)+
                $body
            },
        }
    };
}

mod contours;
mod patterns;
mod sections;

fn specs() -> impl Iterator<Item = &'static Spec> {
    sections::TOOLS
        .iter()
        .chain(contours::TOOLS)
        .chain(patterns::TOOLS)
}

const ARC_STEPS: f64 = 72.;

fn count_range(name: &str) -> Option<(u64, u64)> {
    Some(match name {
        "sides" => (3, 256),
        "fins" => (2, 128),
        "fingers" => (1, 127),
        "spokes" => (3, 32),
        "teeth" => (18, 64),
        "rack_teeth" => (1, 128),
        "turns" => (1, 8),
        "rows" | "columns" => (1, 16),
        _ => return None,
    })
}

fn length_or_angle_range(name: &str) -> (f64, f64) {
    match name {
        "spoke_angle_deg" => (0.1, 120.),
        "sweep_deg" => (1., 359.),
        _ => (0.001, 1_000_000.),
    }
}

fn dimension(args: &Value, name: &str) -> Result<f64, Fault> {
    if let Some((lo, hi)) = count_range(name) {
        let count = args[name]
            .as_u64()
            .filter(|x| (lo..=hi).contains(x))
            .ok_or_else(|| format!("{name} must be an integer from {lo} to {hi}"))?;
        Ok(count as f64)
    } else {
        let (lo, hi) = length_or_angle_range(name);
        Ok(args[name]
            .as_f64()
            .filter(|x| (lo..=hi).contains(x))
            .ok_or_else(|| format!("{name} must be a number from {lo} to {hi}"))?)
    }
}

pub(super) fn descriptors() -> Vec<Value> {
    specs()
        .map(|spec| {
            let mut properties = json!({
                "design":{"type":"object","description":"Optional CAD design to append to."},
                "id":{"type":"string","default":"outline","description":"New sketch ID."},
                "plane":{"type":"string","enum":["xy","xz","yz"],"default":"xy"},
                "origin_mm":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"number"}}
            });
            let mut example = json!({});
            let mut required = Vec::new();
            for &(name, value) in spec.dimensions {
                if let Some((lo, hi)) = count_range(name) {
                    properties[name] = json!({"type":"integer","minimum":lo,"maximum":hi});
                    example[name] = json!(value as u64);
                } else {
                    let (lo, hi) = length_or_angle_range(name);
                    properties[name] = json!({"type":"number","minimum":lo,"maximum":hi});
                    example[name] = json!(value);
                }
                required.push(name);
            }
            let description = format!(
                "{} Returns a CAD sketch, design and measurements in mm.",
                spec.description
            );
            let mut row = tool(spec.name, &description, properties, &required);
            row["inputSchema"]["examples"] = json!([example]);
            row
        })
        .collect()
}

pub(super) fn run(s: &Session, op: &str, mut args: Value) -> Result<Value, Fault> {
    let spec = specs().find(|d| d.name == op).ok_or("unknown profile")?;
    // A recipe must replay without any parameters from an appended design.
    if let Some(v) = args.get("origin_mm") {
        serde_json::from_value::<[f64; 3]>(v.clone())
            .map_err(|_| "origin_mm must be three XYZ numbers")?;
    }
    let sketch = (spec.build)(&args)?;
    let (mut area, mut perimeter) = sketch.outline.measure()?;
    for hole in &sketch.holes {
        let (cut, length) = hole.measure()?;
        area -= cut;
        perimeter += length;
    }
    check(area > 0., "holes consume the entire profile")?;
    let mut feature = json!({
        "id":"outline","profile":sketch.outline.data(),
        "holes":sketch.holes.iter().map(Contour::data).collect::<Vec<_>>()
    });
    for key in ["id", "plane", "origin_mm"] {
        if let Some(v) = args.get(key) {
            feature[key] = v.clone();
        }
    }
    let mut request = json!({"feature":feature});
    if let Some(v) = args.as_object_mut().and_then(|obj| obj.remove("design")) {
        request["design"] = v;
    }
    let mut result = crate::cad::tools::run(s, "create_sketch", request)?;
    result["recipe"] = json!({"op":op,"args":args});
    result["measurements"] = json!({"area_mm2":area,"perimeter_mm":perimeter});
    Ok(result)
}

enum Contour {
    Circle(Point, f64),
    Rectangle(f64, f64),
    Polygon(Vec<Point>),
}
use Contour::*;

impl Contour {
    fn data(&self) -> Value {
        match self {
            Circle(center, r) => json!({"type":"circle","center_mm":center,"radius_mm":r}),
            Rectangle(w, h) => json!({"type":"rectangle","size_mm":[w,h]}),
            Polygon(points) => json!({"type":"polygon","points_mm":points}),
        }
    }

    // Net area and total cut length use actual sketch edges, including holes.
    fn measure(&self) -> Result<(f64, f64), Fault> {
        let (area, length) = match self {
            Circle(_, r) => (PI * r * r, TAU * r),
            Rectangle(w, h) => (w * h, 2. * (w + h)),
            Polygon(points) => {
                let (mut twice, mut length) = (0., 0.);
                for ([x, y], [u, v]) in points.iter().zip(points.iter().cycle().skip(1)) {
                    let edge = (u - x).hypot(v - y);
                    check(edge > 1e-7, "profile edge below kernel tolerance")?;
                    twice += x * v - y * u;
                    length += edge;
                }
                (twice.abs() / 2., length)
            }
        };
        check(area > 0. && length > 0., "degenerate sketch contour")?;
        Ok((area, length))
    }
}

struct Sketch {
    outline: Contour,
    holes: Vec<Contour>,
}

fn solid(outline: Contour) -> Result<Sketch, Fault> {
    Ok(Sketch {
        outline,
        holes: vec![],
    })
}

fn polygon(points: impl Into<Vec<Point>>) -> Result<Sketch, Fault> {
    solid(Polygon(points.into()))
}

fn check(ok: bool, message: &str) -> Result<(), Fault> {
    if ok {
        Ok(())
    } else {
        Err(message.into())
    }
}

fn polar(radius: f64, angle: f64) -> Point {
    [radius * angle.cos(), radius * angle.sin()]
}

// Inclusive arc endpoints, with chords of at most 5 degrees.
fn arc(center: Point, r: f64, from: f64, to: f64) -> Vec<Point> {
    let n = ((to - from).abs() / TAU * ARC_STEPS).ceil().max(1.) as usize;
    (0..=n)
        .map(|i| {
            let [x, y] = polar(r, from + (to - from) * i as f64 / n as f64);
            [center[0] + x, center[1] + y]
        })
        .collect()
}

fn slot(center: Point, half_span: f64, r: f64) -> Contour {
    let [x, y] = center;
    let mut pts = arc([x + half_span, y], r, -FRAC_PI_2, FRAC_PI_2);
    pts.extend(arc([x - half_span, y], r, FRAC_PI_2, PI + FRAC_PI_2));
    Polygon(pts)
}

fn sector(inner: f64, outer: f64, from: f64, to: f64) -> Contour {
    let mut pts = arc([0., 0.], outer, from, to);
    pts.extend(arc([0., 0.], inner, to, from));
    Polygon(pts)
}
