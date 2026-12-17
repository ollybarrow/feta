use super::{idx, Accessor, Document, Transform, Tri, Value, Vertex, World, V};

impl World {
    pub(super) fn primitive(
        &mut self,
        d: &Document,
        p: &Value,
        tr: Transform,
    ) -> Result<(), String> {
        let a = &p["attributes"];
        let pos = d.accessor(&a["POSITION"])?;
        if pos.dims != 3 || self.verts.len() + pos.count > 12_000_000 {
            return Err("invalid or excessive GLB positions".into());
        }
        let attribute = |name: &str, allowed: &[usize]| -> Result<Option<Accessor<'_>>, String> {
            let Some(v) = a.get(name) else {
                return Ok(None);
            };
            let access = d.accessor(v)?;
            if access.count != pos.count || !allowed.contains(&access.dims) {
                return Err(format!("invalid GLB {name} layout"));
            }
            Ok(Some(access))
        };
        let normal = attribute("NORMAL", &[3])?;
        let color = attribute("COLOR_0", &[3, 4])?;
        let tangent = attribute("TANGENT", &[4])?;
        let uvs = [
            attribute("TEXCOORD_0", &[2])?,
            attribute("TEXCOORD_1", &[2])?,
        ];
        let base = self.verts.len() as u32;
        let mirrored = tr.mirrored();
        let sign = if mirrored { -1. } else { 1. };
        let vec3 = |s: &Accessor<'_>, i| V(s.get(i, 0), s.get(i, 1), s.get(i, 2));
        self.verts.reserve(pos.count);
        for i in 0..pos.count {
            let p = tr.point(vec3(&pos, i));
            if !p.finite() {
                return Err("nonfinite GLB position".into());
            }
            let n = normal
                .as_ref()
                .map(|s| tr.normal(vec3(s, i)))
                .unwrap_or(V::ZERO);
            let tangent = tangent
                .as_ref()
                .map(|s| {
                    let v = tr.direction(vec3(s, i)).unit();
                    [v.0, v.1, v.2, s.get(i, 3) * sign]
                })
                .unwrap_or([0.; 4]);
            self.verts.push(Vertex {
                p,
                n,
                tangent,
                color: std::array::from_fn(|k| {
                    color
                        .as_ref()
                        .filter(|s| k < s.dims)
                        .map(|s| s.get(i, k))
                        .unwrap_or(1.)
                }),
                uv: std::array::from_fn(|k| {
                    uvs[k]
                        .as_ref()
                        .map(|s| [s.get(i, 0), s.get(i, 1)])
                        .unwrap_or([0.; 2])
                }),
            })
        }
        let material_count = self.surface.materials.len() - 1;
        let mat = if let Some(v) = p.get("material") {
            let i = idx(v)?;
            if i >= material_count {
                return Err("material index out of bounds".into());
            }
            i
        } else {
            material_count
        };
        let list = p.get("indices").map(|id| d.accessor(id)).transpose()?;
        let n = list.as_ref().map_or(pos.count, |l| l.count);
        let mode = p["mode"].as_u64().unwrap_or(4);
        let count = match mode {
            4 if n % 3 == 0 => n / 3,
            5 | 6 => n.saturating_sub(2),
            _ => return Err("native inspection supports triangle primitives only".into()),
        };
        if count + self.tris.len() > 12_000_000 {
            return Err("model exceeds inspection triangle limit".into());
        }
        self.tris.reserve(count);
        let normal_uv = self.surface.materials[mat].normal_map.map(|m| m.uv);
        for f in 0..count {
            let indices = match mode {
                4 => [3 * f, 3 * f + 1, 3 * f + 2],
                5 if f % 2 == 1 => [f + 1, f, f + 2],
                5 => [f, f + 1, f + 2],
                _ => [0, f + 1, f + 2],
            };
            let mut ids = [0; 3];
            for (k, i) in indices.into_iter().enumerate() {
                let v = match &list {
                    Some(l) => l.index(i)?,
                    None => i as u32,
                };
                if v as usize >= pos.count {
                    return Err("triangle index exceeds primitive vertices".into());
                }
                ids[k] = base + v
            }
            if mirrored {
                ids.swap(1, 2)
            }
            let [a, b, c] = ids.map(|i| self.verts[i as usize]);
            let e1 = b.p - a.p;
            let e2 = c.p - a.p;
            let face = e1.cross(e2).unit();
            let (mut tan, mut handed) = (V::ZERO, 1.);
            if let Some(uv) = normal_uv {
                let [u1, v1] = [b.uv[uv][0] - a.uv[uv][0], b.uv[uv][1] - a.uv[uv][1]];
                let [u2, v2] = [c.uv[uv][0] - a.uv[uv][0], c.uv[uv][1] - a.uv[uv][1]];
                let det = u1 * v2 - u2 * v1;
                if det.abs() > 1e-12 {
                    handed = det.signum();
                    tan = ((e1 * v2 - e2 * v1) * handed).unit()
                }
            }
            self.tris.push(Tri {
                ids,
                mat,
                face,
                tangent: tan,
                handed,
            });
        }
        Ok(())
    }
}
