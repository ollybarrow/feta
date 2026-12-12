use super::meridian::{measure, Rows};
use crate::model::{math::*, Mesh};

#[derive(Clone, Default)]
struct Station {
    next: Option<usize>,
    previous: Option<usize>,
    cap_triangles: usize,
    triangles_to_next: usize,
}

// Each side triangle has two vertices on one ring and one on the next.
// The order of the same-ring edge gives the direction along the meridian.
fn connect(graph: &mut [Station], from: usize, to: usize) -> Option<()> {
    if graph[from].next.is_some_and(|x| x != to) || graph[to].previous.is_some_and(|x| x != from) {
        return None;
    }
    graph[from].next = Some(to);
    graph[from].triangles_to_next += 1;
    graph[to].previous = Some(from);
    Some(())
}

pub(super) fn trace(
    mesh: &Mesh,
    welded: &[usize],
    points: &[V],
    rows: &Rows,
    axis: V,
) -> Option<(Vec<[f64; 2]>, bool)> {
    let stations = measure(points, rows, axis)?;
    let mut graph = vec![Station::default(); stations.len()];
    for tri in mesh.indices.chunks_exact(3) {
        let i = *welded.get(tri[0] as usize)?;
        let j = *welded.get(tri[1] as usize)?;
        let k = *welded.get(tri[2] as usize)?;
        let [a, b, c] = [i, j, k].map(|idx| rows.ids[idx]);
        if a == b && b == c {
            graph[a].cap_triangles += 1;
            continue;
        }
        let (source, target, s, t) = if a == b {
            (a, c, i, j)
        } else if b == c {
            (b, a, j, k)
        } else if c == a {
            (c, b, k, i)
        } else {
            return None;
        };
        if dot(cross(points[s], points[t]), axis) > 0. {
            connect(&mut graph, source, target)?;
        } else {
            connect(&mut graph, target, source)?;
        }
    }
    let first = graph.iter().position(|n| n.previous.is_none());
    let closed = first.is_none();
    let start = first.unwrap_or_else(|| {
        (0..graph.len())
            .min_by(|&i, &j| {
                stations[i][0]
                    .total_cmp(&stations[j][0])
                    .then_with(|| stations[j][1].total_cmp(&stations[i][1]))
            })
            .unwrap()
    });
    let mut profile = Vec::new();
    let mut idx = start;
    let mut seen = vec![false; graph.len()];
    loop {
        if seen[idx] {
            if !closed || idx != start {
                return None;
            }
            break;
        }
        seen[idx] = true;
        let n = &graph[idx];
        let p = stations[idx];
        if p[1] == 0. && n.next.is_some() && n.previous.is_some() {
            return None;
        }
        // An end cap triangulated as a polygon has no pole vertex.
        if n.cap_triangles > 0 {
            if n.cap_triangles != rows.segments - 2
                || (n.next.is_some() && n.previous.is_some())
                || p[1] == 0.
            {
                return None;
            }
            if n.previous.is_none() {
                profile.push([p[0], 0.]);
            }
        }
        profile.push(p);
        let Some(next) = n.next else {
            if n.cap_triangles > 0 {
                profile.push([p[0], 0.]);
            }
            break;
        };
        let band = if p[1] == 0. || stations[next][1] == 0. {
            1
        } else {
            2
        };
        if n.triangles_to_next != rows.segments * band {
            return None;
        }
        idx = next;
    }
    if seen.contains(&false) || profile.len() > 1024 || (closed && profile.len() < 3) {
        return None;
    }
    Some((profile, closed))
}
