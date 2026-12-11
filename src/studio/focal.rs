use feta::operations::Fault;
use serde::{de::IgnoredAny, Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

const MAX_VIEWS: usize = 4;

#[derive(Deserialize)]
struct CameraFile {
    #[serde(default)]
    focal_views: Vec<FocalView>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FocalView {
    label: String,
    target: [f32; 3],
    width: f32,
    toward_camera: [f32; 3],
    #[serde(default = "world_up")]
    up: [f32; 3],
}

fn world_up() -> [f32; 3] {
    [0.0, 1.0, 0.0]
}

fn direction(v: [f32; 3]) -> Option<[f32; 3]> {
    let v = v.map(f64::from);
    let norm = v[0].hypot(v[1]).hypot(v[2]);
    (norm.is_finite() && norm > 0.0).then(|| v.map(|x| (x / norm) as f32))
}

pub(super) struct FrozenFocals {
    pub file: PathBuf,
    pub count: usize,
}

impl FrozenFocals {
    pub fn capture(source: &Path, round: &Path) -> Result<Option<Self>, Fault> {
        let input = source.join("camera.json");
        if !input.try_exists()? {
            return Ok(None);
        }
        let metadata = fs::symlink_metadata(&input)?;
        if !metadata.is_file() {
            return Err("camera.json must be a regular JSON file".into());
        }
        let file = std::io::BufReader::new(fs::File::open(input)?);
        if metadata.len() > 64 * 1024 {
            // Ignore legacy camera extensions without allocating their payload.
            #[derive(Deserialize)]
            struct Probe {
                focal_views: Option<IgnoredAny>,
            }
            if serde_json::from_reader::<_, Probe>(file)?
                .focal_views
                .is_some()
            {
                return Err("camera.json containing focal views must fit within 64 KiB".into());
            }
            return Ok(None);
        }
        let mut camera: CameraFile =
            serde_json::from_reader(file).map_err(|e| format!("invalid camera.json: {e}"))?;
        if camera.focal_views.is_empty() {
            return Ok(None);
        }
        if camera.focal_views.len() > MAX_VIEWS {
            return Err(format!("camera.json allows at most {MAX_VIEWS} focal views").into());
        }
        let mut names = HashSet::new();
        for view in &mut camera.focal_views {
            view.label = view.label.trim().to_string();
            if !(1..=40).contains(&view.label.chars().count())
                || view.label.chars().any(char::is_control)
                || !names.insert(view.label.to_lowercase())
            {
                return Err(
                    "focal views require distinct printable labels of 1–40 characters".into(),
                );
            }
            if !view.width.is_finite()
                || view.width <= 0.0
                || !view.target.iter().all(|x| x.is_finite())
            {
                return Err(format!(
                    "focal view {:?} requires a finite target and positive width",
                    view.label
                )
                .into());
            }
            let invalid = || {
                format!("focal view {:?} requires finite nonzero, nonparallel toward_camera and up vectors", view.label)
            };
            view.toward_camera = direction(view.toward_camera).ok_or_else(&invalid)?;
            view.up = direction(view.up).ok_or_else(&invalid)?;
            let dot: f32 = view
                .up
                .iter()
                .zip(view.toward_camera)
                .map(|(a, b)| a * b)
                .sum();
            if dot.abs() > 0.99999 {
                return Err(invalid().into());
            }
        }
        let file = round.join("focal-views.json");
        fs::write(&file, serde_json::to_vec_pretty(&camera.focal_views)?)?;
        Ok(Some(Self {
            file,
            count: camera.focal_views.len(),
        }))
    }
}
