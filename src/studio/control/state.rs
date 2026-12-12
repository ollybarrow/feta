//! The CLI, viewport and workers can all address the same project. Use an
//! atomic file replacement for readers and serialize writers, including handoff.
use feta::operations::Fault;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{fs, io::ErrorKind, path::Path, thread, time::Duration};

#[derive(Default, Deserialize, Serialize)]
pub(super) struct State {
    #[serde(default)]
    pub calls: usize,
    pub paused: bool,
    pub cancelled: bool,
    pub closed: bool,
    pub instructions: Vec<String>,
    pub consumed: usize,
    pub measurements_frozen: bool,
}

impl State {
    fn view(&self) -> Result<Value, Fault> {
        let mut value = serde_json::to_value(self)?;
        value["revision"] = json!(self.instructions.len());
        value["pending"] = json!(self.instructions.len().saturating_sub(self.consumed));
        Ok(value)
    }

    pub fn read(root: &Path) -> Result<Self, Fault> {
        let path = root.join("control.json");
        let meta = fs::symlink_metadata(&path)?;
        if !meta.is_file() || meta.len() > 1 << 20 {
            return Err("expected a regular Studio control file".into());
        }
        Ok(serde_json::from_slice(&fs::read(path)?)?)
    }

    pub fn save(&self, root: &Path) -> Result<(), Fault> {
        super::super::save(&root.join("control.json"), &self.view()?)
    }

    pub fn verify(&self, revision: usize) -> Result<(), Fault> {
        if self.cancelled || self.closed {
            return Err(super::fault(
                "cancelled",
                "Studio project is cancelled or closed",
            ));
        }
        if self.instructions.len() != revision {
            return Err(super::fault("redirect", "Design direction changed"));
        }
        Ok(())
    }
}

struct Lock<'a>(&'a Path);

impl<'a> Lock<'a> {
    fn acquire(root: &'a Path) -> Result<Self, Fault> {
        for _ in 0..500 {
            match fs::create_dir(root.join(".control-lock")) {
                Ok(()) => return Ok(Self(root)),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                    thread::sleep(Duration::from_millis(10));
                }
                Err(e) => return Err(e.into()),
            }
        }
        Err("Studio project is busy, try again".into())
    }
}

impl Drop for Lock<'_> {
    fn drop(&mut self) {
        let _ = fs::remove_dir(self.0.join(".control-lock"));
    }
}

pub(super) fn update<T>(
    root: &Path,
    change: impl FnOnce(&mut State) -> Result<T, Fault>,
) -> Result<T, Fault> {
    let _lock = Lock::acquire(root)?;
    let mut state = State::read(root)?;
    let value = change(&mut state)?;
    state.save(root)?;
    Ok(value)
}

pub(crate) fn status(root: &Path) -> Result<Value, Fault> {
    State::read(root)?.view()
}

pub(crate) fn submit(root: &Path, action: &str, text: Option<&str>) -> Result<Value, Fault> {
    // Do not touch an unrelated directory, even briefly.
    State::read(root)?;
    update(root, |s| {
        s.verify(s.instructions.len())?;
        match (action, text) {
            ("pause", None) => s.paused = true,
            ("resume", None) => s.paused = false,
            ("cancel", None) => {
                s.paused = false;
                s.cancelled = true;
            }
            ("redirect", Some(text)) => {
                let text = text.trim();
                if text.is_empty() || text.len() > 4096 || text.contains('\0') {
                    return Err("give a design change of 1 to 4096 bytes".into());
                }
                if s.instructions.len() >= 64
                    || s.instructions.iter().map(String::len).sum::<usize>() + text.len() > 65536
                {
                    return Err("design change history is full".into());
                }
                s.instructions.push(text.to_owned());
            }
            _ => return Err("expected pause, resume, cancel or redirect with text".into()),
        }
        s.view()
    })
}
