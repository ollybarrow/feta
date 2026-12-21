//! Union overlapping spans exactly, then join equal adjacent faces. The
//! disjoint result can be used directly as native Feta boxes.
use crate::session::MAX_PARTS;
use std::array::from_fn;

type Block = [[i32; 2]; 3];

fn join(blocks: &mut Vec<Block>, axis: usize) {
    blocks.sort_unstable_by_key(|b| [b[(axis + 1) % 3], b[(axis + 2) % 3], b[axis]]);
    let mut count = 0;
    for i in 0..blocks.len() {
        let next = blocks[i];
        if count > 0 {
            let last = &mut blocks[count - 1];
            if last[axis][1] == next[axis][0] && (0..3).all(|j| j == axis || last[j] == next[j]) {
                last[axis][1] = next[axis][1];
                continue;
            }
        }
        blocks[count] = next;
        count += 1;
    }
    blocks.truncate(count);
}

pub(super) fn union(mut rows: Vec<[i32; 4]>) -> Result<(u64, Vec<Block>), String> {
    rows.sort_unstable();
    let mut blocks: Vec<Block> = Vec::new();
    let mut cells = 0;
    for [y, z, a, b] in rows {
        if let Some([x, yy, zz]) = blocks.last_mut() {
            if yy[0] == y && zz[0] == z && a <= x[1] {
                if b > x[1] {
                    cells += (b - x[1]) as u64;
                    x[1] = b;
                }
                continue;
            }
        }
        cells += (b - a) as u64;
        blocks.push([[a, b], [y, y + 1], [z, z + 1]]);
    }
    if blocks.is_empty() {
        return Err("empty envelope".into());
    }
    let mut alternate = blocks.clone();
    for axis in [2, 1, 0] {
        join(&mut blocks, axis);
    }
    for axis in [1, 2, 0] {
        join(&mut alternate, axis);
    }
    if alternate.len() < blocks.len() {
        blocks = alternate;
    }
    if blocks.len() > MAX_PARTS {
        return Err(format!("envelope needs {} boxes (limit {MAX_PARTS}), increase cell size or narrow the selection",blocks.len()));
    }
    blocks.sort_unstable();
    Ok((cells, blocks))
}

pub(super) fn metres(block: Block, cell: f64) -> [[f64; 3]; 2] {
    from_fn(|k| from_fn(|i| f64::from(block[i][k]) * cell))
}
