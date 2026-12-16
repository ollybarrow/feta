use super::Request;
use crate::{
    model::{Mesh, Shape},
    session::Session,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Axis {
    X,
    Y,
    Z,
}

pub(super) struct Bar {
    pub center: [f64; 3],
    pub axis: usize,
    pub length: f64,
    pub width: f64,
    pub depth: f64,
    pub source: &'static str,
}

// A bounding box alone could silently fill holes or cavities in imported CAD.
// Accept a triangle mesh only if each of the six rectangular sides consists
// of two complementary corner triangles. Split normals can duplicate vertices.
fn cuboid(mesh: &Mesh) -> Option<([f64; 3], [f64; 3])> {
    if mesh.indices.len() != 36 {
        return None;
    }
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for &p in &mesh.positions {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    let mut sides: [Vec<u8>; 6] = Default::default();
    for tri in mesh.indices.chunks_exact(3) {
        let mut codes = [0u8; 3];
        for (code, idx) in codes.iter_mut().zip(tri) {
            let p = mesh.positions[*idx as usize];
            for i in 0..3 {
                if p[i] == hi[i] {
                    *code |= 1 << i;
                } else if p[i] != lo[i] {
                    return None;
                }
            }
        }
        let [a, b, c] = codes;
        let varying = (a ^ b) | (b ^ c);
        if varying.count_ones() != 2 {
            return None;
        }
        let normal = 7 ^ varying;
        let slot = 2 * normal.trailing_zeros() as usize + usize::from(a & normal != 0);
        // XOR of all four codes on a face is zero. Missing corners of the
        // two triangles have to be opposite each other across the diagonal.
        let missing = a ^ b ^ c;
        let side = &mut sides[slot];
        if side.first().is_some_and(|m| m ^ missing != varying) {
            return None;
        }
        side.push(missing);
    }
    if !sides.iter().all(|f| f.len() == 2) {
        return None;
    }
    let min = lo.map(f64::from);
    let max = hi.map(f64::from);
    let size = std::array::from_fn(|i| max[i] - min[i]);
    Some((std::array::from_fn(|i| min[i] + size[i] / 2.), size))
}

impl Bar {
    pub fn from_part(s: &Session, req: &Request) -> Result<Self, String> {
        let axis = req.span_axis as usize;
        let force = req.load_axis as usize;
        if axis == force {
            return Err("loadAxis must be perpendicular to spanAxis".into());
        }
        let part = s
            .part(&req.part)
            .ok_or_else(|| format!("unknown part {:?}", req.part))?;
        let (center, size, source) = match &part.shape {
            Shape::Box { center, size } => (*center, *size, "box"),
            _ => {
                let (center,size) = s.meshes().into_iter().find(|m| m.name == req.part)
                    .and_then(cuboid)
                    .ok_or("beam analysis requires an axis-aligned solid box or a verified 12-triangle cuboid mesh")?;
                (center, size, "cuboid_mesh")
            }
        };
        let [length, depth, width] = [axis, force, 3 - axis - force].map(|i| size[i] * 1000.);
        if [length, depth, width]
            .iter()
            .any(|x| !(1e-6..=1e9).contains(x))
        {
            return Err("beam dimensions must be between 1e-6 and 1e9 mm".into());
        }
        if length < 9.99999 * width.max(depth) {
            return Err(
                "use a slender beam with span at least 10 times both cross-section dimensions"
                    .into(),
            );
        }
        Ok(Self {
            center,
            axis,
            length,
            width,
            depth,
            source,
        })
    }

    pub fn inertia(&self) -> f64 {
        self.width * self.depth.powi(3) / 12.
    }

    pub fn point(&self, at: f64) -> [f64; 3] {
        let mut p = self.center;
        p[self.axis] += (at - 0.5) * self.length / 1000.;
        p
    }
}
