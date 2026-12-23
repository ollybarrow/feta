//! Bounded, derivative-free scalar search. Compare the initial value and
//! both endpoints explicitly so a boundary solution cannot be missed.
use super::Result;

pub(super) struct Best<T> {
    pub candidate: T,
    pub value: f64,
    pub score: f64,
    pub initial_score: f64,
    pub evaluations: usize,
}

pub(super) fn minimize<T>(
    initial: f64,
    mut lo: f64,
    mut hi: f64,
    limit: usize,
    mut trial: impl FnMut(f64, Option<&T>) -> Result<(f64, T)>,
) -> Result<Best<T>> {
    let (score, candidate) = trial(initial, None)?;
    let mut best = Best {
        candidate,
        value: initial,
        initial_score: score,
        score,
        evaluations: 1,
    };
    // Strict improvement keeps the input on a flat objective. Retain only
    // one complete candidate between trials, regardless of the budget.
    let mut sample = |x| -> Result<f64> {
        if x == initial {
            return Ok(score);
        }
        let (error, candidate) = trial(x, Some(&best.candidate))?;
        best.evaluations += 1;
        if error < best.score {
            best.value = x;
            best.score = error;
            best.candidate = candidate;
        }
        Ok(error)
    };
    sample(lo)?;
    sample(hi)?;
    const R: f64 = 0.618_033_988_749_894_9;
    let mut left = lo + (hi - lo) * (1. - R);
    let mut right = lo + (hi - lo) * R;
    let mut a = sample(left)?;
    let mut b = sample(right)?;
    // Each contraction reuses one interior point and costs one rebuild.
    for _ in 5..limit {
        if !(lo < left && left < right && right < hi) {
            break;
        }
        if a <= b {
            hi = right;
            (right, b) = (left, a);
            left = lo + (hi - lo) * (1. - R);
            a = sample(left)?;
        } else {
            lo = left;
            (left, a) = (right, b);
            right = lo + (hi - lo) * R;
            b = sample(right)?;
        }
    }
    Ok(best)
}
