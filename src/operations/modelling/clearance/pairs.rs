//! Reuse the spatial interference tool's component and winding tests.
//! Only pairs involving the moving part can invalidate a trial pose.
use super::{add, scale, sub, Mesh, Result, V};
use crate::{
    collision::{bvh::Bounds, Collider, Hit, Posed},
    operations::spatial::Surface,
};
use serde_json::{json, Value};

pub(super) struct Budget {
    nodes: Option<usize>,
    winding: usize,
    refits: usize,
}

impl Budget {
    pub fn new() -> Self {
        Self {
            nodes: Some(16_000_000),
            winding: 8_000_000,
            refits: 20_000_000,
        }
    }
}

pub(super) struct Model<'a> {
    shapes: Vec<Collider>,
    surfaces: Vec<Surface<'a>>,
}

impl<'a> Model<'a> {
    pub fn new(meshes: &[&'a Mesh]) -> Self {
        Self {
            shapes: meshes.iter().map(|m| Collider::new(m)).collect(),
            surfaces: meshes.iter().map(|m| Surface::new(m)).collect(),
        }
    }

    pub fn pose(&self) -> Pose<'_> {
        Pose {
            model: self,
            shapes: self
                .shapes
                .iter()
                .map(|c| c.posed(std::convert::identity))
                .collect(),
            blocker: None,
            offsets: vec![[0.; 3]; self.shapes.len()],
        }
    }

    pub fn open(&self) -> Vec<&str> {
        self.surfaces
            .iter()
            .filter(|s| !s.solid)
            .map(|s| s.mesh.name.as_str())
            .collect()
    }
}

pub(super) struct Pose<'a> {
    model: &'a Model<'a>,
    shapes: Vec<Posed<'a>>,
    offsets: Vec<V>,
    blocker: Option<usize>,
}

enum Outcome {
    Clear,
    Blocked(usize),
    Nearest(usize, Hit),
}

impl Pose<'_> {
    pub fn place(&mut self, i: usize, offset: V, budget: &mut Budget) -> Result<()> {
        if offset != self.offsets[i] {
            let shape = &self.model.shapes[i];
            budget.refits = budget
                .refits
                .checked_sub(shape.face_count())
                .ok_or("clearance search exceeded mesh refit budget")?;
            self.shapes[i] = shape.posed(|p| add(p, offset));
            self.offsets[i] = offset;
        }
        Ok(())
    }

    fn bounds(&self, i: usize) -> Bounds {
        let bounds = self.model.surfaces[i].bounds;
        Bounds {
            low: add(bounds.low, self.offsets[i]),
            high: add(bounds.high, self.offsets[i]),
        }
    }

    // Search only within the requested clearance. On final geometry,
    // start unbounded and tighten to the closest verified pair.
    fn query(&self, i: usize, mut limit: f64, budget: &mut Budget) -> Result<Outcome> {
        let start = self.bounds(i);
        let mut order: Vec<_> = (0..self.shapes.len())
            .filter(|&j| j != i)
            .map(|j| (start.gap2(&self.bounds(j)), j))
            .filter(|(d, _)| *d <= limit * limit)
            .collect();
        // Check the last obstruction first among overlapping boxes.
        let rank = |j: usize| (Some(j) != self.blocker, j);
        order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(rank(a.1).cmp(&rank(b.1))));
        let mut result = Outcome::Clear;
        let trial = limit.is_finite();
        let a = &self.model.surfaces[i];
        for (gap2, j) in order {
            if gap2 > limit * limit {
                break;
            }
            let b = &self.model.surfaces[j];
            let hit = self.shapes[i].closest_bounded(&self.shapes[j], limit, &mut budget.nodes)?;
            if hit.is_some_and(|h| h.distance == 0. || (trial && h.distance < limit)) {
                return Ok(Outcome::Blocked(j));
            }
            // Even when no triangle pair lies within the search radius,
            // disjoint surfaces may enclose one another.
            if gap2 == 0. {
                let offset = sub(self.offsets[j], self.offsets[i]);
                if a.encloses(b, offset, &mut budget.winding)?
                    || b.encloses(a, scale(offset, -1.), &mut budget.winding)?
                {
                    return Ok(Outcome::Blocked(j));
                }
            }
            if let Some(h) = hit.filter(|h| !trial && h.distance < limit) {
                limit = h.distance;
                result = Outcome::Nearest(j, h);
            }
        }
        Ok(result)
    }

    pub fn clear(&mut self, i: usize, gap: f64, budget: &mut Budget) -> Result<bool> {
        if let Outcome::Blocked(j) = self.query(i, gap, budget)? {
            self.blocker = Some(j);
            return Ok(false);
        }
        Ok(true)
    }

    pub fn verify(&self, i: usize, gap: f64, budget: &mut Budget) -> Result<Value> {
        let other = match self.query(i, f64::INFINITY, budget)? {
            Outcome::Nearest(j, hit) if hit.distance >= gap => {
                let neighbour = &self.model.surfaces[j].mesh.name;
                return Ok(json!({"neighbour":neighbour, "gapMm":hit.distance*1000.,
                    "pointsMm":[scale(hit.a,1000.),scale(hit.b,1000.)]}));
            }
            Outcome::Blocked(j) | Outcome::Nearest(j, _) => j,
            Outcome::Clear => return Err("missing neighbour".into()),
        };
        let name = &self.model.surfaces[i].mesh.name;
        let neighbour = &self.model.surfaces[other].mesh.name;
        Err(format!("rebuilt {name:?} fails clearance against {neighbour:?}").into())
    }
}
