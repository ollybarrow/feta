use super::{Body, Move, Step, DIRECTIONS};

// Work backwards. When a part comes to rest, it must clear not just the
// remaining parts but their *entire future travel*. For perpendicular moves
// this includes any part whose sweep comes across this extraction lane.
pub(super) fn park(bodies: &[Body<'_>], remaining: &[bool], moves: &[Move], gap: f64) -> Vec<Step> {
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
