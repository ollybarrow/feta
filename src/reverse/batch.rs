//! Independent fits and distance tests can run in parallel. Always return
//! results in scene order, including the first error in that order.
use std::thread;

pub(super) fn map<T: Send, R: Send>(
    items: Vec<T>,
    f: impl Fn(T) -> Result<R, String> + Sync,
) -> Result<Vec<R>, String> {
    let n = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(4)
        .min(items.len());
    if n < 2 {
        return items.into_iter().map(f).collect();
    }
    let mut lanes: Vec<Vec<_>> = (0..n).map(|_| vec![]).collect();
    for (i, v) in items.into_iter().enumerate() {
        lanes[i % n].push((i, v));
    }
    let f = &f;
    thread::scope(|scope| {
        let workers: Vec<_> = lanes
            .into_iter()
            .map(|lane| {
                scope.spawn(move || lane.into_iter().map(|(i, v)| (i, f(v))).collect::<Vec<_>>())
            })
            .collect();
        let mut all = vec![];
        for worker in workers {
            all.extend(worker.join().map_err(|_| "geometry worker failed")?);
        }
        all.sort_unstable_by_key(|x| x.0);
        all.into_iter().map(|(_, v)| v).collect()
    })
}
