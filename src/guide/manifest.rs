use super::{inventory, Item, Plan};
use feta::{
    operations::{Fault, MAX_SCENE_BYTES},
    protocol::parse_unique,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read},
    path::Path,
};

type Hashes = BTreeMap<String, String>;
const WARNING: &str = "Written steps changed. Compare the pictures with the text before drawing again. Drawing again only renews the hash.";

fn bytes(path: &Path) -> Result<Vec<u8>, Fault> {
    let mut buf = vec![];
    File::open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .take(MAX_SCENE_BYTES + 1)
        .read_to_end(&mut buf)?;
    if buf.len() as u64 > MAX_SCENE_BYTES {
        return Err("guide data file exceeds 8 MiB".into());
    }
    Ok(buf)
}
fn hash(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
fn file_hash(path: &Path) -> Result<String, Fault> {
    let mut digest = Sha256::new();
    io::copy(&mut File::open(path)?, &mut digest)?;
    Ok(format!("{:x}", digest.finalize()))
}

fn section<'a>(text: &'a str, heading: Option<&str>) -> Result<&'a str, String> {
    let Some(heading) = heading else {
        return Ok(text);
    };
    let mut start = None;
    let mut end = text.len();
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let body = line.trim_start_matches('#');
        let level = line.len() - body.len();
        if (1..=6).contains(&level) && body.starts_with(' ') {
            if let Some((_, l)) = start {
                if level <= l && end == text.len() {
                    end = offset;
                }
            }
            if body.trim() == heading && start.replace((offset, level)).is_some() {
                return Err(format!("ambiguous heading {heading:?}"));
            }
        }
        offset += line.len();
    }
    let (begin, _) = start.ok_or_else(|| format!("missing heading {heading:?}"))?;
    Ok(&text[begin..end])
}

pub(super) struct Inputs {
    pub plan: Plan,
    pub csv: Vec<u8>,
    pub written: String,
    hashes: Hashes,
}

fn outputs(dir: &Path) -> Result<Hashes, Fault> {
    let mut out = Hashes::new();
    for e in fs::read_dir(dir)? {
        let e = e?;
        if e.file_name() == "manifest.json" {
            continue;
        }
        if !e.file_type()?.is_file() {
            return Err("unexpected subdirectory or symlink in guide".into());
        }
        out.insert(
            e.file_name().to_string_lossy().into_owned(),
            file_hash(&e.path())?,
        );
    }
    Ok(out)
}

fn generator() -> Hashes {
    macro_rules! files {
        ($($path:literal),*) => {
            Hashes::from([$((String::from($path),hash(include_bytes!($path)))),*])
        }
    }
    files!(
        "mod.rs",
        "inventory.rs",
        "plan.rs",
        "manifest.rs",
        "web.rs",
        "style.css",
        "layout.rs",
        "layout/steps.rs",
        "layout/samples.rs",
        "layout/panels.rs",
        "paper.rs",
        "paper/canvas.rs",
        "paper/document.rs",
        "paper/lettering.rs",
        "render.rs",
        "render/arrow.rs",
        "render/camera.rs",
        "render/ink.rs",
        "render/raster.rs"
    )
}

impl Inputs {
    pub fn read(model: &str, path: &Path) -> Result<Self, Fault> {
        let raw = bytes(path)?;
        let plan: Plan = serde_json::from_value(parse_unique(&raw)?)?;
        let dir = path.parent().unwrap_or(Path::new("."));
        let csv = bytes(&dir.join(&plan.parts))?;
        let source = String::from_utf8(bytes(&dir.join(&plan.source))?)
            .map_err(|_| "expected UTF-8 instructions")?;
        let written = section(&source, plan.heading.as_deref())
            .map_err(|e| format!("{e}. {WARNING}"))?
            .to_owned();
        if written.trim().is_empty() {
            return Err("empty assembly instructions".into());
        }
        let hashes = Hashes::from([
            ("model".into(), file_hash(Path::new(model))?),
            ("plan".into(), hash(&raw)),
            ("parts".into(), hash(&csv)),
            ("instructions".into(), hash(written.as_bytes())),
        ]);
        Ok(Self {
            plan,
            csv,
            written,
            hashes,
        })
    }

    pub fn save(&self, dir: &Path, items: &[Item]) -> Result<(), Fault> {
        let data = json!({"version":1,"inputs":self.hashes,"generator":generator(),"outputs":outputs(dir)?,"parts":items,"steps":self.plan.steps});
        fs::write(dir.join("manifest.json"), serde_json::to_vec_pretty(&data)?)?;
        Ok(())
    }

    pub fn check(&self, dir: &Path) -> Result<Value, Fault> {
        let old = parse_unique(&bytes(&dir.join("manifest.json"))?)?;
        let mut changes = vec![];
        if old["version"] != 1 {
            return Err("unsupported guide manifest".into());
        }
        for (key, current) in [
            ("inputs", self.hashes.clone()),
            ("generator", generator()),
            ("outputs", outputs(dir)?),
        ] {
            let mut expected: Hashes = serde_json::from_value(old[key].clone())?;
            for (name, digest) in current {
                if expected.remove(&name).as_ref() != Some(&digest) {
                    changes.push(format!("{key}: changed or new {name}"));
                    if name == "instructions" {
                        changes.push(WARNING.to_string());
                    }
                }
            }
            changes.extend(expected.keys().map(|name| format!("{key}: missing {name}")));
        }
        match inventory::read(&self.plan, &self.csv) {
            Ok(mut items) => {
                if let Err(e) = self.plan.validate(&mut items) {
                    changes.push(e);
                }
                if old["parts"] != json!(items) {
                    changes.push("parts or step usage differ".into());
                }
            }
            Err(e) => changes.push(e),
        }
        if old["steps"] != json!(self.plan.steps) {
            changes.push("steps or captions differ".into());
        }
        if !changes.is_empty() {
            return Err(format!("stale guide: {}", changes.join(". ")).into());
        }
        Ok(json!({"dir":dir,"pass":true}))
    }
}
