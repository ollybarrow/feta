//! A* in joint progress space. The maximum remaining travel is a consistent
//! lower bound because no path can advance more than once per tick.
use super::{
    sweep::{Stats, Sweep},
    Path, State,
};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap},
};

pub(super) fn solve(
    paths: &[Path],
    goal: State,
    pairs: &mut [Sweep],
    stats: &mut Stats,
) -> Result<Vec<State>, String> {
    let start = [0; 4];
    let bound = |s: State| (0..4).map(|i| goal[i] - s[i]).max().unwrap();
    // Equal finish estimates prefer more total progress, then input order.
    let rank = |s: State, elapsed: usize| {
        (
            Reverse(elapsed + bound(s)),
            s.iter().sum::<usize>(),
            s,
            elapsed,
        )
    };
    let mut open = BinaryHeap::from([rank(start, 0)]);
    let mut reached = BTreeMap::from([(start, (0, start))]);
    while let Some((_, _, position, tick)) = open.pop() {
        if reached[&position].0 != tick {
            continue;
        }
        stats.expanded += 1;
        if position == goal {
            let mut route = vec![position];
            while *route.last().unwrap() != start {
                route.push(reached[route.last().unwrap()].1);
            }
            route.reverse();
            return Ok(route);
        }
        // Each nonempty subset of unfinished motions may advance together.
        // All-wait cannot clear an obstacle, and arrived payloads stay put.
        let active = (0..4).fold(0usize, |mask, i| {
            mask | (usize::from(position[i] < goal[i]) << i)
        });
        // A limited move can leave a rest pose later, but must complete
        // the entire ramp once started. Progress alone determines this set.
        let mut required = 0;
        for (i, path) in paths.iter().enumerate() {
            if path.profile.is_some() && position[i] > 0 && !path.stops.contains(&position[i]) {
                required |= 1 << i;
            }
        }
        let mut mask = active;
        'action: while mask != 0 {
            if mask & required != required {
                mask = (mask - 1) & active;
                continue;
            }
            let next = std::array::from_fn(|i| position[i] + ((mask >> i) & 1));
            mask = (mask - 1) & active;
            if reached.get(&next).is_some_and(|entry| entry.0 <= tick + 1) {
                continue;
            }
            for pair in pairs.iter_mut() {
                if !pair.clear(position, next, stats)? {
                    continue 'action;
                }
            }
            reached.insert(next, (tick + 1, position));
            if reached.len() > 100_000 {
                return Err("coordination search exceeded 100000 states, reduce travel frames or payload count".into());
            }
            open.push(rank(next, tick + 1));
        }
    }
    if paths.iter().any(|p| p.profile.is_some()) {
        return Err("no schedule clears the swept boxes with these ramps, add a rest waypoint or revise the paths or timing".into());
    }
    Err(
        "no schedule clears the swept boxes on these paths, change waypoints or travel frames"
            .into(),
    )
}
