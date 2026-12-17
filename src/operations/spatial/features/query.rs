use super::super::{area_vector, arg, length, optional, page_limit, Fault, Mesh, V};
use super::{edge_id, face_id, Features};
use crate::model::math::{add, dot, scale, sub, unit};
use serde_json::{json, Value};

#[derive(Default, Clone)]
struct Patch {
    vector: V,
    area: f64,
    moment: V,
    triangles: usize,
}

pub(in crate::operations::spatial) fn query(mesh: &Mesh, args: &Value) -> Result<Value, Fault> {
    let kind: String = optional(args, "kind", "faces".to_owned())?;
    let offset: usize = optional(args, "offset", 0)?;
    let limit = page_limit(args)?;
    let min_area = optional(args, "minAreaM2", 0.)?;
    let angle: f64 = optional(args, "maxAngleDeg", 1.)?;
    let normal = args
        .get("normal")
        .map(|_| {
            arg(args, "normal")
                .and_then(|v| unit(v).ok_or_else(|| Fault::from("normal must be nonzero")))
        })
        .transpose()?;
    if min_area < 0.
        || !(0.0..=180.).contains(&angle)
        || (args.get("maxAngleDeg").is_some() && normal.is_none())
    {
        return Err(
            "use a nonnegative minAreaM2 and supply normal with maxAngleDeg in 0..180".into(),
        );
    }
    if kind != "faces" && (kind != "edges" || normal.is_some() || args.get("minAreaM2").is_some()) {
        return Err("choose faces or edges. Only faces support area and normal filters".into());
    }
    let data = Features::build(mesh)?;
    let mut rows = vec![];
    let mut count = 0;
    if kind == "edges" {
        count = data.edges.len();
        for &edge in data.edges.iter().skip(offset).take(limit) {
            let [a, b] = edge.map(|i| data.geo.points[i as usize]);
            rows.push(json!({"id":edge_id(edge),"endpoints":[a,b],"length":length(sub(b,a))}));
        }
    } else {
        let mut faces = vec![Patch::default(); data.patches.len()];
        for (&id, &tri) in data.patches.iter().zip(&data.geo.faces) {
            let p = data.geo.vertices(tri);
            let v = area_vector(p);
            let w = length(v);
            let face = &mut faces[id as usize];
            face.triangles += 1;
            face.vector = add(face.vector, v);
            face.area += w;
            face.moment = add(face.moment, scale(add(add(p[0], p[1]), p[2]), w / 3.));
        }
        let cosine = angle.to_radians().cos();
        for (id, face) in faces.iter().enumerate() {
            if face.triangles == 0 || face.area < min_area {
                continue;
            }
            let n = unit(face.vector).ok_or("invalid patch normal")?;
            if normal.is_some_and(|v| dot(v, n) < cosine - 1e-12) {
                continue;
            }
            if count >= offset && rows.len() < limit {
                rows.push(
                    json!({"id":face_id(id as u32),"normal":n,"areaM2":face.area,
                    "centroid":scale(face.moment,face.area.recip()),"triangles":face.triangles}),
                );
            }
            count += 1;
        }
    }
    let next = offset.saturating_add(rows.len());
    Ok(
        json!({"part":mesh.name,"units":"m","count":count,"nextOffset":(next<count).then_some(next),kind:rows}),
    )
}
