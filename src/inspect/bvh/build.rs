use super::{Bounds, Bvh, Node, Triangle, MAX_DEPTH, V};

const BUCKETS: usize = 12;
const INF: V = V(f32::INFINITY, f32::INFINITY, f32::INFINITY);

impl Bounds {
    const EMPTY: Self = Self {
        lo: INF,
        hi: V(f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY),
    };

    fn extend(&mut self, other: Self) {
        self.lo = self.lo.min(other.lo);
        self.hi = self.hi.max(other.hi);
    }

    fn area(self) -> f32 {
        let V(x, y, z) = self.hi - self.lo;
        x * y + y * z + x * z
    }

    // A small conservative expansion keeps slab roundoff at shared edges from
    // rejecting triangles before the more precise intersection test.
    fn padded(self) -> Self {
        let e = (self.hi - self.lo) * (4. * f32::EPSILON);
        Self {
            lo: V::from((self.lo - e).array().map(f32::next_down)),
            hi: V::from((self.hi + e).array().map(f32::next_up)),
        }
    }
}

struct Item {
    bounds: Bounds,
    center: V,
    index: u32,
}

#[derive(Clone, Copy)]
struct Bin {
    bounds: Bounds,
    count: u32,
}

impl Bin {
    const EMPTY: Self = Self {
        bounds: Bounds::EMPTY,
        count: 0,
    };

    fn add(&mut self, other: Self) {
        self.bounds.extend(other.bounds);
        self.count += other.count;
    }

    fn cost(self) -> f32 {
        if self.count == 0 {
            f32::INFINITY
        } else {
            self.bounds.area() * self.count as f32
        }
    }
}

// Bin the triangle centers on every useful axis. Compare the combined
// surface-area cost of both children with the cost of retaining a leaf.
fn split(items: &mut [Item], bounds: Bounds) -> Option<usize> {
    let mut centers = Bounds::EMPTY;
    for item in items.iter() {
        centers.lo = centers.lo.min(item.center);
        centers.hi = centers.hi.max(item.center);
    }
    let mut best = bounds.area() * (items.len() - 1) as f32;
    let mut choice = None;
    for axis in 0..3 {
        let lo = centers.lo.array()[axis];
        let span = centers.hi.array()[axis] - lo;
        if span <= 0. {
            continue;
        }
        let scale = BUCKETS as f32 / span;
        let mut bins = [Bin::EMPTY; BUCKETS];
        for item in items.iter() {
            let index = ((item.center.array()[axis] - lo) * scale) as usize;
            let bin = &mut bins[index.min(BUCKETS - 1)];
            bin.bounds.extend(item.bounds);
            bin.count += 1;
        }
        let mut left = Bin::EMPTY;
        let mut costs = [0.; BUCKETS - 1];
        for i in 0..costs.len() {
            left.add(bins[i]);
            costs[i] = left.cost();
        }
        let mut right = Bin::EMPTY;
        for i in (0..costs.len()).rev() {
            right.add(bins[i + 1]);
            let cost = costs[i] + right.cost();
            if cost < best {
                best = cost;
                choice = Some((axis, lo, scale, i));
            }
        }
    }
    let (axis, lo, scale, cut) = choice?;
    let mut mid = 0;
    for i in 0..items.len() {
        let bucket = ((items[i].center.array()[axis] - lo) * scale) as usize;
        if bucket <= cut {
            items.swap(i, mid);
            mid += 1;
        }
    }
    (mid > 0 && mid < items.len()).then_some(mid)
}

fn leaf(items: &[Item], start: u32) -> Node {
    let mut bounds = Bounds::EMPTY;
    for item in items {
        bounds.extend(item.bounds);
    }
    Node {
        bounds: bounds.padded(),
        start,
        count: items.len() as u32,
    }
}

fn subdivide(nodes: &mut Vec<Node>, i: usize, items: &mut [Item], depth: usize) {
    if items.len() <= 4 || depth == MAX_DEPTH {
        return;
    }
    let Some(mid) = split(items, nodes[i].bounds) else {
        return;
    };
    let start = nodes[i].start;
    let child = nodes.len();
    nodes[i].start = child as u32;
    nodes[i].count = 0;
    let (left, right) = items.split_at_mut(mid);
    nodes.push(leaf(left, start));
    nodes.push(leaf(right, start + mid as u32));
    subdivide(nodes, child, left, depth + 1);
    subdivide(nodes, child + 1, right, depth + 1);
}

impl Bvh {
    pub(super) fn build(count: usize, vertices: impl Fn(usize) -> [V; 3]) -> Self {
        let mut items: Vec<_> = (0..count)
            .filter_map(|i| {
                let [a, b, c] = vertices(i);
                if (b - a).cross(c - a).array() == [0.; 3] {
                    return None;
                }
                let lo = a.min(b).min(c);
                let hi = a.max(b).max(c);
                Some(Item {
                    bounds: Bounds { lo, hi },
                    center: lo + (hi - lo) * 0.5,
                    index: i as u32,
                })
            })
            .collect();
        let mut nodes = Vec::with_capacity(items.len());
        if !items.is_empty() {
            nodes.push(leaf(&items, 0));
            subdivide(&mut nodes, 0, &mut items, 0);
        }
        let triangles = items
            .into_iter()
            .map(|item| Triangle {
                vertices: vertices(item.index as usize),
                index: item.index,
            })
            .collect();
        Self { nodes, triangles }
    }
}
