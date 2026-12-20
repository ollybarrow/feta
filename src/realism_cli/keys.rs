use super::{gemini, Options};
use feta::{
    inspect::video::{Storyboard, Video},
    operations::{output_directory, write_new, Fault},
};
use serde_json::{json, Value};
use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};

fn available(path: &Path) -> Result<(), Fault> {
    output_directory(path)?;
    match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        _ => Err(format!("choose a new output file: {}", path.display()).into()),
    }
}

impl Options {
    pub(super) fn learn(
        &self,
        video: &mut Video,
        board: &Storyboard,
        dest: &Path,
        frame: Option<usize>,
    ) -> Result<Vec<Value>, Fault> {
        available(dest)?;
        let mut reports = Vec::new();
        if self.enhance {
            let index = self.frame.or(frame).unwrap_or(0);
            if let Some(name) = &self.save {
                let path = Path::new(name);
                available(path)?;
                let absolute = |p: &Path| -> Result<_, Fault> {
                    Ok(output_directory(p)?
                        .canonicalize()?
                        .join(p.file_name().ok_or("expected a filename")?))
                };
                if !name.ends_with(".png") || absolute(path)? == absolute(dest)? {
                    return Err("choose a separate new .png reference".into());
                }
            }
            let [w, h] = board.size;
            let (mut a, mut b) = (w, h);
            while b != 0 {
                (a, b) = (b, a % b);
            }
            let ratio = if w * 9 == h * 21 {
                "21:9".into()
            } else {
                format!("{}:{}", w / a, h / a)
            };
            let png = video.keyframe_png(index)?;
            let result = gemini::generate(&png, &ratio)?;
            if let Some(path) = &self.save {
                write_new(Path::new(path), &result, |_| Ok(()))?;
            }
            reports.push(video.reference(index, &result)?);
        }
        for (&index, name) in &self.refs {
            let mut data = Vec::new();
            const LIMIT: u64 = 32 << 20;
            File::open(name)?.take(LIMIT + 1).read_to_end(&mut data)?;
            if data.len() as u64 > LIMIT {
                return Err("reference exceeds 32 MiB".into());
            }
            reports.push(
                video
                    .reference(index, &data)
                    .map_err(|e| format!("reference frame {index}: {e}"))?,
            );
        }
        Ok(reports)
    }

    pub fn export(&self, dir: &str, video: &Video, board: &Storyboard) -> Result<Value, Fault> {
        self.offline_only()?;
        let target = Path::new(dir);
        available(target)?;
        let parent = output_directory(target)?;
        let temp = tempfile::tempdir_in(parent)?;
        let mut start = 0;
        let mut entries = Vec::new();
        for (i, shot) in board.shots.iter().enumerate() {
            let end = start + shot.frames - 1;
            for frame in [start, end].into_iter().take(shot.frames.min(2)) {
                let file = format!("frame-{frame:05}.png");
                fs::write(temp.path().join(&file), video.keyframe_png(frame)?)?;
                let mut entry = json!({"shot":i,"frame":frame,"file":file});
                if let Some(t) = video.playback_time(frame) {
                    entry["motionTimeSeconds"] = json!(t);
                }
                entries.push(entry);
            }
            start = end + 1;
        }
        let manifest = json!({"frames":entries,"storyboard":board,"finishes":self.finishes,"protect":self.protected,
            "realism":self.mode.as_deref().unwrap_or("commercial"),"luxury":self.luxury});
        fs::write(
            temp.path().join("manifest.json"),
            serde_json::to_vec_pretty(&manifest)?,
        )?;
        fs::create_dir(target)?;
        for file in fs::read_dir(temp.path())? {
            let file = file?;
            fs::hard_link(file.path(), target.join(file.file_name()))?;
        }
        Ok(json!({"keyframes":dir,"count":entries.len(),"manifest":"manifest.json"}))
    }
}
