//! A recipe owns its working session. Consecutive generators only build
//! their own mesh, leaving every unrelated entry intact.
use super::super::{encoded_size, MAX_BYTES};
use super::{apply, generators, Result, Session, Step, Value};
use crate::model::Part;
use std::collections::BTreeSet;

pub(super) struct Draft<'a> {
    input: &'a Session,
    current: Option<Session>,
    locks: BTreeSet<String>,
    bytes: Option<usize>,
}

impl<'a> Draft<'a> {
    pub fn new(input: &'a Session, current: Option<Session>, locks: Option<Value>) -> Result<Self> {
        let mut draft = Self {
            input,
            current,
            locks: BTreeSet::new(),
            bytes: None,
        };
        if let Some(value) = locks {
            let names: Vec<String> = serde_json::from_value(value)?;
            if names.is_empty() {
                return Err("lockParts requires at least one name".into());
            }
            for name in names {
                if draft.session().part(&name).is_none() {
                    return Err(format!("unknown locked part {name:?}").into());
                }
                if !draft.locks.insert(name) {
                    return Err("duplicate name in lockParts".into());
                }
            }
        }
        Ok(draft)
    }

    pub fn session(&self) -> &Session {
        self.current.as_ref().unwrap_or(self.input)
    }

    fn put(&mut self, part: Part) -> Result<()> {
        let session = self
            .current
            .get_or_insert_with(|| self.input.working_copy());
        // A serialized scene only changes by the size of the replaced
        // record or an appended record plus the separating comma.
        let mut bytes = match self.bytes {
            Some(n) => n,
            None => encoded_size(&session.scene())?,
        };
        if let Some(old) = session.part(&part.name) {
            bytes -= encoded_size(old)?;
        } else if !session.meshes().is_empty() {
            bytes += 1;
        }
        bytes += encoded_size(&part)?;
        if bytes > MAX_BYTES {
            return Err("scene exceeds the load request byte limit".into());
        }
        session.put(part)?;
        self.bytes = Some(bytes);
        Ok(())
    }

    pub fn edit(&mut self, step: &Step) -> Result<Value> {
        let before = self.session();
        if let Some(generator) = generators::find(&step.op) {
            let name = step.args["name"].as_str().ok_or("expected a part name")?;
            if self.locks.contains(name) {
                return Err(format!("part {name:?} is locked").into());
            }
            let (part, report) = generators::generate(before, step, generator)?;
            self.put(part)?;
            return Ok(report);
        }
        if step.replace.is_some() {
            return Err("replace is only available for part generators".into());
        }
        let (mut result, next) = apply(before, &step.op, &step.args)?;
        for name in &self.locks {
            if before.part(name) != next.part(name) {
                return Err(format!("step would change locked part {name:?}").into());
            }
        }
        self.current = Some(next);
        self.bytes = None;
        let mut info = serde_json::json!({"bakedParts":result["bakedParts"].take()});
        for field in [
            "clearance",
            "distribution",
            "extension",
            "panels",
            "holeTransfer",
            "opening",
            "keyholes",
            "vents",
            "hatch",
            "split",
            "template",
            "dados",
            "crossLaps",
            "shelfPins",
            "gears",
            "gearedRocker",
            "linkage",
            "fasteners",
            "pockets",
        ] {
            if let Some(report) = result.get_mut(field) {
                info[field] = report.take();
            }
        }
        Ok(info)
    }

    pub fn finish(self) -> Session {
        self.current.expect("at least one recipe step")
    }
}
