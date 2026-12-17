use super::{arg, bounds, Bounds, Fault, Mesh, V};
use crate::model::math::{add, scale, sub};
use serde_json::{json, Value};

/// A feasible placement can slide towards -X and then -Y until it touches
/// a wall or obstacle. Try those breakpoints and sweep the blocked Z ranges.
pub(super) fn place(meshes: &[&Mesh], args: &Value, clearance: f64) -> Result<Value, Fault> {
    let min: V = arg(args, "min")?;
    let max: V = arg(args, "max")?;
    let size: V = arg(args, "size")?;
    for i in 0..3 {
        if min[i] >= max[i]
            || min[i] < -1e9
            || max[i] > 1e9
            || size[i] <= 0.
            || size[i] > 1e9
            || min[i] + size[i] == min[i]
            || max[i] - size[i] == max[i]
        {
            return Err(
                "use min < max, positive representable size and coordinates within ±1e9 m".into(),
            );
        }
    }
    let lo = add(min, [clearance; 3]);
    let hi = sub(max, [clearance; 3]);
    let obstacles: Vec<_> = meshes.iter().map(|m| bounds(m)).collect();
    let mut padded: Vec<_> = obstacles
        .iter()
        .map(|b| Bounds {
            low: sub(b.low, [clearance; 3]),
            high: add(b.high, [clearance; 3]),
        })
        .filter(|b| (0..3).all(|i| b.high[i] > lo[i] && b.low[i] < hi[i]))
        .collect();
    padded.sort_by(|a, b| a.low[2].total_cmp(&b.low[2]));
    let starts = |axis: usize| {
        let mut v = vec![lo[axis]];
        v.extend(padded.iter().map(|b| b.high[axis]));
        v.retain(|&x| x + size[axis] <= hi[axis]);
        v.sort_by(f64::total_cmp);
        v.dedup();
        v
    };
    let xs = starts(0);
    let ys = starts(1);
    let mut report = json!({"method":"axis_aligned_bounds","units":"m","found":false,"size":size,"clearance":clearance});
    for x in xs {
        let row: Vec<_> = padded
            .iter()
            .filter(|b| b.low[0] < x + size[0] && b.high[0] > x)
            .collect();
        for &y in &ys {
            let mut z = lo[2];
            for b in &row {
                if b.low[2] >= z + size[2] {
                    break;
                }
                if b.low[1] < y + size[1] && b.high[1] > y {
                    z = z.max(b.high[2]);
                }
            }
            if z + size[2] <= hi[2] {
                let low = [x, y, z];
                let high = add(low, size);
                report["found"] = json!(true);
                report["bounds"] = json!([low, high]);
                report["center"] = json!(scale(add(low, high), 0.5));
                return Ok(report);
            }
        }
    }
    Ok(report)
}
