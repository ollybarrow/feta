//! Subtract blind prisms without stacking separate solids or leaving internal caps.
use super::{snap, topology, triangulate, walls, Contour, Mesh, ProfileExtrusion, P, V};

pub(crate) struct Pocket {
    // Projected perimeter in world plane coordinates and floor on the third axis.
    pub ring: Vec<P>,
    pub floor: f64,
    pub end: bool,
}

impl Pocket {
    pub(crate) fn covers(&self, point: P) -> bool {
        topology::inside(&self.ring, point)
    }
}

impl ProfileExtrusion {
    pub(crate) fn pocketed(&self, cuts: &mut [Pocket]) -> Result<(Mesh, Vec<Vec<V>>), String> {
        let rings = self.rings()?;
        let mut count = rings.iter().map(Vec::len).sum::<usize>();
        let start = self.origin[self.plane.axes()[2]];
        let depths = [snap(start), snap(start + self.distance)];
        let mut mouths = vec![rings[0].clone()];
        for cut in cuts.iter_mut() {
            count += cut.ring.len();
            if count > 8192 {
                return Err("pocketed panel exceeds 8192 sampled points".into());
            }
            if !(cut.floor > depths[0].min(depths[1]) && cut.floor < depths[0].max(depths[1])) {
                return Err("pocket floor must lie strictly inside panel".into());
            }
            for p in &mut cut.ring {
                *p = p.map(snap);
            }
            topology::orient(&mut cut.ring, true)?;
            mouths.push(cut.ring.clone());
        }
        // Require disjoint footprints even for pockets on opposite sides.
        topology::validate(&mouths, self.tolerance)?;

        let mut caps = [vec![rings[0].clone()], vec![rings[0].clone()]];
        let mut floors = Vec::new();
        let mut mesh = Mesh::default();
        for cut in cuts.iter() {
            let face = usize::from(cut.end);
            caps[face].push(cut.ring.clone());
            floors.push(vec![cut.ring.iter().rev().copied().collect()]);
            let mut wall = depths;
            wall[1 - face] = cut.floor;
            walls::append(
                &mut mesh,
                self,
                &cut.ring,
                &Contour::Polygon { points: vec![] },
                true,
                wall,
            );
        }
        walls::append(&mut mesh, self, &rings[0], &self.profile, false, depths);
        for (hole, shape) in rings[1..].iter().zip(&self.holes) {
            // Classify by one vertex, then validate the entire boundary in its
            // destination cap. A bore crossing a pocket rim cannot pass either way.
            let mut wall = depths;
            let mut covered = None;
            for (cut, floor) in cuts.iter().zip(&mut floors) {
                if cut.covers(hole[0]) {
                    let face = usize::from(cut.end);
                    wall[face] = cut.floor;
                    covered = Some(face);
                    floor.push(hole.clone());
                }
            }
            for (i, cap) in caps.iter_mut().enumerate() {
                if covered != Some(i) {
                    cap.push(hole.clone());
                }
            }
            walls::append(&mut mesh, self, hole, shape, true, wall);
        }

        for (i, cap) in caps.iter().enumerate() {
            topology::validate(cap, self.tolerance)?;
            self.cap(&mut mesh, cap, &triangulate::caps(cap)?, depths[i], i == 1);
        }
        let mut witnesses = Vec::new();
        for (cut, floor) in cuts.iter().zip(floors) {
            topology::validate(&floor, self.tolerance)?;
            let triangles = triangulate::caps(&floor)?;
            self.cap(&mut mesh, &floor, &triangles, cut.floor, cut.end);
            let points: Vec<_> = floor.into_iter().flatten().collect();
            let mut probes = Vec::new();
            // Sample inside the actual ledge, never at a through hole's centre.
            for t in triangles.iter().step_by(triangles.len().div_ceil(64)) {
                let [a, b, c] = t.map(|i| points[i as usize]);
                let p = [0, 1].map(|i| (a[i] + b[i] + c[i]) / 3.);
                probes.push(self.vector(p, cut.floor));
            }
            let mid = (depths[usize::from(cut.end)] + cut.floor) / 2.;
            for (a, b) in topology::edges(&cut.ring).step_by(cut.ring.len().div_ceil(128)) {
                probes.push(self.vector([0, 1].map(|i| (a[i] + b[i]) / 2.), mid));
            }
            witnesses.push(probes);
        }
        Ok((mesh, witnesses))
    }
}
