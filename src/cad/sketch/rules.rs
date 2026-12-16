//! Compile named geometric relations once. The numerical solver evaluates
//! signed scalar residuals and their derivatives in the same order.
use crate::model::valid_name;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

type Point = [f64; 2];

#[derive(Clone, Copy, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Relation {
    Fix { at_mm: Point },
    Horizontal {},
    Vertical {},
    Coincident {},
    Distance { value_mm: f64 },
    DeltaU { value_mm: f64 },
    DeltaV { value_mm: f64 },
    Midpoint {},
    OnLine {},
    PointLineDistance { value_mm: f64 },
    Parallel {},
    Perpendicular {},
    EqualLength {},
    Angle { value_deg: f64 },
}

impl Relation {
    fn arity(self) -> usize {
        match self {
            Self::Fix { .. } => 1,
            Self::Midpoint {} | Self::OnLine {} | Self::PointLineDistance { .. } => 3,
            Self::Parallel {}
            | Self::Perpendicular {}
            | Self::EqualLength {}
            | Self::Angle { .. } => 4,
            _ => 2,
        }
    }

    fn equations(self) -> usize {
        match self {
            Self::Fix { .. } | Self::Midpoint {} | Self::Coincident {} => 2,
            _ => 1,
        }
    }

    fn unit(self) -> &'static str {
        match self {
            Self::Parallel {} | Self::Perpendicular {} | Self::Angle { .. } => "rad",
            _ => "mm",
        }
    }
}

struct Rule {
    label: String,
    kind: String,
    relation: Relation,
    offsets: [usize; 4],
}

pub(super) struct Rules {
    rules: Vec<Rule>,
    coordinates: usize,
}

fn delta(a: Point, b: Point) -> Point {
    [b[0] - a[0], b[1] - a[1]]
}

fn length([u, v]: Point) -> f64 {
    u.hypot(v)
}

fn direction(vector: Point) -> Result<Point, &'static str> {
    let n = length(vector);
    if !n.is_finite() || n <= 1e-12 {
        return Err("undefined direction, use distinct endpoints for each line");
    }
    Ok(vector.map(|x| x / n))
}

fn length_gradient(vector: Point) -> Result<Point, &'static str> {
    let n = length(vector);
    if !n.is_finite() {
        return Err("non-finite segment length");
    }
    // At a cusp there is no preferred direction. The solver can probe
    // nearby coordinates if the residual still needs to decrease.
    Ok(if n == 0. {
        [0.; 2]
    } else {
        vector.map(|v| v / n)
    })
}

fn angle_gradient(vector: Point) -> Result<Point, &'static str> {
    let [u, v] = direction(vector)?;
    let n = length(vector);
    Ok([-v / n, u / n])
}

fn cross(a: Point, b: Point) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

// A point to the left of directed line AB has positive offset.
fn offset(p: Point, a: Point, b: Point) -> Result<f64, &'static str> {
    Ok(cross(direction(delta(a, b))?, delta(a, p)))
}

// Unoriented line pairs repeat every half-turn. A signed angle instead
// distinguishes a vector from its reverse.
fn angle_error(ab: Point, cd: Point, target: f64, period: f64) -> Result<f64, &'static str> {
    let ab = direction(ab)?;
    let cd = direction(cd)?;
    let theta = cross(ab, cd).atan2(ab[0] * cd[0] + ab[1] * cd[1]);
    let error = theta - target;
    Ok(error - period * (error / period).round())
}

