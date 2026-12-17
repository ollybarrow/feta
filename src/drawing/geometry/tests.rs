use super::*;

#[test]
fn slicing_interpolates_shared_diagonals_and_preserves_world_axes() {
    let mesh = Mesh {
        positions: vec![[0., 0., 0.], [1., 0., 1.], [1., 1., 1.], [0., 1., 0.]],
        indices: vec![0, 1, 2, 0, 2, 3],
        ..Default::default()
    };
    for (view, expected) in [
        (View::Front, [[250., 0.], [250., 1000.]]),
        (View::Side, [[-250., 0.], [-250., 1000.]]),
        (View::Top, [[0., 0.], [1000., -1000.]]),
    ] {
        let lines = draw(&[&mesh], view, Some(250.)).unwrap();
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains(&expected[0]) && lines[0].contains(&expected[1]));
    }
}

#[test]
fn projection_drops_coplanar_seams_and_clips_hidden_edges() {
    let back = Mesh {
        positions: vec![[-2., 0., 0.], [2., 0., 0.], [2., 1., 0.], [-2., 1., 0.]],
        indices: vec![0, 1, 2, 0, 3, 2],
        ..Default::default()
    };
    // Opposite winding on the two triangles still covers the rear face.
    let front = Mesh {
        positions: vec![[-1., -1., 1.], [1., -1., 1.], [1., 2., 1.], [-1., 2., 1.]],
        ..back.clone()
    };
    let lines = draw(&[&front, &back], View::Front, None).unwrap();
    assert_eq!(lines.len(), 10); // four in front, six exposed in back
    let mut spans: Vec<_> = lines
        .iter()
        .filter(|s| s[0][1] == 0. && s[1][1] == 0.)
        .map(|s| {
            let [a, b] = s.map(|p| p[0]);
            [a.min(b), a.max(b)]
        })
        .collect();
    spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
    assert_eq!(spans, [[-2000., -1000.], [1000., 2000.]]);
}

#[test]
fn section_in_a_cap_keeps_its_perimeter_without_its_diagonal() {
    let mesh = Mesh {
        positions: vec![[0., 0., 0.1], [1., 0., 0.1], [1., 1., 0.1], [0., 1., 0.1]],
        indices: vec![0, 1, 2, 0, 2, 3],
        ..Default::default()
    };
    let lines = draw(&[&mesh], View::Front, Some(100.)).unwrap();
    assert_eq!(lines.len(), 4);
    assert!(lines.iter().all(|[a, b]| a[0] == b[0] || a[1] == b[1]));
    assert!(draw(&[&mesh], View::Front, Some(99.)).unwrap().is_empty());
}
