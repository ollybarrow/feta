mod bodies;
mod parking;

use super::{sweep::Sweeps, Fault, Options, Session, DIRECTIONS, MAX_PARTS};
use crate::{collision::bvh::Bounds, model::math::V};
use bodies::{configure, Body, Direction};
use parking::park;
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