impl Rule {
    fn parse(
        mut raw: Value,
        label: String,
        indices: &BTreeMap<String, usize>,
    ) -> Result<Self, String> {
        let kind = raw["type"]
            .as_str()
            .ok_or("expected a constraint type")?
            .to_owned();
        let points = raw
            .as_object_mut()
            .and_then(|o| o.remove("points"))
            .ok_or("missing points")?;
        // Deserializing fixed-size numeric fields also rejects non-numeric
        // JSON. Each relation accepts only its own dimension fields.
        let relation: Relation = serde_json::from_value(raw).map_err(|e| e.to_string())?;
        if matches!(relation, Relation::Distance { value_mm } if value_mm <= 0.) {
            return Err("distance must be positive, use coincident for zero".into());
        }
        let points = points
            .as_array()
            .ok_or("expected an array of point names")?;
        if points.len() != relation.arity() {
            return Err(format!("{kind} needs {} points", relation.arity()));
        }
        let mut offsets = [0; 4];
        for (i, point) in points.iter().enumerate() {
            let name = point.as_str().ok_or("expected a point name")?;
            let index = indices
                .get(name)
                .filter(|&&idx| idx < indices.len())
                .ok_or_else(|| format!("unknown point {name:?}"))?;
            offsets[i] = 2 * index;
        }
        // Two segments may share a vertex. Each segment must still refer
        // to two different points.
        let [a, b, c, d] = offsets;
        let repeated = match points.len() {
            2 => a == b,
            3 => a == b || a == c || b == c,
            4 => a == b || c == d,
            _ => false,
        };
        if repeated {
            return Err(format!("repeated point in {kind}"));
        }
        Ok(Self {
            label,
            kind,
            relation,
            offsets,
        })
    }

    fn evaluate(&self, x: &[f64], out: &mut Vec<f64>) -> Result<(), &'static str> {
        let [a, b, c, d] = self.offsets.map(|i| [x[i], x[i + 1]]);
        let start = out.len();
        match self.relation {
            Relation::Fix { at_mm } => out.extend(delta(at_mm, a)),
            Relation::Horizontal {} => out.push(b[1] - a[1]),
            Relation::Vertical {} => out.push(b[0] - a[0]),
            Relation::Coincident {} => out.extend(delta(a, b)),
            Relation::Distance { value_mm } => out.push(length(delta(a, b)) - value_mm),
            Relation::DeltaU { value_mm } => out.push(b[0] - a[0] - value_mm),
            Relation::DeltaV { value_mm } => out.push(b[1] - a[1] - value_mm),
            Relation::Midpoint {} => {
                out.extend([0, 1].map(|i| a[i] - (0.5 * b[i] + 0.5 * c[i])));
            }
            Relation::OnLine {} => out.push(offset(a, b, c)?),
            Relation::PointLineDistance { value_mm } => out.push(offset(a, b, c)? - value_mm),
            Relation::EqualLength {} => out.push(length(delta(a, b)) - length(delta(c, d))),
            Relation::Parallel {} => out.push(angle_error(delta(a, b), delta(c, d), 0., PI)?),
            Relation::Perpendicular {} => {
                out.push(angle_error(delta(a, b), delta(c, d), FRAC_PI_2, PI)?)
            }
            Relation::Angle { value_deg } => {
                let target = (value_deg % 360.).to_radians();
                out.push(angle_error(delta(a, b), delta(c, d), target, TAU)?);
            }
        }
        if out[start..].iter().any(|n| !n.is_finite()) {
            return Err("non-finite residual");
        }
        Ok(())
    }

    fn jacobian(&self, x: &[f64], rows: &mut Vec<Vec<f64>>) -> Result<(), &'static str> {
        const U: Point = [1., 0.];
        const V: Point = [0., 1.];
        let [a, b, c, d] = self.offsets;
        let point = |i: usize| [x[i], x[i + 1]];
        let segment = |i, j| delta(point(i), point(j));
        let mut push = |terms: &[(usize, Point, f64)]| {
            let mut row = vec![0.; x.len()];
            // Accumulate both contributions when two segments share a vertex.
            for &(i, [u, v], factor) in terms {
                row[i] += u * factor;
                row[i + 1] += v * factor;
            }
            rows.push(row);
        };
        match self.relation {
            Relation::Fix { .. } => {
                for axis in [U, V] {
                    push(&[(a, axis, 1.)]);
                }
            }
            Relation::Coincident {} => {
                for axis in [U, V] {
                    push(&[(a, axis, -1.), (b, axis, 1.)]);
                }
            }
            Relation::Midpoint {} => {
                for axis in [U, V] {
                    push(&[(a, axis, 1.), (b, axis, -0.5), (c, axis, -0.5)]);
                }
            }
            Relation::Horizontal {} | Relation::DeltaV { .. } => push(&[(a, V, -1.), (b, V, 1.)]),
            Relation::Vertical {} | Relation::DeltaU { .. } => push(&[(a, U, -1.), (b, U, 1.)]),
            Relation::Distance { .. } => {
                let g = length_gradient(segment(a, b))?;
                push(&[(a, g, -1.), (b, g, 1.)]);
            }
            Relation::EqualLength {} => {
                let ab = length_gradient(segment(a, b))?;
                let cd = length_gradient(segment(c, d))?;
                push(&[(a, ab, -1.), (b, ab, 1.), (c, cd, 1.), (d, cd, -1.)]);
            }
            Relation::OnLine {} | Relation::PointLineDistance { .. } => {
                let bc = segment(b, c);
                let [u, v] = direction(bc)?;
                let normal = [-v, u];
                // Foot of the perpendicular from A is B + t(C - B).
                let [du, dv] = segment(b, a);
                let t = (u * du + v * dv) / length(bc);
                push(&[(a, normal, 1.), (b, normal, t - 1.), (c, normal, -t)]);
            }
            Relation::Parallel {} | Relation::Perpendicular {} | Relation::Angle { .. } => {
                // The residual is arg(CD) - arg(AB), up to a constant on
                // each branch of the wrap. The derivative is identical.
                let ab = angle_gradient(segment(a, b))?;
                let cd = angle_gradient(segment(c, d))?;
                push(&[(a, ab, 1.), (b, ab, -1.), (c, cd, -1.), (d, cd, 1.)]);
            }
        }
        Ok(())
    }
}

