//! Adapt geometry-only OBJ (metres) and STL (millimetres) to the same
//! bounded static GLB path. Neither reader follows any external references.
mod mesh;
mod obj;
mod stl;
#[cfg(test)]
mod tests;

use feta::{glb, operations::Fault};
use std::path::Path;

type V = [f32; 3];

pub fn read(file: &str) -> Result<Vec<u8>, Fault> {
    let data = crate::mechanical_cli::read(file)?;
    let ext = Path::new(file)
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or_default();
    let meshes = if ext.eq_ignore_ascii_case("3mf") {
        feta::printing::three_mf::read(&data)?
    } else if ext.eq_ignore_ascii_case("obj") {
        obj::parse(&data)?
    } else if ext.eq_ignore_ascii_case("stl") {
        stl::parse(&data)?
    } else {
        return Ok(data);
    };
    drop(data);
    Ok(glb::standard(&meshes.iter().collect::<Vec<_>>())?)
}

fn number(s: &str) -> Result<f64, String> {
    s.parse::<f64>()
        .ok()
        .filter(|x| x.is_finite())
        .ok_or_else(|| "expected finite coordinate".into())
}

fn triple<'a>(mut fields: impl Iterator<Item = &'a str>) -> Result<[f64; 3], String> {
    let mut out = [0.; 3];
    for x in &mut out {
        *x = number(fields.next().ok_or("missing coordinate")?)?;
    }
    if fields.next().is_some() {
        return Err("expected three coordinates".into());
    }
    Ok(out)
}

fn position(coords: [f64; 3], scale: f64) -> Result<V, String> {
    let p = coords.map(|x| (x * scale) as f32);
    p.iter()
        .all(|x| x.abs() <= 1e9)
        .then_some(p)
        .ok_or_else(|| "mesh coordinate out of bounds".into())
}

fn unit(v: [f64; 3]) -> Result<V, String> {
    let len = v[0].hypot(v[1]).hypot(v[2]);
    if len == 0. || !len.is_finite() {
        return Err("zero normal or degenerate triangle".into());
    }
    Ok(v.map(|n| (n / len) as f32))
}

/// STL has no unit or up-axis metadata. Expect slicer coordinates except
/// when the header identifies Feta's original Y-up exchange writer.
pub(crate) fn for_print(file: &str, ext: &str) -> Result<Vec<feta::model::Mesh>, Fault> {
    let data = crate::mechanical_cli::read(file)?;
    Ok(match ext {
        "obj" => obj::parse(&data)?,
        "stl" => {
            let mut meshes = stl::parse(&data)?;
            if !data.starts_with(b"Feta binary STL, millimetres, Y up") {
                for mesh in &mut meshes {
                    for v in mesh.positions.iter_mut().chain(&mut mesh.normals) {
                        *v = [v[0], v[2], -v[1]];
                    }
                }
            }
            meshes
        }
        "3mf" => feta::printing::three_mf::read(&data)?,
        "glb" => {
            let mut meshes = feta::inspect::import::glb(&data)?.meshes;
            for mesh in &mut meshes {
                mesh.color = feta::model::parse_color(None)?;
            }
            meshes
        }
        _ => return Err("expected a Feta scene, STL, 3MF, GLB, OBJ, STEP or IGES".into()),
    })
}
