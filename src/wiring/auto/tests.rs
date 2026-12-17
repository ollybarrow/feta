use super::*;
use crate::model::math::sub;
use crate::wiring::clearance;

fn request<'a>(obstacles: &'a [&'a Mesh], cables: &'a [Cable<'a>]) -> Request<'a> {
    Request {
        start: [-50., 0., 0.],
        start_exit: [1., 0., 0.],
        end: [50., 0., 0.],
        end_exit: [-1., 0., 0.],
        lead: 5.,
        bend: 5.,
        diameter: 2.,
        clearance: 1.,
        obstacles,
        cables,
    }
}
fn wall(lo: V, hi: V) -> Mesh {
    Mesh {
        name: "panel".into(),
        positions: vec![
            lo.map(|x| (x / 1000.) as f32),
            hi.map(|x| (x / 1000.) as f32),
        ],
        ..Default::default()
    }
}
fn cable(points: &[V]) -> Cable<'_> {
    Cable {
        name: "trace",
        points,
        radius: 1.,
        ignore: &[],
    }
}
#[test]
fn free_path_keeps_straight_run() {
    let (r, g) = build(request(&[], &[])).unwrap();
    assert!(g.is_empty());
    assert_eq!(r.length, 100.);
}
#[test]
fn tangency_in_stored_mesh_coordinates_keeps_the_direct_path() {
    // f32 metres put the panel a fraction of a micron closer than 2 mm.
    let m = wall([-48., -1., -1.], [-40., 1., 1.]);
    let refs = [&m];
    let mut req = request(&refs, &[]);
    req.start_exit = [0., 1., 0.];
    req.end_exit = [0., -1., 0.];
    req.end = [-50., 20., 0.];
    let (r, g) = build(req).unwrap();
    assert!(g.is_empty());
    assert!(clearance::check(&[cable(&r.points)], &refs, 1.).is_empty());
}
#[test]
fn detour_guides_are_replayable_and_deterministic() {
    let m = wall([-10., -10., -10.], [10., 10., 10.]);
    let (r, g) = build(request(&[&m], &[])).unwrap();
    assert!(!g.is_empty());
    assert!(r.length > 100.);
    let (second, again) = build(request(&[&m], &[])).unwrap();
    assert_eq!(again, g);
    assert_eq!(second.points, r.points);
    let free = request(&[], &[]);
    let replay = route::build(
        free.start,
        free.start_exit,
        free.end,
        free.end_exit,
        &g,
        5.,
        5.,
        2.,
    )
    .unwrap();
    assert_eq!(replay.points, r.points);
    assert!(clearance::check(&[cable(&replay.points)], &[&m], 1.).is_empty());
}
#[test]
fn alternating_barriers_require_both_transverse_axes() {
    let first = wall([-27., -8., -50.], [-19., 8., 50.]);
    let second = wall([-4., -50., -8.], [4., 50., 8.]);
    let third = wall([19., -8., -50.], [27., 8., 50.]);
    let obstacles = [&first, &second, &third];
    let (r, _) = build(request(&obstacles, &[])).unwrap();
    assert!(r.points.iter().any(|p| p[1].abs() >= 10.));
    assert!(r.points.iter().any(|p| p[2].abs() >= 10.));
    assert!(r.warnings.is_empty());
    assert!(clearance::check(&[cable(&r.points)], &obstacles, 1.).is_empty());
}
#[test]
fn cross_an_existing_wire_with_full_gap() {
    let x = cable(&[[0., 0., -50.], [0., 0., 50.]]);
    let (r, _) = build(request(&[], std::slice::from_ref(&x))).unwrap();
    assert!(r.points.iter().any(|p| p[1].abs() >= 3.));
    assert!(clearance::check(&[x, cable(&r.points)], &[], 1.).is_empty());
}
#[test]
fn respects_oblique_vertical_and_reversed_exits() {
    for dir in [
        [0., 1., 0.],
        [0., -1., 0.],
        [0., 0., 1.],
        [0., 0., -1.],
        [0.6, 0.8, 0.],
        [-1., 0., 0.],
    ] {
        let m = wall([-10., -10., -10.], [10., 10., 10.]);
        let refs = [&m];
        let mut req = request(&refs, &[]);
        req.start_exit = dir;
        let (r, _) = build(req).unwrap();
        let first = sub(r.points[1], r.points[0]);
        assert!((dot(first, dir) - length(first)).abs() < 1e-8);
        assert!(clearance::check(&[cable(&r.points)], &refs, 1.).is_empty());
    }
}
#[test]
fn routes_multiple_wires_around_a_part_without_overlap() {
    let m = wall([-10., -10., -10.], [10., 10., 10.]);
    let refs = [&m];
    let mut routes: Vec<Vec<V>> = vec![];
    for z in [-7., -3.5, 0., 3.5, 7.] {
        let cables: Vec<_> = routes.iter().map(|path| cable(path)).collect();
        let mut req = request(&refs, &cables);
        req.start[2] = z;
        req.end[2] = z;
        let (r, _) = build(req).unwrap();
        routes.push(r.points)
    }
    let cables: Vec<_> = routes.iter().map(|path| cable(path)).collect();
    assert!(clearance::check(&cables, &refs, 1.).is_empty());
}
#[test]
fn trapped_pin_and_budget_exhaustion_are_errors() {
    let m = wall([-51., -2., -2.], [-49., 2., 2.]);
    let refs = [&m];
    let req = request(&refs, &[]);
    let mut space = Space::new(&req);
    space.tests = 0;
    assert!(space.blocker(&[req.start, req.end]).is_err());
    assert!(build(req).err().unwrap().contains("endpoint"));
}