impl Rules {
    pub fn parse(values: Value, indices: &BTreeMap<String, usize>) -> Result<Self, String> {
        let Value::Array(values) = values else {
            return Err("sketch constraints must be an array".into());
        };
        if values.len() > 256 {
            return Err("sketch exceeds 256 constraints".into());
        }
        let mut labels = BTreeSet::new();
        let mut rules = Vec::with_capacity(values.len());
        for (i, mut raw) in values.into_iter().enumerate() {
            let fields = raw
                .as_object_mut()
                .ok_or_else(|| format!("expected constraint {} to be an object", i + 1))?;
            let label = match fields.remove("label") {
                Some(Value::String(s)) if valid_name(&s) => s,
                Some(_) => return Err(format!("invalid label for constraint {}", i + 1)),
                None => format!("constraint {}", i + 1),
            };
            if !labels.insert(label.clone()) {
                return Err(format!("duplicate sketch constraint label {label:?}"));
            }
            let rule = Rule::parse(raw, label.clone(), indices)
                .map_err(|e| format!("sketch constraint {label:?}: {e}"))?;
            rules.push(rule);
        }
        Ok(Self {
            rules,
            coordinates: indices.len() * 2,
        })
    }

    fn check_coordinates(&self, x: &[f64]) -> Result<(), String> {
        if x.len() != self.coordinates || x.iter().any(|v| !v.is_finite()) {
            return Err("invalid sketch coordinates".into());
        }
        Ok(())
    }

    pub fn jacobian(&self, x: &[f64]) -> Result<Vec<Vec<f64>>, String> {
        self.check_coordinates(x)?;
        let mut rows = Vec::with_capacity(self.rules.len() * 2);
        for rule in &self.rules {
            let start = rows.len();
            rule.jacobian(x, &mut rows)
                .map_err(|e| format!("sketch constraint {:?}: {e}", rule.label))?;
            if rows[start..].iter().flatten().any(|v| !v.is_finite()) {
                return Err(format!(
                    "non-finite derivative for sketch constraint {:?}",
                    rule.label
                ));
            }
        }
        Ok(rows)
    }

    pub fn evaluate(&self, x: &[f64]) -> Result<Vec<f64>, String> {
        self.check_coordinates(x)?;
        let mut out = Vec::with_capacity(self.rules.len() * 2);
        for rule in &self.rules {
            rule.evaluate(x, &mut out)
                .map_err(|e| format!("sketch constraint {:?}: {e}", rule.label))?;
        }
        Ok(out)
    }

    pub fn report(&self, residuals: &[f64]) -> Value {
        let mut residuals = residuals.iter();
        Value::Array(self.rules.iter().map(|rule| {
            let error = residuals.by_ref().take(rule.relation.equations())
                .fold(0_f64, |max, r| max.max(r.abs()));
            json!({"label":rule.label, "type":rule.kind, "unit":rule.relation.unit(), "residual":error})
        }).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
