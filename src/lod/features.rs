//! Thin printed marks are often open sheets just above a curved substrate.
//! Detect them by coherence of their normals, independent of names and units.
use crate::model::{Mesh, Scene, Shape};
type V = [f32; 3];

fn bounds(m: &Mesh) -> [V; 2] {
    let mut lo = m.positions[0];
    let mut hi = lo;
    for p in &m.positions {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    [lo, hi]
}

pub(super) fn size(high: &[&Mesh]) -> f32 {
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for mesh in high {
        let [a, b] = bounds(mesh);
        for i in 0..3 {
            lo[i] = lo[i].min(a[i]);
            hi[i] = hi[i].max(b[i]);
        }
    }
    (0..3).map(|i| hi[i] - lo[i]).fold(0., f32::max)
}

#[derive(Clone, Copy)]
pub(super) struct Feature {
    pub mark: bool,
    pub backing: bool,
    pub span: f32,
}

pub(super) fn classify(scene: &Scene, high: &[&Mesh]) -> Vec<Feature> {
    let boxes: Vec<_> = high.iter().map(|m| bounds(m)).collect();
    let mut marks = Vec::new();
    let mut features = Vec::new();
    for (i, (part, m)) in scene.parts.iter().zip(high).enumerate() {
        let mut mark = false;
        if matches!(part.shape, Shape::Mesh(_) | Shape::MeshBuffer(_)) {
            let mut dir = [0.; 3];
            for n in &m.normals {
                for k in 0..3 {
                    dir[k] += n[k];
                }
            }
            let length = dir.iter().map(|x| x * x).sum::<f32>().sqrt();
            if length > 0.64 * m.normals.len() as f32 {
                mark = true;
                marks.push((boxes[i], dir.map(|x| x / length)));
            }
        }
        let [a, b] = boxes[i];
        let span = (0..3).map(|k| b[k] - a[k]).fold(0., f32::max);
        features.push(Feature {
            mark,
            backing: false,
            span,
        });
    }
    for (i, p) in scene.parts.iter().enumerate() {
        let [lo, hi] = boxes[i];
        let margin = features[i].span * 0.04;
        features[i].backing = marks.iter().any(|([a, b], n)| {
            if (0..3).any(|j| hi[j] + margin < a[j] || lo[j] - margin > b[j]) {
                return false;
            }
            match &p.shape {
                Shape::SectionLoft(_) => true,
                Shape::Lathe(l) => {
                    let length = l.axis.iter().map(|x| x * x).sum::<f64>().sqrt();
                    let cos = (0..3).map(|k| l.axis[k] * n[k] as f64).sum::<f64>() / length;
                    cos.abs() > 0.96
                }
                _ => false,
            }
        });
    }
    features
}
