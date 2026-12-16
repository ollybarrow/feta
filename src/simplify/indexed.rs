//! Decimate only disjoint, row-major rectangular patches. No edge welding,
//! vertex movement or changes to the number of connected components.
use crate::model::Indexed;
use std::collections::HashSet;

fn quad(a: usize, width: usize, reverse: bool) -> [u32; 6] {
    let (b, c) = if reverse { (width, 1) } else { (1, width) };
    let d = a + width + 1;
    [a, a + b, d, d, a + c, a].map(|i| i as u32)
}

fn midpoint<T: Copy + Into<f64>, const N: usize>(
    data: &[[T; N]],
    i: usize,
    step: usize,
    tolerance: f64,
) -> bool {
    (0..N)
        .map(|k| {
            let v = |j: usize| data[j][k].into();
            (v(i) - (v(i - step) + v(i + step)) * 0.5).powi(2)
        })
        .sum::<f64>()
        <= tolerance * tolerance
}

fn face(v: &[[f64; 3]], a: usize, b: usize, c: usize) -> [f64; 3] {
    let x = |i: usize| v[b][i] - v[a][i];
    let y = |i: usize| v[c][i] - v[a][i];
    [
        x(1) * y(2) - x(2) * y(1),
        x(2) * y(0) - x(0) * y(2),
        x(0) * y(1) - x(1) * y(0),
    ]
}

fn valid(m: &Indexed, old: [usize; 3], new: [usize; 3]) -> bool {
    let normal = |[a, b, c]: [usize; 3]| face(&m.positions, a, b, c);
    let (x, y) = (normal(old), normal(new));
    if (0..3).map(|i| x[i] * y[i]).sum::<f64>() <= 0. {
        return false;
    }
    m.texcoords.as_ref().is_none_or(|uv| {
        let area = |[a, b, c]: [usize; 3]| {
            let d = |i: usize, k: usize| uv[i][k] as f64 - uv[a][k] as f64;
            d(b, 0) * d(c, 1) - d(b, 1) * d(c, 0)
        };
        area(old) * area(new) > 0.
    })
}

fn key(p: [f64; 3]) -> [u32; 3] {
    p.map(|n| (n as f32 + 0.).to_bits())
}

struct Patch<'a> {
    mesh: &'a Indexed,
    seams: &'a HashSet<[u32; 3]>,
    chord: f64,
    base: usize,
}

impl Patch<'_> {
    // Replacing diagonals in a twisted strip can lift the surface even
    // when both edge midpoints are exact. Test both neighboring strips.
    fn flat(&self, i: usize, step: usize, j: usize) -> bool {
        let p = &self.mesh.positions;
        let twist = (0..3)
            .map(|c| (p[i - step][c] + p[j + step][c] - p[j - step][c] - p[i + step][c]) * 0.5)
            .map(|d| d * d)
            .sum::<f64>();
        twist <= self.chord * self.chord
    }
    fn samples(&self, n: usize, width: usize, step: usize, across: usize) -> Vec<usize> {
        let m = self.mesh;
        let mut removed = Vec::new();
        for col in 0..width {
            for row in 1..n - 1 {
                let i = self.base + row * step + col * across;
                if removed.last() != Some(&(i - step))
                    && !self.seams.contains(&key(m.positions[i]))
                    && midpoint(&m.positions, i, step, self.chord * 0.5)
                    && (col == 0 || self.flat(i, step, i - across))
                    && (col + 1 == width || self.flat(i, step, i + across))
                    && m.normals
                        .as_ref()
                        .is_none_or(|v| midpoint(v, i, step, 0.04))
                    && m.texcoords
                        .as_ref()
                        .is_none_or(|v| midpoint(v, i, step, 0.0001))
                    && m.colors
                        .as_ref()
                        .is_none_or(|v| midpoint(v, i, step, 0.001))
                {
                    removed.push(i);
                }
            }
        }
        removed
    }
}

fn select<T: Copy>(data: &[T], ids: &[usize]) -> Vec<T> {
    ids.iter().map(|&i| data[i]).collect()
}

pub(super) fn reduce(mesh: &mut Indexed, chord: f64) {
    let mut input = mesh.indices.as_slice();
    if input.len() < 12 || !input.len().is_multiple_of(6) {
        return;
    }
    let mut seen = HashSet::new();
    let seams = mesh
        .positions
        .iter()
        .copied()
        .map(key)
        .filter(|&p| !seen.insert(p))
        .collect();
    let mut base = 0;
    let mut remap: Vec<_> = (0..mesh.positions.len()).collect();
    while !input.is_empty() {
        let reverse = input[1] > input[4];
        let Some(cols) = (input[1].max(input[4]) as usize).checked_sub(base) else {
            return;
        };
        if cols < 2 || cols > mesh.positions.len() / 2 {
            return;
        }
        let mut rows = 1;
        let span = (cols - 1) * 6;
        while let Some(strip) = input.get(..span) {
            let start = base + (rows - 1) * cols;
            if !strip
                .as_chunks::<6>()
                .0
                .iter()
                .enumerate()
                .all(|(x, q)| *q == quad(start + x, cols, reverse))
            {
                break;
            }
            rows += 1;
            input = &input[span..];
        }
        if rows < 2 || base + rows * cols > mesh.positions.len() {
            return;
        }
        let patch = Patch {
            mesh,
            seams: &seams,
            chord,
            base,
        };
        let x = patch.samples(cols, rows, 1, cols);
        let y = patch.samples(rows, cols, cols, 1);
        // Collapse independent parallel edges. Adjacent strips share this
        // remap, including where only one side has a redundant sample.
        let (step, remove) = if x.len() > y.len() { (1, x) } else { (cols, y) };
        for i in remove {
            remap[i] = i - step;
        }
        base += rows * cols;
    }
    if base != mesh.positions.len() {
        return;
    }
    let ids: Vec<usize> = (0..base).filter(|&i| remap[i] == i).collect();
    if ids.len() == base {
        return;
    }
    let mut compact = vec![0; base];
    for (i, &old) in ids.iter().enumerate() {
        compact[old] = i as u32;
    }
    let mut output = Vec::new();
    for tri in mesh.indices.as_chunks::<3>().0 {
        let old = tri.map(|i| i as usize);
        let new = old.map(|i| remap[i]);
        let [a, b, c] = new;
        if a == b || b == c || c == a {
            continue;
        }
        if new != old && !valid(mesh, old, new) {
            return;
        }
        output.extend(new.map(|i| compact[i]));
    }
    mesh.positions = select(&mesh.positions, &ids);
    mesh.indices = output;
    mesh.texcoords = mesh.texcoords.as_ref().map(|v| select(v, &ids));
    mesh.normals = mesh.normals.as_ref().map(|v| select(v, &ids));
    mesh.colors = mesh.colors.as_ref().map(|v| select(v, &ids));
}
