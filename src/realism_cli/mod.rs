//! Shared opt-in product photography controls for stills and motion.
mod audit;
mod gemini;
mod keys;
use feta::{
    inspect::video::{Storyboard, Video},
    operations::Fault,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

pub const HELP:&str="--realism commercial|cinematic [--style luxury] [--finish 'PART=leather|satin|rubber|optical'] [--protect PART] [--preserve-geometry] [--reference [INDEX=]IMAGE.png ... | --enhance nano-banana-3 [--keyframe INDEX] [--save-reference NEW.png]] [--keyframes NEW_DIR]";
const FLAGS: &[&str] = &[
    "--callouts",
    "--realism",
    "--style",
    "--finish",
    "--protect",
    "--preserve-geometry",
    "--reference",
    "--enhance",
    "--keyframe",
    "--save-reference",
    "--keyframes",
];

pub fn requested(args: &[String]) -> bool {
    args.iter().any(|s| FLAGS.contains(&s.as_str()))
}

#[derive(Default)]
pub struct Options {
    mode: Option<String>,
    luxury: bool,
    enabled: bool,
    finishes: BTreeMap<String, String>,
    protected: Vec<String>,
    refs: BTreeMap<usize, String>,
    enhance: bool,
    frame: Option<usize>,
    save: Option<String>,
    pub keys: Option<String>,
}

impl Options {
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn parse<'a>(
        &mut self,
        flag: &str,
        mut value: impl FnMut() -> Result<&'a str, String>,
    ) -> Result<(), Fault> {
        match flag {
            "--realism" => self.mode = Some(value()?.to_owned()),
            "--style" if value()? == "luxury" => self.luxury = true,
            "--style" => return Err("expected --style luxury".into()),
            "--finish" => {
                let (name, kind) = value()?
                    .split_once('=')
                    .ok_or("expected --finish PART=MATERIAL")?;
                if self.finishes.insert(name.into(), kind.into()).is_some() {
                    return Err("repeated finish for part".into());
                }
            }
            "--protect" => self.protected.push(value()?.to_owned()),
            "--preserve-geometry" => (),
            "--reference" => {
                let arg = value()?;
                let (i, path) = arg
                    .split_once('=')
                    .map_or(Ok::<_, &str>((0, arg)), |(n, p)| {
                        Ok((n.parse().map_err(|_| "expected --reference INDEX=FILE")?, p))
                    })?;
                if self.refs.insert(i, path.into()).is_some() {
                    return Err("duplicate keyframe reference".into());
                }
            }
            "--keyframes" => self.keys = Some(value()?.into()),
            "--keyframe" => {
                self.frame = Some(value()?.parse().map_err(|_| "expected a frame number")?)
            }
            "--save-reference" => self.save = Some(value()?.into()),
            "--enhance" if value()? == "nano-banana-3" => self.enhance = true,
            "--enhance" => return Err("expected --enhance nano-banana-3".into()),
            _ => {
                return Err(format!("unknown video option {flag:?}. Try feta video --help").into())
            }
        }
        self.enabled = true;
        Ok(())
    }

    pub fn configure(&self, video: &mut Video) -> Result<(), Fault> {
        if self.enabled {
            video.enable_realism(
                self.mode.as_deref().unwrap_or("commercial"),
                self.luxury,
                &self.finishes,
                &self.protected,
            )?;
        }
        if (self.frame.is_some() || self.save.is_some()) && !self.enhance {
            return Err("--keyframe and --save-reference require --enhance nano-banana-3".into());
        }
        if self.enhance && (!self.refs.is_empty() || self.keys.is_some()) {
            return Err("choose local references, keyframe export or online enhancement".into());
        }
        Ok(())
    }

    pub fn offline_only(&self) -> Result<(), Fault> {
        if self.enhance || !self.refs.is_empty() {
            return Err("export the plan or ungraded keyframes separately from references".into());
        }
        Ok(())
    }

    pub fn prepare(
        &self,
        video: &mut Video,
        board: &Storyboard,
        dest: &Path,
        frame: Option<usize>,
    ) -> Result<Value, Fault> {
        if !self.enabled {
            return Ok(Value::Null);
        }
        let refs = self.learn(video, board, dest, frame)?;
        Ok(json!({"mode":self.mode.as_deref().unwrap_or("commercial"),
            "luxury":self.luxury,"geometryLocked":true,"protected":self.protected,
            "finishes":self.finishes,"references":refs,
            "provider":if self.enhance {"nano-banana-3"} else {"local"}}))
    }
}

pub struct Audit(audit::Audit);
impl Audit {
    pub fn new(board: &Storyboard) -> Self {
        let lengths = board.shots.iter().map(|s| s.frames).collect::<Vec<_>>();
        Self(audit::Audit::new(board.size, &lengths))
    }
    pub fn observe(&mut self, index: usize, rgba: &[[u8; 4]]) {
        self.0.observe(index, rgba);
    }
    pub fn report(&self) -> Value {
        self.0.report()
    }
}
