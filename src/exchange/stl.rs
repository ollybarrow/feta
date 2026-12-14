//! Binary STL, with one millimetre per coordinate unit.
use crate::model::{
    math::{cross, sub, unit},
    Mesh,
};

pub(super) fn encode(meshes: &[&Mesh]) -> Result<Vec<u8>, String> {
    let count: usize = meshes.iter().map(|mesh| mesh.indices.len() / 3).sum();
    let count = u32::try_from(count).map_err(|_| "too many triangles for binary STL")?;
    let mut out = Vec::with_capacity(84 + count as usize * 50);
    out.extend_from_slice(b"Feta binary STL, millimetres, Y up");
    out.resize(80, 0);
    out.extend(count.to_le_bytes());

    for mesh in meshes {
        for (i, tri) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
            // Compute the face normal from the rounded coordinates a reader
            // will see. Smooth vertex normals do not describe STL facets.
            let points = tri.map(|j| mesh.positions[j as usize].map(|x| x * 1000.));
            let [a, b, c] = points.map(|p| p.map(f64::from));
            let normal = unit(cross(sub(b, a), sub(c, a))).ok_or_else(|| {
                format!(
                    "part {:?}: triangle {i} collapsed at STL millimetre precision",
                    mesh.name
                )
            })?;
            for value in normal
                .map(|x| x as f32)
                .into_iter()
                .chain(points.into_iter().flatten())
            {
                out.extend(value.to_le_bytes());
            }
            out.extend(0u16.to_le_bytes()); // No facet attributes.
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_facets_use_millimetres_and_winding_across_parts() {
        let mesh = Mesh {
            name: "front".into(),
            positions: vec![[0.; 3], [0.12, 0., 0.], [0., 0.08, 0.]],
            indices: vec![0, 1, 2],
            normals: vec![[0., 1., 0.]; 3],
            ..Mesh::default()
        };
        let other = Mesh {
            name: "back".into(),
            indices: vec![0, 2, 1],
            ..mesh.clone()
        };
        let bytes = encode(&[&mesh, &other]).unwrap();
        assert_eq!(bytes.len(), 84 + 2 * 50);
        assert_eq!(bytes[80..84], 2u32.to_le_bytes());
        let facet = |offset| {
            std::array::from_fn::<_, 12, _>(|i| {
                let start = offset + i * 4;
                f32::from_le_bytes(bytes[start..start + 4].try_into().unwrap())
            })
        };
        assert_eq!(
            facet(84),
            [0., 0., 1., 0., 0., 0., 120., 0., 0., 0., 80., 0.]
        );
        assert_eq!(
            facet(134),
            [0., 0., -1., 0., 0., 0., 0., 80., 0., 120., 0., 0.]
        );
        assert_eq!(bytes[132..134], [0, 0]);
        assert_eq!(bytes[182..], [0, 0]);
    }

    #[test]
    fn conversion_rejects_coordinates_that_round_to_the_same_float() {
        let x = f32::from_bits(0x3f835b6a);
        let y = f32::from_bits(x.to_bits() + 1);
        assert_eq!(x * 1000., y * 1000.);
        let mesh = Mesh {
            name: "thin".into(),
            positions: vec![[x, 0., 0.], [y, 0., 0.], [x, 1., 0.]],
            indices: vec![0, 1, 2],
            ..Mesh::default()
        };
        assert!(encode(&[&mesh])
            .unwrap_err()
            .contains("triangle 0 collapsed"));
    }
}
