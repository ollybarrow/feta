//! Profile simplification changes cumulative arc length. Keep the source
//! texture coordinate and smooth normal at every retained lathe station.
use crate::model::{Lathe, Mesh, Shape};

fn lathe(shape: &Shape) -> Option<&Lathe> {
    match shape {
        Shape::Lathe(l) => Some(l),
        Shape::RadialPattern(p) => lathe(&p.shape),
        _ => None,
    }
}

fn rows(l: &Lathe) -> impl Iterator<Item = ([f64; 2], usize)> + '_ {
    l.profile
        .iter()
        .cycle()
        .take(l.profile.len() + usize::from(l.closed))
        .map(|&p| (p, l.segments + usize::from(p[1] > 0.)))
}

pub(super) fn transfer(a: &Shape, b: &Shape, high: &Mesh, low: &mut Mesh) {
    let (Some(old), Some(new)) = (lathe(a), lathe(b)) else {
        return;
    };
    if old.profile.len() == new.profile.len() {
        return;
    }
    let (mut src, mut dst) = (0, 0);
    while dst < low.positions.len() {
        let mut wanted = rows(new).peekable();
        for (pt, width) in rows(old) {
            if let Some(&(_, n)) = wanted.peek().filter(|(p, _)| *p == pt) {
                for j in dst..dst + n {
                    low.texcoords[j][1] = high.texcoords[src][1];
                    let t = low.texcoords[j][0] * (width - 1) as f32;
                    let left = src + t.floor() as usize;
                    let right = src + t.ceil() as usize;
                    let u = high.normals[left];
                    let v = high.normals[right];
                    let n: [f32; 3] = std::array::from_fn(|k| u[k] + t.fract() * (v[k] - u[k]));
                    let length = n.iter().map(|k| k * k).sum::<f32>().sqrt();
                    let cosine = (0..3).map(|k| low.normals[j][k] * n[k]).sum::<f32>();
                    if cosine > 0.6 * length {
                        low.normals[j] = n.map(|x| x / length);
                    }
                }
                dst += n;
                wanted.next();
            }
            src += width;
        }
        if wanted.next().is_some() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{generate, Part};

    #[test]
    fn shortened_profile_retains_the_original_uv_distance() {
        let mut part:Part=serde_json::from_str(r#"{"name":"cone","shape":{"type":"lathe",
            "origin":[0,0,0],"axis":[0,1,0],"segments":32,"profile":[[0,0],[0,1],[0.5,1.2],[1,1],[1,0]]}}"#).unwrap();
        let original = generate(&part).unwrap();
        let before = part.shape.clone();
        let Shape::Lathe(l) = &mut part.shape else {
            unreachable!()
        };
        l.profile.remove(2);
        l.segments = 12;
        let mut low = generate(&part).unwrap();
        assert_ne!(low.texcoords[12][1], original.texcoords[32][1]);
        transfer(&before, &part.shape, &original, &mut low);
        assert_eq!(low.texcoords[12], original.texcoords[32]);
        assert_eq!(low.texcoords[25], original.texcoords[98]);
        assert_eq!(low.texcoords[37], original.texcoords[130]);
        assert_eq!(low.texcoords.last().unwrap()[1], 1.);
    }
}
