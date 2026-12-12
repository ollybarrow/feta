//! Branch creation and commits are small, immutable ledger entries. Numbering
//! the entries separately lets branch creation leave revision ids unchanged.
use super::Store;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Commit {
    pub parents: Vec<u64>,
    pub message: String,
    pub manifest: u64,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Action {
    Branch(u64),
    Commit(Commit),
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Event {
    pub branch: String,
    pub action: Action,
}

#[derive(Default)]
pub(super) struct Index {
    pub heads: BTreeMap<String, u64>,
    commits: Vec<Commit>,
    pub entries: u64,
}

impl Index {
    pub fn load(store: &Store) -> Result<Self, String> {
        let mut latest = 0;
        for file in fs::read_dir(store.root.join("events"))
            .map_err(|e| format!("cannot open project history: {e}"))?
        {
            let name = file.map_err(|e| e.to_string())?.file_name();
            if let Some(slot) = name
                .to_str()
                .and_then(|s| s.strip_prefix("v1-"))
                .and_then(|s| s.strip_suffix(".json"))
                .and_then(|s| s.parse::<u64>().ok())
            {
                latest = latest.max(slot);
            }
        }
        if latest == 0 {
            return Err("missing v1 project history".into());
        }
        let mut index = Self::default();
        for slot in 1..=latest {
            let path = store.entry(slot);
            let bytes =
                fs::read(&path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
            let event = serde_json::from_slice(&bytes)
                .map_err(|e| format!("invalid history {}: {e}", path.display()))?;
            index.apply(event)?;
        }
        Ok(index)
    }

    pub fn apply(&mut self, event: Event) -> Result<u64, String> {
        let name = event.branch;
        if name.len() > 64
            || !name.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        {
            return Err(format!(
                "invalid branch {name:?}: expected [A-Za-z][A-Za-z0-9_-]{{0,63}}"
            ));
        }
        let current = self.heads.get(&name).copied();
        let id = match event.action {
            Action::Branch(from) => {
                self.get(from)?;
                if current.is_some() {
                    return Err(format!("branch {name:?} already exists"));
                }
                from
            }
            Action::Commit(commit) => {
                if commit.message.trim().is_empty() || commit.message.len() > 4096 {
                    return Err("provide a commit message of 1 to 4096 bytes".into());
                }
                match (current, commit.parents.as_slice()) {
                    (None, []) if self.entries == 0 && name == "main" => {}
                    (None, _) => return Err(format!("unknown branch {name:?}")),
                    (Some(head), [first] | [first, _]) if head == *first => {
                        for &parent in &commit.parents {
                            self.get(parent)?;
                        }
                    }
                    (Some(head), _) => {
                        return Err(format!(
                            "stale revision for {name:?}, current revision is {head}"
                        ))
                    }
                }
                self.commits.push(commit);
                self.commits.len() as u64
            }
        };
        self.entries += 1;
        self.heads.insert(name, id);
        Ok(id)
    }

    pub fn get(&self, id: u64) -> Result<&Commit, String> {
        usize::try_from(id)
            .ok()
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| self.commits.get(i))
            .ok_or_else(|| format!("unknown revision {id}"))
    }

    fn ancestors(&self, id: u64) -> Result<BTreeSet<u64>, String> {
        let mut found = BTreeSet::new();
        let mut stack = vec![id];
        while let Some(next) = stack.pop() {
            if found.insert(next) {
                stack.extend(&self.get(next)?.parents);
            }
        }
        Ok(found)
    }

    pub fn log(&self, id: u64) -> Result<Value, String> {
        let mut rows = vec![];
        for revision in self.ancestors(id)?.into_iter().rev() {
            let c = self.get(revision)?;
            rows.push(json!({"revision":revision, "parents":c.parents, "message":c.message}));
        }
        Ok(Value::Array(rows))
    }

    pub fn base(&self, a: u64, b: u64) -> Result<u64, String> {
        let a = self.ancestors(a)?;
        let b = self.ancestors(b)?;
        let mut common = a.intersection(&b).copied().collect::<BTreeSet<_>>();
        // Every ancestor of a common revision is also common. Discard all
        // dominated candidates rather than guessing in criss-cross histories.
        for id in a.intersection(&b) {
            for parent in &self.get(*id)?.parents {
                common.remove(parent);
            }
        }
        if common.len() != 1 {
            return Err("ambiguous merge base, restore or select parts explicitly".into());
        }
        Ok(*common.first().unwrap())
    }
}
