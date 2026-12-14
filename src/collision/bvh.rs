//! Partition once by the rest pose. Refit boxes bottom up for each new pose.
use super::{Positions, V};
use std::ops::Range;

pub(crate) enum Node {
    Leaf(Range<usize>),
    Branch(usize, usize),
}

pub(crate) type Face = [u32; 3];

#[derive(Copy, Clone)]
pub(crate) struct Bounds {
    pub(crate) low: V,
    pub(crate) high: V,
}

impl Bounds {
    pub fn of(points: impl IntoIterator<Item = V>) -> Self {
        let mut low = [f64::INFINITY; 3];
        let mut high = [f64::NEG_INFINITY; 3];
        for point in points {
            for i in 0..3 {
                low[i] = low[i].min(point[i]);
                high[i] = high[i].max(point[i]);
            }
        }
        Self { low, high }
    }

    pub fn gap2(&self, other: &Self) -> f64 {
        let mut total = 0.0;
        for i in 0..3 {
            let gap = (self.low[i] - other.high[i])
                .max(other.low[i] - self.high[i])
                .max(0.);
            total += gap * gap;
        }
        total
    }

    pub fn span(&self) -> f64 {
        (0..3).map(|i| self.high[i] - self.low[i]).sum()
    }

    pub fn magnitude(&self) -> f64 {
        self.low
            .into_iter()
            .chain(self.high)
            .map(f64::abs)
            .fold(1., f64::max)
    }
}

// The root is always last, allowing a single forward pass for refitting.
pub(crate) fn build(
    nodes: &mut Vec<Node>,
    start: usize,
    faces: &mut [Face],
    positions: &Positions,
) -> usize {
    let node = if faces.len() <= 4 {
        Node::Leaf(start..start + faces.len())
    } else {
        let center = |f: &Face, i: usize| {
            let [a, b, c] = *f;
            positions[a as usize][i] + positions[b as usize][i] + positions[c as usize][i]
        };
        let bounds = Bounds::of(faces.iter().map(|f| std::array::from_fn(|i| center(f, i))));
        let span = |&i: &usize| bounds.high[i] - bounds.low[i];
        let axis = (0..3).max_by(|a, b| span(a).total_cmp(&span(b))).unwrap();
        let middle = faces.len() / 2;
        faces.select_nth_unstable_by(middle, |a, b| center(a, axis).total_cmp(&center(b, axis)));
        let (left, right) = faces.split_at_mut(middle);
        Node::Branch(
            build(nodes, start, left, positions),
            build(nodes, start + middle, right, positions),
        )
    };
    nodes.push(node);
    nodes.len() - 1
}

pub(crate) fn refit(nodes: &[Node], faces: &[Face], points: &Positions) -> Vec<Bounds> {
    let mut bounds: Vec<Bounds> = Vec::with_capacity(nodes.len());
    for node in nodes {
        let area = match node {
            Node::Leaf(range) => Bounds::of(
                faces[range.clone()]
                    .iter()
                    .flatten()
                    .map(|&index| points[index as usize]),
            ),
            &Node::Branch(a, b) => {
                let (a, b) = (bounds[a], bounds[b]);
                Bounds::of([a.low, b.low, a.high, b.high])
            }
        };
        bounds.push(area);
    }
    bounds
}
