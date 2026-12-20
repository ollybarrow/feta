//! Check each frame against the half-open interval of its selected shot.
//! Use one continuous frame clock, even at cuts.
use super::Input;
use geometry::contains;

pub fn frames(input: &mut Input<'_>, answer: &mut Vec<u8>) -> Option<()> {
    let shots = input.word()?;
    if shots > 128 {
        return None;
    }
    let mut ends = Vec::new();
    let mut total = 0;
    for _ in 0..shots {
        let duration = input.word()?;
        if duration == 0 || duration > 36_000 - total {
            return None;
        }
        total += duration;
        ends.push(total);
    }
    for frame in 0..total {
        let mut lo = 0;
        let mut hi = ends.len();
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if frame < ends[mid] {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        let start = if lo == 0 { 0 } else { ends[lo - 1] };
        if lo == ends.len() || !contains(start, ends[lo], frame) {
            return None;
        }
        answer.push(lo as u8);
        answer.extend_from_slice(&(frame - start).to_le_bytes());
    }
    Some(())
}
