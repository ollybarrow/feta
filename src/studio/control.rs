mod process;
mod state;
pub(crate) use state::{status, submit};

use feta::operations::Fault;
use state::{update, State};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Default)]
pub(super) struct Control {
    root: PathBuf,
    calls: Arc<AtomicUsize>,
    limit: Option<usize>,
    deadline: Option<Instant>,
}

pub(super) fn fault(code: &str, message: &str) -> Fault {
    Fault {
        code: code.to_owned(),
        ..message.into()
    }
}

pub(super) fn interrupted(error: &Fault) -> bool {
    matches!(error.code.as_str(), "cancelled" | "redirect" | "budget")
}

const POLL: Duration = Duration::from_millis(100);

impl Control {
    pub fn open(&mut self, root: &Path) -> Result<(), Fault> {
        self.root = root.to_path_buf();
        State::default().save(root)
    }

    pub fn close(&self) -> Result<(), Fault> {
        update(&self.root, |s| {
            s.closed = true;
            s.paused = false;
            Ok(())
        })
    }

    pub fn freeze(&self, revision: usize) -> Result<(), Fault> {
        update(&self.root, |s| {
            s.verify(revision)?;
            s.measurements_frozen = true;
            Ok(())
        })
    }

    pub fn limit(&mut self, calls: usize, seconds: u64) {
        self.limit = Some(calls);
        self.deadline = Instant::now().checked_add(Duration::from_secs(seconds));
    }

    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    pub fn remaining(&self) -> usize {
        self.limit
            .unwrap_or(usize::MAX)
            .saturating_sub(self.calls())
    }

    pub fn exhausted(&self) -> bool {
        self.remaining() == 0 || self.expired()
    }

    fn expired(&self) -> bool {
        self.deadline.is_some_and(|t| Instant::now() >= t)
    }

    fn wait(&self, expected: Option<usize>) -> Result<State, Fault> {
        loop {
            let s = State::read(&self.root)?;
            s.verify(expected.unwrap_or(s.instructions.len()))?;
            if !s.paused {
                return Ok(s);
            }
            if self.expired() {
                return Err(fault("budget", "Studio time budget exhausted while paused"));
            }
            thread::sleep(POLL);
        }
    }

    pub fn revision(&self) -> Result<usize, Fault> {
        Ok(self.wait(None)?.instructions.len())
    }

    pub fn check(&self, revision: usize) -> Result<(), Fault> {
        self.wait(Some(revision)).map(|_| ())
    }

    pub fn instructions(&self, revision: usize) -> Result<Vec<String>, Fault> {
        Ok(self.wait(Some(revision))?.instructions)
    }

    /// Final publication and a competing redirect have one ordering. A
    /// successful submission can never be silently overtaken by acceptance.
    pub fn publish<T>(
        &self,
        revision: usize,
        publish: impl FnOnce() -> Result<T, Fault>,
    ) -> Result<T, Fault> {
        let mut publish = Some(publish);
        loop {
            self.check(revision)?;
            let result = update(&self.root, |s| {
                s.verify(revision)?;
                if s.paused {
                    return Ok(None);
                }
                let result = publish.take().unwrap()()?;
                s.closed = true;
                Ok(Some(result))
            })?;
            if let Some(result) = result {
                return Ok(result);
            }
        }
    }

    pub fn is_root(&self, path: &Path) -> bool {
        self.root == path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_changes_are_ordered_and_prevent_stale_handoff() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut control = Control::default();
        control.open(root).unwrap();
        thread::scope(|scope| {
            for n in 1..=8 {
                scope.spawn(move || submit(root, "redirect", Some(&n.to_string())).unwrap());
            }
        });
        let state = status(root).unwrap();
        assert_eq!(state["pending"], 8);
        let mut changes = control.instructions(8).unwrap();
        changes.sort();
        assert_eq!(changes, ["1", "2", "3", "4", "5", "6", "7", "8"]);
        let result = control.publish::<()>(0, || panic!("published an obsolete design"));
        assert_eq!(result.unwrap_err().code, "redirect");
        assert_eq!(status(root).unwrap()["closed"], false);
    }

    #[test]
    fn a_submission_during_publication_cannot_be_acknowledged_then_lost() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut control = Control::default();
        control.open(root).unwrap();
        thread::scope(|scope| {
            let attempt = control
                .publish(0, || {
                    let attempt = scope.spawn(|| submit(root, "redirect", Some("Green paint")));
                    thread::sleep(Duration::from_millis(50));
                    Ok(attempt)
                })
                .unwrap();
            assert!(attempt.join().unwrap().is_err());
        });
        let state = status(root).unwrap();
        assert_eq!(state["closed"], true);
        assert_eq!(state["pending"], 0);
    }
}
