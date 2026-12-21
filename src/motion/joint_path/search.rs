//! Deterministic bidirectional RRT-Connect for one leg between required poses.
use super::Pose;

const STEP: f64 = 0.2;

// Give a full hinge turn and a full slider stroke equal weight. A driven
// limit can pin a control, in which case it contributes no search dimension.
pub(super) fn distance(a: &Pose, b: &Pose, bounds: &[[f64; 2]]) -> f64 {
    a.iter()
        .zip(b)
        .zip(bounds)
        .map(|((&x, &y), &[lo, hi])| {
            if hi > lo {
                ((x - y) / (hi - lo)).powi(2)
            } else {
                0.
            }
        })
        .sum::<f64>()
        .sqrt()
}

pub(super) fn sample(i: usize, bounds: &[[f64; 2]]) -> Pose {
    // Each tree sees every other Halton point. Odd bases keep both subsequences
    // spread over the full interval even on the first axis.
    let primes = [3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41];
    bounds
        .iter()
        .zip(primes)
        .map(|(&[lo, hi], base)| {
            let mut n = i;
            let mut place = 1.;
            let mut t = 0.;
            while n > 0 {
                place /= base as f64;
                t += (n % base) as f64 * place;
                n /= base;
            }
            lo + (hi - lo) * t
        })
        .collect()
}

struct Node {
    pose: Pose,
    parent: usize,
}

fn nearest(tree: &[Node], target: &Pose, bounds: &[[f64; 2]]) -> usize {
    tree.iter()
        .enumerate()
        .map(|(i, node)| (i, distance(&node.pose, target, bounds)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap()
        .0
}

fn extend(
    tree: &mut Vec<Node>,
    parent: usize,
    target: &Pose,
    bounds: &[[f64; 2]],
    edge: &mut impl FnMut(&Pose, &Pose) -> Result<bool, String>,
) -> Result<Option<usize>, String> {
    let from = &tree[parent].pose;
    if from == target {
        return Ok(Some(parent));
    }
    let d = distance(from, target, bounds);
    let pose = if d <= STEP {
        target.clone()
    } else {
        from.iter()
            .zip(target)
            .map(|(&x, &y)| x + (y - x) * (STEP / d))
            .collect()
    };
    // Rounding can leave a very small or offset interval unchanged.
    if &pose == from || !edge(from, &pose)? {
        return Ok(None);
    }
    tree.push(Node { pose, parent });
    Ok(Some(tree.len() - 1))
}

fn trace(tree: &[Node], mut i: usize) -> Vec<Pose> {
    let mut chain = vec![tree[i].pose.clone()];
    while i != 0 {
        i = tree[i].parent;
        chain.push(tree[i].pose.clone());
    }
    chain
}

fn shortcut(
    path: &[Pose],
    edge: &mut impl FnMut(&Pose, &Pose) -> Result<bool, String>,
) -> Result<Vec<Pose>, String> {
    let mut result = vec![path[0].clone()];
    let mut i = 0;
    let mut probes = 128;
    while i + 1 < path.len() {
        let mut next = i + 1;
        // The direct edge was already rejected by the caller.
        let end = path.len() - usize::from(i == 0);
        for j in (i + 2..end).rev().take(probes) {
            probes -= 1;
            if edge(&path[i], &path[j])? {
                next = j;
                break;
            }
        }
        result.push(path[next].clone());
        i = next;
    }
    result.dedup();
    Ok(result)
}

pub(super) fn connect(
    start: &Pose,
    goal: &Pose,
    bounds: &[[f64; 2]],
    iterations: usize,
    mut edge: impl FnMut(&Pose, &Pose) -> Result<bool, String>,
) -> Result<Option<Vec<Pose>>, String> {
    let root = |p: &Pose| {
        vec![Node {
            pose: p.clone(),
            parent: 0,
        }]
    };
    let (mut left, mut right) = (root(start), root(goal));
    for i in 0..iterations {
        let (a, b) = if i % 2 == 0 {
            (&mut left, &mut right)
        } else {
            (&mut right, &mut left)
        };
        let target = sample(i + 1, bounds);
        let parent = nearest(a, &target, bounds);
        let Some(ia) = extend(a, parent, &target, bounds, &mut edge)? else {
            continue;
        };
        let join = &a[ia].pose;
        let mut ib = nearest(b, join, bounds);
        // The normalized box has diagonal at most sqrt(12). Bound growth
        // explicitly as well, retaining valid partial branches for later.
        for _ in 0..20 {
            let Some(next) = extend(b, ib, join, bounds, &mut edge)? else {
                break;
            };
            ib = next;
            if b[ib].pose == *join {
                let mut path = trace(a, ia);
                path.reverse();
                path.extend(trace(b, ib).into_iter().skip(1));
                if i % 2 == 1 {
                    path.reverse();
                }
                return shortcut(&path, &mut edge).map(Some);
            }
        }
    }
    Ok(None)
}
