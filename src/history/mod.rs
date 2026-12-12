//! A directory of immutable content-addressed parts and an append-only event
//! ledger. An atomic create of the next event publishes the entire revision.
//! Concurrent writers racing for the same slot recheck their branch heads.
mod event;
mod objects;
#[cfg(test)]
mod tests;

use crate::project::Snapshot;
use event::{Action, Commit, Event, Index};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn init(dir: &Path, initial: &Snapshot) -> Result<Self, String> {
        if let Some(parent) = dir.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::create_dir(dir).map_err(|e| format!("choose a new project directory: {e}"))?;
        let repo = Self {
            root: dir.to_owned(),
        };
        for subdir in ["objects", "events"] {
            fs::create_dir(dir.join(subdir)).map_err(|e| e.to_string())?;
        }
        let manifest = repo.write_snapshot(initial)?;
        repo.append(
            "main",
            Action::Commit(Commit {
                manifest,
                parents: vec![],
                message: "Initial model".into(),
            }),
            true,
        )?;
        Ok(repo)
    }

    pub fn open(dir: &Path) -> Result<Self, String> {
        let store = Self {
            root: dir.to_owned(),
        };
        Index::load(&store)?;
        Ok(store)
    }

    pub fn resolve(&self, reference: &str) -> Result<u64, String> {
        let index = Index::load(self)?;
        if let Some(&id) = index.heads.get(reference) {
            return Ok(id);
        }
        if !reference.bytes().all(|b| b.is_ascii_digit()) {
            return Err(format!("unknown branch {reference:?}"));
        }
        let id = reference
            .parse::<u64>()
            .map_err(|_| format!("invalid revision {reference:?}"))?;
        index.get(id)?;
        Ok(id)
    }

    pub fn branches(&self) -> Result<BTreeMap<String, u64>, String> {
        Ok(Index::load(self)?.heads)
    }

    pub fn read(&self, id: u64) -> Result<Snapshot, String> {
        self.snapshot(Index::load(self)?.get(id)?.manifest)
    }

    pub fn branch(&self, name: &str, from: u64) -> Result<(), String> {
        self.append(name, Action::Branch(from), false).map(|_| ())
    }

    pub fn commit(
        &self,
        branch: &str,
        expected: u64,
        next: &Snapshot,
        message: &str,
        second_parent: Option<u64>,
    ) -> Result<u64, String> {
        if self.branches()?.get(branch) != Some(&expected) {
            return Err(format!("stale revision or unknown branch {branch:?}"));
        }
        if second_parent == Some(expected) {
            return Err("merge parents must be different".into());
        }
        let parents = std::iter::once(expected).chain(second_parent).collect();
        let manifest = self.write_snapshot(next)?;
        self.append(
            branch,
            Action::Commit(Commit {
                message: message.into(),
                parents,
                manifest,
            }),
            false,
        )
    }

    pub fn base(&self, a: u64, b: u64) -> Result<u64, String> {
        Index::load(self)?.base(a, b)
    }

    pub fn log(&self, id: u64) -> Result<Value, String> {
        Index::load(self)?.log(id)
    }

    fn entry(&self, slot: u64) -> PathBuf {
        self.root.join("events").join(format!("v1-{slot}.json"))
    }

    fn append(&self, branch: &str, action: Action, init: bool) -> Result<u64, String> {
        let event = Event {
            branch: branch.into(),
            action,
        };
        let bytes = serde_json::to_vec(&event).map_err(|e| e.to_string())?;
        loop {
            let mut index = if init {
                Index::default()
            } else {
                Index::load(self)?
            };
            let id = index.apply(event.clone())?;
            let path = self.entry(index.entries);
            if objects::publish(&path, &bytes).map_err(|e| e.to_string())? {
                return Ok(id);
            }
            if init {
                return Err("project already initialized".into());
            }
        }
    }
}
