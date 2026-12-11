use crate::model::Mesh;

pub(super) fn bounds(mesh: &Mesh) -> Result<([f32; 3], [f32; 3]), String> {
    if mesh.name.is_empty() {
        return Err("name must be a nonempty UTF-8 string".into());
    }
    if mesh.positions.len() < 3 || mesh.positions.len() != mesh.normals.len() {
        return Err("need at least three positions and one normal for each".into());
    }
    if mesh.indices.is_empty() || !mesh.indices.len().is_multiple_of(3) {
        return Err("indices must describe whole triangles".into());
    }
    if mesh.color.iter().any(|c| !(0.0..=1.0).contains(c)) {
        return Err("color components must be in [0, 1]".into());
    }
    let mut low = mesh.positions[0];
    let mut high = low;
    for (i, (p, n)) in mesh.positions.iter().zip(&mesh.normals).enumerate() {
        for axis in 0..3 {
            if !p[axis].is_finite() {
                return Err(format!("position {i} is not finite"));
            }
            low[axis] = low[axis].min(p[axis]);
            high[axis] = high[axis].max(p[axis]);
        }
        let length_sq = n[0] * n[0] + n[1] * n[1] + n[2] * n[2];
        if !(0.999..=1.001).contains(&length_sq) {
            return Err(format!("normal {i} must be a finite unit vector"));
        }
    }
    for (offset, &index) in mesh.indices.iter().enumerate() {
        if index == u32::MAX || index as usize >= mesh.positions.len() {
            return Err(format!(
                "index {index} at offset {offset} is outside the valid vertex range"
            ));
        }
    }
    Ok((low, high))
}
