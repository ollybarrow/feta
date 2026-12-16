use super::indexed::reduce;
use crate::model::Indexed;

#[test]
fn strips_keep_uv_discontinuities_and_winding() {
    let mut mesh: Indexed = serde_json::from_value(serde_json::json!({
        "positions":[[0,0,0],[1,0,0],[2,0,0],[0,1,0],[1,1,0],[2,1,0]],
        "indices":[0,1,4,4,3,0,1,2,5,5,4,1],
        "texcoords":[[0,0],[0.5,0],[1,0],[0,1],[0.8,1],[1,1]]
    }))
    .unwrap();
    reduce(&mut mesh, 0.001);
    assert_eq!(mesh.indices, [3, 2, 0, 0, 1, 4, 4, 3, 0]);
    assert_eq!(mesh.texcoords.unwrap()[3], [0.8, 1.]);
}

#[test]
fn twisted_rectangles_keep_their_diagonal() {
    let mut mesh: Indexed = serde_json::from_value(serde_json::json!({
        "positions":[[0,0,0],[0.01,0,0],[0.02,0,0],[0,0.01,0],[0.01,0.01,0.01],[0.02,0.01,0.02]],
        "indices":[0,1,4,4,3,0,1,2,5,5,4,1]
    }))
    .unwrap();
    let before = mesh.clone();
    reduce(&mut mesh, 0.00001);
    assert!(mesh == before);
}
