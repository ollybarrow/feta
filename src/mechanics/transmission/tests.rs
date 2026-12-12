use super::*;
use crate::{
    inspect::import::glb,
    model::{
        generate,
        math::{add, cross},
        Part, Scene, Sections, Shape,
    },
};
use std::f64::consts::TAU;

const GEARS: &[u8] = include_bytes!("../../../examples/mechanics/gears.json");

fn example() -> Vec<Mesh> {
    let scene: Scene = serde_json::from_slice(GEARS).unwrap();
    scene.parts.iter().map(|p| generate(p).unwrap()).collect()
}

#[test]
fn example_senses_involute_teeth_and_coaxial_shafts() {
    let meshes = example();
    let parts = meshes.iter().collect::<Vec<_>>();
    for enc in [crate::glb::packed, crate::glb::standard] {
        let mut parts = glb(&enc(&parts).unwrap()).unwrap().meshes;
        parts.reverse();
        for mesh in &mut parts {
            mesh.name.clear();
        }
        let drives = detect(&parts);
        assert_eq!(drives.len(), 1);
        let d = &drives[0];
        assert_eq!((d.driver.teeth, d.driven.teeth), (16, 24));
        assert_eq!(d.driver.members, [3, 2]);
        assert_eq!(d.driven.members, [1, 0]);
        assert_eq!(d.ratio, -2. / 3.);
        assert!((d.driver.radius - 0.08).abs() < 1e-5);
        assert!((d.driven.radius - 0.12).abs() < 1e-5);
    }
}

// Extrude a full perimeter of trapezoidal teeth with axis perpendicular to u,v.
fn gear(c: V, u: V, v: V, teeth: usize, module: f64) -> Mesh {
    let axis = cross(u, v);
    let r = teeth as f64 * 0.5;
    let mut sections = vec![];
    for z in [-1., 1.] {
        let mut points = vec![];
        for i in 0..teeth {
            for (f, h) in [(-0.36, -1.25), (-0.14, 1.), (0.14, 1.), (0.36, -1.25)] {
                let a = (i as f64 + f) * TAU / teeth as f64;
                let dir = add(scale(u, a.cos()), scale(v, a.sin()));
                points.push(add(
                    c,
                    scale(add(scale(dir, r + h), scale(axis, z)), module),
                ));
            }
        }
        sections.push(points);
    }
    generate(&Part {
        name: "".into(),
        color: None,
        material: None,
        shape: Shape::SectionLoft(Sections {
            sections,
            cap_start: true,
            cap_end: true,
            flat_sides: false,
        }),
    })
    .unwrap()
}

#[test]
fn rotation_translation_and_scale_preserve_signed_ratio() {
    let axis = unit([-1., 4., 9.]).unwrap();
    let u = unit(cross([0., 1., 0.], axis)).unwrap();
    let v = cross(axis, u);
    for m in [0.001, 0.1, 3.] {
        let c = [3., -0.83, 2.];
        let a = gear(c, u, v, 13, m);
        let b = gear(add(c, scale(u, 22. * m)), scale(u, -1.), v, 31, m);
        let ds = detect(&[a, b]);
        assert_eq!(ds.len(), 1);
        let d = &ds[0];
        assert!((dot(d.driver.axis, axis).abs() - 1.).abs() < 1e-6);
        assert_eq!(d.driven.axis, d.driver.axis);
        assert!(length(sub(c, d.driver.center)) < m * 0.001);
        assert_eq!(d.ratio, -13. / 31.);
    }
}

#[test]
fn reject_unsupported_contacts_and_plain_disks() {
    let u = [1., 0., 0.];
    let v = [0., 1., 0.];
    let a = gear([0.; 3], u, v, 16, 1.);
    for (c, m) in [
        ([28., 0., 0.], 1.),
        ([20., 0., 4.], 1.),
        ([20., 0., 0.], 1.28),
        ([17., 0., 0.], 1.),
    ] {
        assert!(detect(&[a.clone(), gear(c, u, v, 24, m)]).is_empty());
    }
    for (mut disk, x0) in example().into_iter().step_by(2).zip([-0.12, 0.08]) {
        for p in &mut disk.positions {
            let x = p[0] - x0;
            let norm = x.hypot(p[1]);
            p[0] = x / norm;
            p[1] /= norm;
        }
        assert!(profile::fit(0, &disk).is_none());
    }
    assert!(detect(&[a]).is_empty());
}

#[test]
fn open_drive_requires_both_return_runs_and_axial_alignment() {
    let scene: Scene =
        serde_json::from_slice(include_bytes!("../../../examples/mechanics/belt.json")).unwrap();
    let meshes: Vec<_> = scene.parts.iter().map(|p| generate(p).unwrap()).collect();
    let parts = meshes.iter().collect::<Vec<_>>();
    for enc in [crate::glb::standard, crate::glb::packed] {
        let mut loaded = glb(&enc(&parts).unwrap()).unwrap().meshes;
        let drives = detect(&loaded);
        assert_eq!(drives.len(), 1);
        assert_eq!(drives[0].kind, "open_loop");
        assert_eq!(drives[0].ratio, 2. / 3.);
        assert_eq!(drives[0].carrier, [4]);
        assert!(detect(&loaded[..4]).is_empty());
        // Remove the lower tangent run regardless of triangle ordering.
        let mut broken = loaded.clone();
        let belt = &mut broken[4];
        belt.indices = belt
            .indices
            .chunks_exact(3)
            .filter(|face| {
                let points = || face.iter().map(|&i| belt.positions[i as usize]);
                !(points().all(|p| p[1] < 0.)
                    && points().any(|p| p[0] < 0.)
                    && points().any(|p| p[0] > 0.))
            })
            .flatten()
            .copied()
            .collect();
        assert!(detect(&broken).is_empty());
        for point in &mut loaded[4].positions {
            point[2] += 0.2;
        }
        assert!(detect(&loaded).is_empty());
    }
}

#[test]
fn packed_pair_stays_clear_across_a_tooth_period() {
    use crate::collision::Collider;
    let meshes = example();
    let parts = meshes.iter().collect::<Vec<_>>();
    let pair = glb(&crate::glb::packed(&parts).unwrap()).unwrap().meshes;
    let drive = detect(&pair).remove(0);
    let a = Collider::new(&pair[drive.driver.members[0]]);
    let b = Collider::new(&pair[drive.driven.members[0]]);
    let rotate = |point: V, rotor: &Rotor, angle: f64| {
        let n = rotor.axis;
        let p = sub(point, rotor.center);
        let (s, c) = angle.sin_cos();
        let axial = scale(n, dot(p, n) * (1. - c));
        add(
            rotor.center,
            add(axial, add(scale(p, c), scale(cross(n, p), s))),
        )
    };
    for i in 0..16 {
        let angle = (i as f64 / 16.) * TAU / drive.driver.teeth as f64;
        let input = a.posed(|p| rotate(p, &drive.driver, angle));
        let output = b.posed(|p| rotate(p, &drive.driven, angle * drive.ratio));
        assert!(input.closest(&output, 0.).is_none());
    }
}
