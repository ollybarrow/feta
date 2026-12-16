use super::{sweep::Sweeps, Fault, Options, Session, DIRECTIONS, MAX_PARTS};
use crate::{
    collision::bvh::Bounds,
    manufacture::topology::Geometry,
    model::{math::V, Mesh},
};
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Step {
    #[serde(skip)]
    pub index: usize,
    pub part: String,
    direction: &'static str,
    pub offset: V,
    pub distance_mm: f64,
    fastener: bool,
}
pub(super) struct Plan {
    pub anchor: String,
    pub gap: f64,
    pub steps: Vec<Step>,
    pub blocked: Vec<Value>,
}

#[derive(Copy, Clone, PartialEq, Eq)]
struct Direction(usize);

impl Direction {
    fn parse(value: &str) -> Result<Self, Fault> {
        DIRECTIONS
            .iter()
            .position(|&d| d == value)
            .map(Self)
            .ok_or_else(|| format!("expected +x, -x, +y, -y, +z or -z, received {value:?}").into())
    }
    fn axis(self) -> usize {
        [1, 0, 2][self.0 / 2]
    }
    fn positive(self) -> bool {
        self.0 % 2 == 0
    }
    fn sign(self) -> f64 {
        if self.positive() {
            1.
        } else {
            -1.
        }
    }
    // Measure both ends in the signed extraction frame.
    fn ends(self, b: Bounds) -> [f64; 2] {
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

struct Body<'a> {
    name: &'a str,
    bounds: Bounds,
    fastener: bool,
    directions: Vec<Direction>,
    requires: Vec<usize>,
}
impl<'a> Body<'a> {
    fn new(mesh: &'a Mesh) -> Result<Self, Fault> {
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

fn configure(bodies: &mut [Body<'_>], options: &Options) -> Result<usize, Fault> {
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

#[derive(Copy, Clone)]
struct Move {
    index: usize,
    direction: Direction,
}

// Among legal moves prefer accessible hardware, a requested service direction,
// then the shortest exit from the assembly's outside faces. Use scene order
// and the fixed direction order for deterministic ties.
fn candidates(
    bodies: &[Body<'_>],
    anchor: usize,
    all: Bounds,
    preferred: Option<Direction>,
) -> Vec<Move> {
    let mut moves = Vec::new();
    for (index, b) in bodies.iter().enumerate() {
        if index == anchor {
            continue;
        }
        for &direction in &b.directions {
            moves.push(Move { index, direction });
        }
    }
    let cost = |m: &Move| {
        let d = m.direction;
        d.ends(all)[1] - d.ends(bodies[m.index].bounds)[0]
    };
    moves.sort_by(|a, b| {
        bodies[b.index]
            .fastener
            .cmp(&bodies[a.index].fastener)
            .then_with(|| (preferred == Some(b.direction)).cmp(&(preferred == Some(a.direction))))
            .then_with(|| cost(a).total_cmp(&cost(b)))
    });
    moves
}

fn blockers(
    bodies: &[Body<'_>],
    remaining: &[bool],
    anchor: usize,
    sweeps: &mut Sweeps<'_>,
) -> Result<Vec<Value>, Fault> {
    let mut result = vec![];
    for (i, body) in bodies.iter().enumerate() {
        if i == anchor || !remaining[i] {
            continue;
        }
        let waiting: Vec<_> = body
            .requires
            .iter()
            .filter(|&&j| remaining[j])
            .map(|&j| bodies[j].name)
            .collect();
        let mut by_direction = json!({});
        for &d in &body.directions {
            let mut obstacles = vec![];
            for (j, other) in bodies.iter().enumerate() {
                if i != j && remaining[j] && sweeps.blocked(i, j, d.axis(), d.positive())? {
                    obstacles.push(other.name);
                }
            }
            by_direction[DIRECTIONS[d.0]] = json!(obstacles);
        }
        result.push(json!({"part":body.name,"waitingFor":waiting,"byDirection":by_direction}));
    }
    Ok(result)
}

// Work backwards. When a part comes to rest, it must clear not just the
// remaining parts but their *entire future travel*. For perpendicular moves
// this includes any part whose sweep comes across this extraction lane.
fn park(bodies: &[Body<'_>], remaining: &[bool], moves: &[Move], gap: f64) -> Vec<Step> {
    let mut envelopes: Vec<_> = bodies
        .iter()
        .zip(remaining)
        .filter(|(_, r)| **r)
        .map(|(b, _)| b.bounds)
        .collect();
    let mut steps = vec![];
    for &Move {
        index,
        direction: d,
    } in moves.iter().rev()
    {
        let b = &bodies[index];
        let k = d.axis();
        let mut envelope = b.bounds;
        let mut distance = gap;
        for &other in &envelopes {
            if (0..3).any(|j| {
                j != k && (other.low[j] >= b.bounds.high[j] || b.bounds.low[j] >= other.high[j])
            }) {
                continue;
            }
            distance = distance.max(d.ends(other)[1] - d.ends(b.bounds)[0] + gap);
        }
        let mut offset = [0.; 3];
        offset[k] = d.sign() * distance;
        if d.positive() {
            envelope.high[k] += distance;
        } else {
            envelope.low[k] -= distance;
        }
        envelopes.push(envelope);
        steps.push(Step {
            index,
            part: b.name.to_owned(),
            fastener: b.fastener,
            direction: DIRECTIONS[d.0],
            offset,
            distance_mm: distance * 1000.,
        });
    }
    steps.reverse();
    steps
}

pub(super) fn plan(source: &Session, options: &Options) -> Result<Plan, Fault> {
    let meshes = source.meshes();
    if !(2..=MAX_PARTS).contains(&meshes.len()) {
        return Err("disassembly requires 2 to 120 separately named parts".into());
    }
    let mut sweeps = Sweeps::new(meshes.clone())?;
    let mut bodies = meshes
        .into_iter()
        .map(Body::new)
        .collect::<Result<Vec<_>, _>>()?;
    let anchor = configure(&mut bodies, options)?;
    let all = Bounds::of(bodies.iter().flat_map(|b| [b.bounds.low, b.bounds.high]));
    let largest = (0..3).map(|k| all.high[k] - all.low[k]).fold(0., f64::max);
    let gap_mm = options
        .gap_mm
        .unwrap_or((largest * 150.).clamp(0.01, 100_000.));
    if !(0.01..=100_000.).contains(&gap_mm) {
        return Err("gapMm must be between 0.01 and 100000".into());
    }
    let gap = gap_mm * 0.001;
    let preferred = options
        .preferred_direction
        .as_deref()
        .map(Direction::parse)
        .transpose()?;
    let moves = candidates(&bodies, anchor, all, preferred);
    let mut remaining = vec![true; bodies.len()];
    let mut sequence = Vec::new();
    // Removing geometry can only open more paths. Retrying the same ordered
    // list after each release avoids a combinatorial search over permutations.
    while sequence.len() + 1 < bodies.len() {
        let mut chosen = None;
        'search: for &m in &moves {
            let i = m.index;
            if !remaining[i] || bodies[i].requires.iter().any(|&j| remaining[j]) {
                continue;
            }
            let d = m.direction;
            for (j, &present) in remaining.iter().enumerate() {
                if i != j && present && sweeps.blocked(i, j, d.axis(), d.positive())? {
                    continue 'search;
                }
            }
            chosen = Some(m);
            break;
        }
        let Some(m) = chosen else { break };
        remaining[m.index] = false;
        sequence.push(m);
    }
    let blocked = blockers(&bodies, &remaining, anchor, &mut sweeps)?;
    let steps = park(&bodies, &remaining, &sequence, gap);
    Ok(Plan {
        anchor: bodies[anchor].name.to_owned(),
        gap,
        steps,
        blocked,
    })
}
