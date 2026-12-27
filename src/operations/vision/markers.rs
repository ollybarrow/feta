//! Find isolated dot centroids and preserve their grid correspondence.
use super::{
    image_fields,
    mask::{Mask, Source},
    Result,
};
use serde_json::{json, Value};

pub(in crate::operations) fn schema() -> Value {
    let mut fields = image_fields();
    fields.as_object_mut().unwrap().remove("crop");
    fields["imageBase64"]["description"] = json!(
        "PNG or JPEG of isolated dots with a clear border. Use at most 4,194,304 pixels. Diagonally touching pixels count as connected."
    );
    for key in ["rows", "columns"] {
        fields[key] = json!({"type":"integer","minimum":2,"maximum":64});
    }
    fields["order"] = json!({"type":"string","enum":["rows","columns","epipolar"],"default":"rows",
        "description":"Use disjoint rows or columns. In later views epipolar matches unordered, possibly incomplete dots to the complete first view. Keep the full rows and columns."});
    json!({"type":"object","required":["imageBase64","rows","columns"],
        "description":"Grid dimensions refer to the full survey, even in partial views. Pixel centres start at (0.5, 0.5).",
        "properties":fields,"additionalProperties":false})
}

pub(in crate::operations) fn extract(mut value: Value) -> Result<Vec<Vec<[f64; 2]>>> {
    let fields = value.as_object_mut().ok_or("expected a marker grid")?;
    if fields.contains_key("crop") {
        return Err("use the full calibrated image for markers".into());
    }
    let mut size = |key: &str| {
        fields
            .remove(key)
            .and_then(|n| n.as_u64())
            .filter(|n| (2..=64).contains(n))
            .ok_or_else(|| format!("marker {key} must be 2..64"))
    };
    let rows = size("rows")? as usize;
    let columns = size("columns")? as usize;
    let vertical = match fields.remove("order") {
        None => false,
        Some(v) if v == "rows" => false,
        Some(v) if v == "columns" => true,
        _ => return Err("marker order must be rows or columns".into()),
    };
    let mask = serde_json::from_value::<Source>(value)?.decode()?;
    let mut dots = components(mask, rows * columns)?;

    if dots.len() != rows * columns {
        return Err(format!(
            "found {} isolated markers, expected {}",
            dots.len(),
            rows * columns
        )
        .into());
    }

    // Sorting only by centre could silently swap markers in tilted views.
    // Require a separating cut between consecutive bands and adjacent dots.
    let (across, along, length) = if vertical {
        (0, 1, rows)
    } else {
        (1, 0, columns)
    };
    dots.sort_unstable_by_key(|dot| dot.low[across]);
    let mut grid = vec![vec![[0.; 2]; columns]; rows];
    let mut previous = 0;
    for (i, band) in dots.chunks_exact_mut(length).enumerate() {
        if band[0].low[across] <= previous {
            return Err("overlapping marker bands, try the other order or supply pixels".into());
        }
        band.sort_unstable_by_key(|dot| dot.low[along]);
        let mut last = 0;
        for (j, dot) in band.iter().enumerate() {
            if dot.low[along] <= last {
                return Err("overlapping marker positions within a band".into());
            }
            last = dot.high[along];
            previous = previous.max(dot.high[across]);
            let (row, col) = if vertical { (j, i) } else { (i, j) };
            grid[row][col] = dot.centre;
        }
    }
    Ok(grid)
}

// Only the epipolar path permits missing dots. The caller has already
// validated the complete first grid and supplies its dimensions.
pub(in crate::operations) fn unordered(
    mut value: Value,
    rows: usize,
    columns: usize,
) -> Result<Vec<[f64; 2]>> {
    let fields = value.as_object_mut().ok_or("expected a marker grid")?;
    if fields.contains_key("crop") || fields.remove("order") != Some(json!("epipolar")) {
        return Err("expected a full calibrated image with epipolar matching".into());
    }
    for (key, size) in [("rows", rows), ("columns", columns)] {
        if fields.remove(key).and_then(|n| n.as_u64()) != Some(size as u64) {
            return Err(format!("expected the first view's {size} {key}").into());
        }
    }
    let mask = serde_json::from_value::<Source>(value)?.decode()?;
    let dots = components(mask, rows * columns)?;
    if dots.is_empty() {
        return Err("expected at least one visible marker".into());
    }
    Ok(dots.into_iter().map(|dot| dot.centre).collect())
}

struct Dot {
    low: [usize; 2],
    high: [usize; 2],
    centre: [f64; 2],
}

fn components(mut mask: Mask, count: usize) -> Result<Vec<Dot>> {
    if mask.border {
        return Err("include background on all sides of the marker grid".into());
    }
    let width = mask.width;
    let mut dots = Vec::with_capacity(count);
    let mut stack = Vec::new();
    for start in 0..mask.bits.len() {
        if !std::mem::take(&mut mask.bits[start]) {
            continue;
        }
        if dots.len() == count {
            return Err("extra markers, check dimensions and threshold".into());
        }
        stack.push(start);
        let mut low = [width, mask.height];
        let mut high = [0; 2];
        let mut sum = [0.; 2];
        let mut area = 0.;
        while let Some(i) = stack.pop() {
            area += 1.;
            for (axis, coord) in [i % width, i / width].into_iter().enumerate() {
                low[axis] = low[axis].min(coord);
                high[axis] = high[axis].max(coord);
                sum[axis] += coord as f64 + 0.5;
            }
            // The clear border keeps all eight neighbours in the image.
            // Clear each pixel as it enters the stack so it is counted once.
            for mid in [i - width, i, i + width] {
                for j in mid - 1..=mid + 1 {
                    if std::mem::take(&mut mask.bits[j]) {
                        stack.push(j);
                    }
                }
            }
        }
        dots.push(Dot {
            low,
            high,
            centre: sum.map(|s| s / area),
        });
    }
    Ok(dots)
}

#[cfg(test)]
mod tests;
