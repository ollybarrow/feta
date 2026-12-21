//! Share frame selection and memory limits across render outputs.
use feta::operations::Fault;
use std::{ops::Range, thread};

pub(super) fn indices(
    frame: Option<usize>,
    range: Option<&str>,
    count: usize,
    [w, h]: [usize; 2],
) -> Result<Range<usize>, Fault> {
    let indices = match (frame, range) {
        (Some(_), Some(_)) => return Err("choose --range or --frame".into()),
        (Some(i), None) => i..i.saturating_add(1),
        (None, Some(spec)) => {
            let (start, end) = spec.split_once(':').ok_or("expected --range START:END")?;
            super::number(start)?..super::number(end)?
        }
        (None, None) => 0..count,
    };
    if indices.is_empty() || indices.end > count {
        return Err(
            format!("expected a nonempty frame range within 0:{count} (end excluded)").into(),
        );
    }
    if indices.len() > 3600 || indices.len().saturating_mul(w * h) > 256_000_000 {
        return Err(
            "export exceeds 3,600 frames or 256 megapixels. Use a shorter --range START:END".into(),
        );
    }
    Ok(indices)
}

// Each worker also needs its own depth and hit buffers. Keep large renders
// sequential and bound the number of live frames independently of film length.
pub(super) fn workers([w, h]: [usize; 2], pose_bytes: usize) -> usize {
    let limit = match w * h {
        0..=921_600 => 4,
        921_601..=2_073_600 => 2,
        _ => 1,
    };
    // A small preview may still animate a large textured assembly. Budget
    // concurrent copies independently of the output pixel count.
    let poses = ((256 << 20) / pose_bytes.max(1)).max(1);
    thread::available_parallelism()
        .map_or(1, usize::from)
        .min(limit)
        .min(poses)
}

pub(super) fn batch<T: Send>(
    range: std::ops::Range<usize>,
    render: &(impl Fn(usize) -> Result<T, String> + Sync),
) -> Result<Vec<T>, String> {
    if range.len() == 1 {
        return render(range.start).map(|p| vec![p]);
    }
    thread::scope(|scope| {
        let jobs: Vec<_> = range.map(|i| scope.spawn(move || render(i))).collect();
        jobs.into_iter()
            .map(|job| job.join().map_err(|_| "video render worker failed")?)
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batches_preserve_timeline_order_and_report_earliest_error() {
        let render = |i| Ok(vec![[i as u8; 4]]);
        let frames = batch(4..8, &render).unwrap();
        assert_eq!(frames, [4, 5, 6, 7].map(|n| vec![[n; 4]]));
        assert_eq!(batch(8..9, &render).unwrap(), [vec![[8; 4]]]);
        let failed = batch::<()>(9..12, &|i| Err(format!("failed at {i}")));
        assert_eq!(failed.unwrap_err(), "failed at 9");
        assert_eq!(workers([3840, 2160], 0), 1);
        assert_eq!(workers([160, 90], 512 << 20), 1);
        assert!(workers([160, 90], 128 << 20) <= 2);
    }
}
