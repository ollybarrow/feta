//! A material batch can contain hardware from physically separate axles.
//! Partition only disconnected batches that cross motion boundaries.
use super::{geometry::*, rolling};
use crate::inspect::import::{self, Imported};

pub fn prepare(input: Imported) -> Result<Imported, String> {
    let ms = &input.meshes;
    if ms.len() > 4096 {
        return Err("analysis supports at most 4096 parts".into());
    }
    let wheels = rolling::detect(ms);
    if wheels.len() < 2 || wheels.len() > 32 {
        return Ok(input);
    }
    let mut split = vec![false; ms.len()];
    for (i, m) in ms.iter().enumerate() {
        if wheels.iter().any(|w| w.members.contains(&i)) {
            continue;
        }
        let mut hubs = 0;
        for wheel in &wheels {
            if m.positions
                .iter()
                .any(|p| length(sub(p.map(f64::from), wheel.center)) < 0.6 * wheel.radius)
            {
                hubs += 1;
            }
        }
        // Control clusters and fasteners can span the stationary frame and steering assembly.
        let tall = if let [a, b] = wheels.as_slice() {
            let (lo, hi) = bounds(m, [0., 1., 0.]);
            let (x0, x1) = bounds(m, a.axis);
            let r = a.radius.max(b.radius);
            hi - a.center[1] > 1.9 * r && hi - lo > r && x1 - x0 > r
        } else {
            false
        };
        split[i] = hubs >= 2 || tall;
    }
    if !split.iter().any(|t| *t) {
        return Ok(input);
    }
    import::selected(input, &split)
}
