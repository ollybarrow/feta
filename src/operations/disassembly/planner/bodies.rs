use super::{Bounds, Fault, Options, DIRECTIONS};
use crate::{manufacture::topology::Geometry, model::Mesh};

#[derive(Copy, Clone, PartialEq, Eq)]
pub(super) struct Direction(pub(super) usize);

impl Direction {
    pub(super) fn parse(value: &str) -> Result<Self, Fault> {
        DIRECTIONS
            .iter()
            .position(|&d| d == value)
            .map(Self)
            .ok_or_else(|| format!("expected +x, -x, +y, -y, +z or -z, received {value:?}").into())
    }
    pub(super) fn axis(self) -> usize {
        [1, 0, 2][self.0 / 2]
    }
    pub(super) fn positive(self) -> bool {
        self.0 % 2 == 0
    }
    pub(super) fn sign(self) -> f64 {
        if self.positive() {
            1.
        } else {
            -1.
        }
    }
    // Measure both ends in the signed extraction frame.
    pub(super) fn ends(self, b: Bounds) -> [f64; 2] {
        let k = self.axis();
        if self.positive() {
            [b.low[k], b.high[k]]
        } else {
            [-b.high[k], -b.low[k]]
        }
    }
}

fn identifier(name: &str, tag: &str) -> bool {
    name.split(|c: char| !c.is_ascii_alphabetic())
        .any(|word| word.eq_ignore_ascii_case(tag))
}

fn hardware(name: &str) -> bool {
    [
        "bolt", "fastener", "nut", "screw", "washer", "rivet", "clip",
    ]
    .iter()
    .any(|tag| identifier(name, tag))
}

pub(super) struct Body<'a> {
    pub(super) name: &'a str,
    pub(super) bounds: Bounds,
    pub(super) fastener: bool,
    pub(super) directions: Vec<Direction>,
    pub(super) requires: Vec<usize>,
}
impl<'a> Body<'a> {
    pub(super) fn new(mesh: &'a Mesh) -> Result<Self, Fault> {
        let geometry = Geometry::new(mesh);
        let stats = geometry.analyze().stats;
        if !stats.watertight()
            || stats.inconsistent_edges != 0
            || stats.zero_volume_shells != 0
            || stats.non_orientable_components != 0
            || geometry.faces.is_empty()
        {
            return Err(format!(
                "part {:?} needs a closed, consistently wound solid for disassembly",
                mesh.name
            )
            .into());
        }
        let bounds = Bounds::of(
            mesh.indices
                .iter()
                .map(|&i| mesh.positions[i as usize].map(f64::from)),
        );
        Ok(Self {
            name: &mesh.name,
            bounds,
            fastener: hardware(&mesh.name),
            directions: (0..6).map(Direction).collect(),
            requires: vec![],
        })
    }

    fn volume(&self) -> f64 {
        (0..3)
            .map(|k| self.bounds.high[k] - self.bounds.low[k])
            .product()
    }
}

fn lookup(bodies: &[Body<'_>], name: &str) -> Result<usize, Fault> {
    bodies
        .iter()
        .position(|body| body.name == name)
        .ok_or_else(|| format!("unknown disassembly part {name:?}").into())
}

pub(super) fn configure(bodies: &mut [Body<'_>], options: &Options) -> Result<usize, Fault> {
    if let Some(names) = &options.fasteners {
        for b in bodies.iter_mut() {
            b.fastener = false;
        }
        for name in names {
            let i = lookup(bodies, name)?;
            if bodies[i].fastener {
                return Err(format!("duplicate fastener {name:?}").into());
            }
            bodies[i].fastener = true;
        }
    }
    let anchor = if let Some(name) = &options.anchor {
        lookup(bodies, name)?
    } else {
        // A named base is normally more useful than an oversized removable lid.
        let priority = |b: &Body<'_>| {
            (
                !b.fastener,
                b.name.eq_ignore_ascii_case("base"),
                identifier(b.name, "base"),
            )
        };
        (0..bodies.len())
            .max_by(|&i, &j| {
                priority(&bodies[i])
                    .cmp(&priority(&bodies[j]))
                    .then_with(|| bodies[i].volume().total_cmp(&bodies[j].volume()))
                    .then_with(|| j.cmp(&i))
            })
            .unwrap()
    };
    for (name, list) in &options.directions {
        let i = lookup(bodies, name)?;
        if i == anchor || list.is_empty() || list.len() > 6 {
            return Err(format!(
                "give one to six extraction directions for a moving part, got {name:?}"
            )
            .into());
        }
        let dirs = &mut bodies[i].directions;
        dirs.clear();
        for d in list {
            let dir = Direction::parse(d)?;
            if dirs.contains(&dir) {
                return Err(format!("duplicate direction for {name:?}").into());
            }
            dirs.push(dir);
        }
    }
    if options.before.len() > 4096 {
        return Err("at most 4096 ordering pairs".into());
    }
    for [a, b] in &options.before {
        let i = lookup(bodies, a)?;
        let j = lookup(bodies, b)?;
        if i == anchor || i == j || bodies[j].requires.contains(&i) {
            return Err("ordering pairs must be distinct, start with a moving part and never depend on themselves".into());
        }
        bodies[j].requires.push(i);
    }
    let mut sorted = vec![false; bodies.len()];
    for _ in 0..bodies.len() {
        let next = bodies
            .iter()
            .enumerate()
            .position(|(i, b)| !sorted[i] && b.requires.iter().all(|&j| sorted[j]));
        sorted[next.ok_or("cycle in disassembly ordering pairs")?] = true;
    }
    Ok(anchor)
}
