//! Test only the requested surface pairs against the original export geometry.
use super::{
    space::Space,
    sweep::{Body, Travel},
    Pose,
};
use crate::motion::{checks::Check, clearance::Surfaces, Plan, Rig, Targets};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

struct Pair {
    a: usize,
    b: usize,
    check: usize,
    min: f64,
    common: Option<usize>,
}

pub(super) struct World {
    pub space: Space,
    bodies: Vec<Body>,
    pairs: Vec<Pair>,
    pub samples: usize,
    pub exhausted: bool,
    faces: usize,
    pub witness: Value,
}

enum Decision {
    Clear,
    Split,
    Blocked,
}

impl World {
    pub fn new(
        s: &Targets,
        bytes: &[u8],
        plan: &Plan,
        rig: &Rig,
        space: Space,
    ) -> Result<Self, String> {
        let mut names = BTreeSet::new();
        let mut groups = Vec::new();
        let mut count = 0;
        for (i, check) in plan.checks.iter().enumerate() {
            if let Check::Clearance { a, b, min, probe } = check {
                let set = Surfaces::new(s, a, b, *min, *probe)?;
                count += set.pairs();
                if count > 4096 {
                    return Err("narrow joint route to at most 4096 surface pairs".into());
                }
                names.extend(set.left.iter().chain(&set.right).cloned());
                groups.push((i, set));
            }
        }
        if groups.is_empty() {
            return Err("joint routing requires a clearance check".into());
        }
        let mut bodies = Vec::new();
        let mut index = BTreeMap::new();
        for (name, mesh) in s.colliders(bytes, &names)? {
            if mesh.face_count() == 0 {
                return Err(format!("empty surface {name}"));
            }
            index.insert(name.clone(), bodies.len());
            bodies.push(Body {
                rest: mesh.bounds(),
                owner: rig.owners.get(&name).copied(),
                name,
                mesh,
            });
        }
        let mut pairs = Vec::new();
        for (check, set) in groups {
            for l in &set.left {
                for r in &set.right {
                    let (a, b) = (index[l], index[r]);
                    let common = space.common(bodies[a].owner, bodies[b].owner);
                    pairs.push(Pair {
                        a,
                        b,
                        check,
                        min: set.min,
                        common,
                    });
                }
            }
        }
        Ok(Self {
            space,
            bodies,
            pairs,
            samples: 0,
            exhausted: false,
            faces: 0,
            witness: Value::Null,
        })
    }

    fn inspect(
        &mut self,
        values: &[f64],
        a: &[f64],
        b: &[f64],
        t: f64,
    ) -> Result<Decision, String> {
        self.samples += 1;
        if self.samples > 100_000 || self.samples * self.pairs.len() > 4_000_000 {
            self.exhausted = true;
            return Err("joint route pose budget reached".into());
        }
        let frames = self.space.frames(values);
        let bodies: Vec<_> = self.bodies.iter().map(|m| m.at(&frames)).collect();
        let mut decision = Decision::Clear;
        for p in &self.pairs {
            let (x, y) = (&bodies[p.a], &bodies[p.b]);
            let mut travel = Travel::default();
            for body in [x, y] {
                body.include(&self.space, &frames, a, b, p.common, &mut travel);
            }
            if x.separate(y, &travel, p.min) {
                continue;
            }
            let (left, right) = (&self.bodies[p.a], &self.bodies[p.b]);
            self.faces += left.mesh.face_count() + right.mesh.face_count();
            if self.faces > 100_000_000 {
                self.exhausted = true;
                return Err("joint route surface budget reached".into());
            }
            let threshold = p.min + travel.distance;
            if let Some(hit) = x.mesh().closest(y.mesh(), threshold) {
                let blocked = hit.distance == 0. || hit.distance < p.min;
                if !blocked && travel.distance == 0. {
                    continue;
                }
                self.witness = json!({"checkIndex":p.check,"a":left.name,"b":right.name,"min":p.min,
                    "distance":hit.distance,"points":[hit.a,hit.b],"fraction":t,
                    "reason":if blocked {"clearance"} else {"unresolved"}});
                if blocked {
                    return Ok(Decision::Blocked);
                }
                decision = Decision::Split;
            }
        }
        Ok(decision)
    }

    pub fn valid(&mut self, q: &Pose) -> Result<bool, String> {
        let v = self.space.values(q)?;
        Ok(matches!(self.inspect(&v, &v, &v, 0.)?, Decision::Clear))
    }

    pub fn edge(&mut self, a: &Pose, b: &Pose) -> Result<bool, String> {
        let start = self.space.values(a)?;
        let end = self.space.values(b)?;
        // Search extends from a known valid root. Confirm its new destination.
        if !matches!(self.inspect(&end, &end, &end, 1.)?, Decision::Clear) {
            return Ok(false);
        }
        self.interval(&start, &end, 0., 1., 0)
    }

    fn interval(
        &mut self,
        a: &[f64],
        b: &[f64],
        lo: f64,
        hi: f64,
        depth: u32,
    ) -> Result<bool, String> {
        // Drives are affine, so the entire chain shares one interpolation clock.
        let mid: Vec<_> = a.iter().zip(b).map(|(x, y)| (x + y) * 0.5).collect();
        let t = (lo + hi) * 0.5;
        match self.inspect(&mid, a, b, t)? {
            Decision::Clear => Ok(true),
            Decision::Blocked => Ok(false),
            Decision::Split if depth == 14 => Ok(false),
            Decision::Split => Ok(self.interval(a, &mid, lo, t, depth + 1)?
                && self.interval(&mid, b, t, hi, depth + 1)?),
        }
    }
}
