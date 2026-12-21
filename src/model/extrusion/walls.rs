use super::{topology::edges, Contour, Mesh, ProfileExtrusion, P};

fn smooth(shape: &Contour, [x, y]: P) -> Option<P> {
    Some(match *shape {
        Contour::Circle { center: [a, b], .. } => [x - a, y - b],
        Contour::Rectangle {
            center: [a, b],
            size,
            radius,
        } if radius > 0. => {
            let [u, v] = size.map(|s| s * 0.5 - radius);
            let [x, y] = [x - a, y - b];
            [x - x.clamp(-u, u), y - y.clamp(-v, v)]
        }
        Contour::Slot {
            center: [a, b],
            length,
            width,
            angle_deg,
        } => {
            let (s, c) = angle_deg.rem_euclid(360.).to_radians().sin_cos();
            let [x, y] = [x - a, y - b];
            let half = (length - width) * 0.5;
            let t = (x * c + y * s).clamp(-half, half);
            [x - t * c, y - t * s]
        }
        _ => return None,
    })
}

pub(super) fn append(
    mesh: &mut Mesh,
    spec: &ProfileExtrusion,
    ring: &[P],
    shape: &Contour,
    hole: bool,
    [start, end]: P,
) {
    let [u, v, _] = spec.plane.axes();
    for (a, b) in edges(ring) {
        // Holes are clockwise, so the right-hand normal of a flat
        // edge always points out of the solid.
        let flat = [b[1] - a[1], a[0] - b[0]];
        let normal = |p: P| {
            let local = [p[0] - spec.origin[u], p[1] - spec.origin[v]];
            let [x, y] = smooth(shape, local)
                .filter(|n| *n != [0., 0.])
                .map(|n| if hole { n.map(|x| -x) } else { n })
                .unwrap_or(flat);
            let len = x.hypot(y);
            spec.vector([x / len, y / len], 0.)
        };
        let [na, nb] = [normal(a), normal(b)];
        let [a, b, c, d] = [
            mesh.vertex(spec.vector(a, start), na),
            mesh.vertex(spec.vector(b, start), nb),
            mesh.vertex(spec.vector(b, end), nb),
            mesh.vertex(spec.vector(a, end), na),
        ];
        mesh.indices.extend(if spec.reversed() {
            [a, c, b, a, d, c]
        } else {
            [a, b, c, a, c, d]
        });
    }
}
