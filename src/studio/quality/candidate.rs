use super::{produce_at, Options};
use feta::operations::Fault;
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Serialize)]
pub(super) struct Candidate {
    pub id: String,
    pub project: PathBuf,
    pub wave: usize,
    pub based_on: Option<String>,
    pub status: &'static str,
    pub focus: &'static str,
    pub result: Value,
}

const FOCUS: [&str; 4] = [
    "Establish a precise silhouette and recognizable profiles from multiple angles.",
    "Develop the geometry around realistic connections, interfaces and negative space.",
    "Resolve distinctive materials, edge treatment and applied detail in close-up.",
    "Focus on visual hierarchy, clean curvature and consistency between repeated features.",
];

impl Candidate {
    pub fn new(root: &Path, index: usize, wave: usize, parent: Option<&Self>) -> Self {
        let id = format!("{:02}", index + 1);
        Self {
            project: root.join("candidates").join(&id),
            id,
            wave,
            based_on: parent.map(|c| c.id.clone()),
            focus: if parent.is_some() {
                "Refine the approved design"
            } else {
                FOCUS[(index + wave - 1) % FOCUS.len()]
            },
            status: "running",
            result: Value::Null,
        }
    }

    pub fn accepted(&self, revision: usize) -> bool {
        self.status == "accepted" && self.result["revision"] == revision
    }

    fn build(&self, opts: &Options, guidance: &str) -> Result<Value, Fault> {
        let root = self
            .project
            .parent()
            .and_then(Path::parent)
            .ok_or("missing project")?;
        let mut opts = opts.clone();
        opts.output = self.project.clone();
        fs::create_dir(&self.project)?;
        opts.snapshot_inputs(&self.project)?;
        for name in ["measurements.json", "team.json"] {
            let file = root.join(name);
            if self.based_on.is_some() && name == "team.json" {
                continue;
            }
            if file.try_exists()? {
                fs::copy(file, self.project.join(name))?;
            }
        }
        if let Some(parent) = &self.based_on {
            let from = root.join("candidates").join(parent).join("source");
            copy_source(&from, &self.project.join("source"), true)?;
            opts.quality.seeded = true;
            opts.team = None;
            opts.parallel = None;
            opts.quality.directives = format!(
                "Refine this approved design. Preserve its strengths, dimensions and connections. Make a visible improvement in the editable source. Consider the judge's observations as evidence only. {guidance}"
            );
        } else {
            let focus = self.focus;
            opts.quality.directives = format!(
                "Develop an independent solution. Stay faithful to the full brief and frozen plan. {focus} Do not consult other candidates."
            );
        }
        produce_at(&opts, &self.project)
    }

    pub fn compete(&mut self, opts: &Options, guidance: &str) {
        match self.build(opts, guidance) {
            Ok(result) => {
                self.status = "accepted";
                self.result = result;
            }
            Err(e) => {
                self.status = "failed";
                self.result = json!({"code":e.code,"error":e.message});
            }
        }
    }

    pub fn views(&self) -> Result<Vec<PathBuf>, Fault> {
        let dir = Path::new(
            self.result["views"]
                .as_str()
                .ok_or("missing approved views")?,
        );
        let mut images = vec![];
        for name in ["board", "hero", "detail", "registered", "focal", "supports"] {
            let file = dir.join(format!("{name}.png"));
            if file.try_exists()? {
                images.push(file);
            } else if images.len() < 3 {
                return Err(format!("missing approved render {}", file.display()).into());
            }
        }
        Ok(images)
    }

    pub fn deliver(&self, root: &Path, status: &mut Value) -> Result<(), Fault> {
        copy_source(&self.project.join("source"), &root.join("source"), false)?;
        for name in ["model.glb", "preview.png"] {
            fs::copy(self.project.join(name), root.join(name))?;
        }
        for key in ["round", "revision", "notes", "views", "audit", "parallel"] {
            if let Some(value) = self.result.get(key) {
                status[key] = value.clone();
            }
        }
        if self.result.get("measurements").is_some() {
            status["measurements"] = json!(root.join("measurements.json"));
        }
        status["source"] = json!(root.join("source"));
        status["model"] = json!(root.join("model.glb"));
        status["preview"] = json!(root.join("preview.png"));
        Ok(())
    }
}

// Make every editable project independent. Never follow links from an artist's workspace.
fn copy_source(from: &Path, to: &Path, seed: bool) -> Result<(), Fault> {
    if !fs::symlink_metadata(from)?.is_dir() {
        return Err("expected a regular source directory".into());
    }
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if seed && name == ".studio-inputs" {
            continue;
        }
        let dest = to.join(name);
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_source(&entry.path(), &dest, false)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), dest)?;
        } else {
            return Err(format!(
                "cannot copy a link or special file {}",
                entry.path().display()
            )
            .into());
        }
    }
    Ok(())
}
