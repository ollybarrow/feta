use super::*;
use std::collections::HashMap;

fn patch(mesh: &mut Mesh, offset: f32) {
    let n = mesh.positions.len() as u32;
    for y in 0..=5 {
        for x in 0..=5 {
            let uv = [x as f32 * 0.008, y as f32 * 0.008];
            mesh.positions.push([uv[0] + offset, uv[1], 0.]);
            mesh.normals.push([0., 0., 1.]);
            mesh.colors.push([uv[0], uv[1], 1., 1.]);
            mesh.texcoords.push(uv);
            mesh.tangents.push([1., 0., 0., 1.]);
            if x < 5 && y < 5 {
                let k = n + 6 * y + x;
                mesh.indices.extend([k, k + 1, k + 7, k + 7, k + 6, k]);
            }
        }
    }
}

#[test]
fn disconnected_grids_keep_both_islands_and_original_attributes() {
    let mut mesh = Mesh::default();
    patch(&mut mesh, 0.);
    patch(&mut mesh, 0.25);
    let high = mesh.clone();
    reduce(&mut mesh, 10, 0.002);
    assert!(mesh.indices.len() < high.indices.len() / 2);
    let mut islands = [false; 2];
    for tri in mesh.indices.as_chunks::<3>().0 {
        let p = tri.map(|i| mesh.positions[i as usize].map(f64::from));
        let area = quadric::cross(sub(p[1], p[0]), sub(p[2], p[0]));
        assert!(area[2] > 0.);
        islands[usize::from(p[0][0] > 0.1)] = true;
    }
    assert_eq!(islands, [true, true]);
    for (i, v) in mesh.positions.iter().enumerate() {
        let j = high.positions.iter().position(|p| p == v).unwrap();
        assert_eq!(mesh.texcoords[i], high.texcoords[j]);
        assert_eq!(mesh.normals[i], high.normals[j]);
        assert_eq!(mesh.colors[i], high.colors[j]);
        assert_eq!(mesh.tangents[i], high.tangents[j]);
    }
}

#[test]
fn shared_cap_seams_remain_closed_and_extrema_survive() {
    let part: crate::model::Part = serde_json::from_value(serde_json::json!({
        "name":"tube",
        "shape":{"type":"loft","segments":40,"rings":[
            {"center":[0.,0.,0.],"radius":[0.023,0.023]},
            {"center":[0.,0.09,0.],"radius":[0.023,0.023]}
        ]}
    }))
    .unwrap();
    let mut mesh = crate::model::generate(&part).unwrap();
    let old = mesh.clone();
    reduce(&mut mesh, 24, 0.002);
    assert!(mesh.indices.len() < old.indices.len());
    let mut edges = HashMap::new();
    let mut vertices = HashMap::new();
    for tri in mesh.indices.as_chunks::<3>().0 {
        let t = tri.map(|i| mesh.positions[i as usize].map(f32::to_bits));
        for k in 0..3 {
            *vertices.entry(t[k]).or_insert(0) += 1;
            let mut e = [t[k], t[(k + 1) % 3]];
            e.sort_unstable();
            *edges.entry(e).or_insert(0) += 1;
        }
    }
    assert!(edges.values().all(|&n| n == 2));
    assert_eq!(vertices.len() + mesh.indices.len() / 3, edges.len() + 2);
    for axis in 0..3 {
        for sign in [1., -1.] {
            let max = |m: &Mesh| {
                m.positions
                    .iter()
                    .map(|p| p[axis] * sign)
                    .fold(f32::MIN, f32::max)
            };
            assert_eq!(max(&mesh), max(&old));
        }
    }
}

#[test]
fn tetrahedron_cannot_collapse_into_a_double_face() {
    let mut mesh = Mesh {
        positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
        normals: vec![[1., 0., 0.]; 4],
        ..Default::default()
    };
    let old = mesh.indices.clone();
    reduce(&mut mesh, 0, 10.);
    assert_eq!(mesh.indices, old);
}
