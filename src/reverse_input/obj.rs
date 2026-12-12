use super::{
    mesh::{cross, sub, Builder, Corner},
    number, position, triple, unit, V,
};
use feta::{model::Mesh, session::MAX_VERTICES};
use std::str::SplitWhitespace;

#[derive(Default)]
struct Obj {
    positions: Vec<V>,
    normals: Vec<V>,
    uv: Vec<[f32; 2]>,
    smoothing: u32,
    output: Builder,
}

pub(super) fn parse(bytes: &[u8]) -> Result<Vec<Mesh>, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "expected UTF-8 OBJ")?;
    let mut obj = Obj::default();
    for (i, row) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = row.split('#').next().unwrap_or("").trim();
        obj.line(line)
            .map_err(|err| format!("OBJ line {}: {err}", i + 1))?;
    }
    obj.output.finish()
}

impl Obj {
    fn line(&mut self, line: &str) -> Result<(), String> {
        let mut fields = line.split_whitespace();
        let Some(key) = fields.next() else {
            return Ok(());
        };
        match key {
            "v" => {
                let p = triple(fields.by_ref().take(3))?;
                if let Some(w) = fields.next() {
                    if fields.next().is_some() {
                        return Err("vertex colors require GLB input".into());
                    }
                    if number(w)? != 1. {
                        return Err("homogeneous vertex weights are unsupported".into());
                    }
                }
                push(&mut self.positions, position(p, 1.)?)?;
            }
            "vn" => push(&mut self.normals, unit(triple(fields)?)?)?,
            "vt" => {
                let u = number(fields.next().ok_or("missing texture coordinates")?)?;
                let v = number(fields.next().unwrap_or("0"))?;
                if number(fields.next().unwrap_or("0"))? != 0. || fields.next().is_some() {
                    return Err("expected 2D texture coordinates".into());
                }
                let pair = [u as f32, v as f32];
                if !pair.iter().all(|v| v.is_finite()) {
                    return Err("texture coordinates out of range".into());
                }
                push(&mut self.uv, pair)?;
            }
            "f" => self.face(fields)?,
            "o" | "g" => self.output.start(line[key.len()..].trim())?,
            "s" => {
                self.smoothing = match fields.next() {
                    Some("off" | "0") => 0,
                    Some("on") => 1,
                    Some(id) => id.parse::<u32>().map_err(|_| "invalid smoothing group")?,
                    None => return Err("missing smoothing group".into()),
                };
                if fields.next().is_some() {
                    return Err("expected one smoothing group".into());
                }
            }
            "mtllib" | "usemtl" | "maplib" | "usemap" => {
                return Err(
                    "external OBJ materials are unsupported, use a self-contained GLB".into(),
                )
            }
            _ => return Err("unsupported OBJ record, expected mesh faces".into()),
        }
        Ok(())
    }

    fn corner(&self, s: &str) -> Result<Corner, String> {
        let mut fields = s.split('/');
        let p = get(&self.positions, fields.next().unwrap_or(""))?;
        let uv = fields
            .next()
            .filter(|x| !x.is_empty())
            .map(|x| get(&self.uv, x))
            .transpose()?;
        let normal = fields.next().map(|x| get(&self.normals, x)).transpose()?;
        if fields.next().is_some() || s.ends_with('/') {
            return Err("invalid face corner".into());
        }
        Ok(Corner { p, uv, normal })
    }

    fn face(&mut self, fields: SplitWhitespace<'_>) -> Result<(), String> {
        let points = fields
            .take(65)
            .map(|s| self.corner(s))
            .collect::<Result<Vec<_>, _>>()?;
        if !(3..=64).contains(&points.len()) {
            return Err("expected 3..64 vertices per face, triangulate large polygons".into());
        }
        if points
            .iter()
            .any(|c| c.normal.is_some() != points[0].normal.is_some())
        {
            return Err("inconsistent face normals".into());
        }
        if points.len() > 3 {
            check_convex(&points)?;
        }
        for pair in points[1..].windows(2) {
            self.output
                .triangle([points[0], pair[0], pair[1]], self.smoothing)?;
        }
        Ok(())
    }
}

fn push<T>(values: &mut Vec<T>, value: T) -> Result<(), String> {
    if values.len() >= MAX_VERTICES {
        return Err("OBJ attribute table exceeds vertex limit".into());
    }
    values.push(value);
    Ok(())
}

fn get<T: Copy>(items: &[T], s: &str) -> Result<T, String> {
    let i = s.parse::<i64>().map_err(|_| "invalid OBJ index")?;
    let index = if i < 0 { items.len() as i64 + i } else { i - 1 };
    usize::try_from(index)
        .ok()
        .and_then(|k| items.get(k))
        .copied()
        .ok_or_else(|| "OBJ index out of range".into())
}

// A triangle fan is safe when the polygon is planar and every other point
// is on the interior side of each directed edge, including the closing edge.
fn check_convex(face: &[Corner]) -> Result<(), String> {
    let points: Vec<_> = face.iter().map(|c| c.p.map(f64::from)).collect();
    let v = |i| sub(points[i], points[0]);
    let n = unit(cross(v(1), v(2)))?.map(f64::from);
    let dot = |a: [f64; 3]| a[0] * n[0] + a[1] * n[1] + a[2] * n[2];
    let tol = v(1).into_iter().map(f64::abs).fold(0., f64::max) * 1e-5;
    for (i, &a) in points.iter().enumerate() {
        let edge = sub(points[(i + 1) % points.len()], a);
        if dot(v(i)).abs() > tol || points.iter().any(|&p| dot(cross(edge, sub(p, a))) < 0.) {
            return Err("triangulate concave or nonplanar OBJ faces before recovery".into());
        }
    }
    Ok(())
}
