//! Validate printable geometry and convert the print plate for STL export.
use crate::{
    exchange::Format,
    model::{
        math::{cross, sub},
        Mesh,
    },
    operations::Fault,
};

/// Print coordinates are lower-left, in millimetres, Z up. Convert specifically
/// for STL. The standard 3MF writer performs this conversion itself.
pub(super) fn stl(meshes: &[&Mesh]) -> Result<Vec<u8>, String> {
    let rotated: Vec<_> = meshes
        .iter()
        .map(|mesh| Mesh {
            name: mesh.name.clone(),
            positions: mesh.positions.iter().map(|&[x, y, z]| [x, -z, y]).collect(),
            indices: mesh.indices.clone(),
            ..Mesh::default()
        })
        .collect();
    let mut bytes = Format::Stl.encode(&rotated.iter().collect::<Vec<_>>())?;
    bytes[..80].fill(0);
    let header = b"Feta print plate, millimetres, Z up";
    bytes[..header.len()].copy_from_slice(header);
    Ok(bytes)
}

pub(super) fn validate(meshes: &[&Mesh]) -> Result<(), Fault> {
    crate::exchange::check_size(meshes)?;
    if meshes.is_empty()
        || meshes.len() > 512
        || meshes.iter().map(|m| m.positions.len()).sum::<usize>() > 1_000_000
    {
        return Err("print job needs 1..512 parts and at most one million vertices".into());
    }
    let mut names = std::collections::HashSet::new();
    for m in meshes {
        if !crate::model::valid_name(&m.name) || !names.insert(&m.name) {
            return Err("print input requires distinct, valid part names".into());
        }
        if m.indices.is_empty()
            || !m.indices.len().is_multiple_of(3)
            || m.indices.iter().any(|&i| i as usize >= m.positions.len())
            || m.positions.iter().flatten().any(|x| !x.is_finite())
        {
            return Err(format!("invalid mesh {:?}", m.name).into());
        }
        for f in m.indices.as_chunks::<3>().0 {
            let [a, b, c] = f.map(|i| m.positions[i as usize].map(f64::from));
            if cross(sub(b, a), sub(c, a)) == [0.; 3] {
                return Err(format!("collapsed print triangle in {:?}", m.name).into());
            }
        }
    }
    Ok(())
}
