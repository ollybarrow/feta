//! Canonical JSON blobs for individual parts and ordered manifests. FNV-1a
//! is only a lookup key and checksum. Compare bytes before sharing an object.
use super::Store;
use crate::{
    model::{Part, Scene},
    project::{Group, Snapshot},
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::Path,
};
use tempfile::NamedTempFile;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u32,
    name: String,
    groups: BTreeMap<String, Group>,
    parts: Vec<u64>,
}

fn key(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |s, &b| {
        (s ^ u64::from(b)).wrapping_mul(0x100000001b3)
    })
}

/// A reader sees either a complete file or none at all. No process ever
/// replaces an existing object or ledger entry, even after a crash.
pub(super) fn publish(path: &Path, bytes: &[u8]) -> io::Result<bool> {
    let mut temp = NamedTempFile::new_in(path.parent().unwrap())?;
    temp.write_all(bytes)?;
    temp.as_file().sync_data()?;
    match temp.persist_noclobber(path) {
        Ok(_) => Ok(true),
        Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(e.error),
    }
}

impl Store {
    fn save<T: Serialize>(&self, value: &T) -> Result<u64, String> {
        let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
        let id = key(&bytes);
        let path = self.root.join("objects").join(format!("{id:016x}.json"));
        if (path.exists() || !publish(&path, &bytes).map_err(|e| e.to_string())?)
            && fs::read(&path).map_err(|e| e.to_string())? != bytes
        {
            return Err(format!("corrupt or conflicting history object {id:016x}"));
        }
        Ok(id)
    }

    fn load<T: DeserializeOwned>(&self, id: u64) -> Result<T, String> {
        let path = self.root.join("objects").join(format!("{id:016x}.json"));
        let bytes = fs::read(&path).map_err(|e| format!("cannot read object {id:016x}: {e}"))?;
        if key(&bytes) != id {
            return Err(format!("corrupt history object {id:016x}"));
        }
        serde_json::from_slice(&bytes).map_err(|e| format!("invalid object {id:016x}: {e}"))
    }

    pub(super) fn write_snapshot(&self, snapshot: &Snapshot) -> Result<u64, String> {
        let scene = &snapshot.scene;
        let parts = scene
            .parts
            .iter()
            .map(|p| self.save(p))
            .collect::<Result<_, _>>()?;
        self.save(&Manifest {
            version: scene.version,
            name: scene.name.clone(),
            groups: snapshot.groups.clone(),
            parts,
        })
    }

    pub(super) fn snapshot(&self, id: u64) -> Result<Snapshot, String> {
        let m: Manifest = self.load(id)?;
        let parts = m
            .parts
            .into_iter()
            .map(|id| self.load::<Part>(id))
            .collect::<Result<_, _>>()?;
        Ok(Snapshot {
            scene: Scene {
                version: m.version,
                name: m.name,
                parts,
            },
            groups: m.groups,
        })
    }
}
