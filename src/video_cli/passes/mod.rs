//! Export only locally rendered passes. Keep every layer in the same camera pose.
use crate::realism_cli;
use feta::{
    inspect::video::{Storyboard, Video},
    operations::{output_directory, Fault},
};
use serde_json::{json, Value};
use std::{fs, ops::Range, path::Path};

const VIEWER: &str = concat!(
    include_str!("head.html"),
    "<style>\n",
    include_str!("viewer.css"),
    "</style>\n</head>\n",
    include_str!("viewer.html"),
    "<script>\n",
    include_str!("viewer.js"),
    "</script>\n</body>\n</html>\n",
);

#[derive(Default)]
pub(super) struct Options<'a> {
    pub dir: Option<&'a str>,
    pub mask: Vec<String>,
    pub range: Option<&'a str>,
    pub depth: Option<f32>,
}

impl Options<'_> {
    pub fn has_settings(&self) -> bool {
        self.range.is_some() || !self.mask.is_empty() || self.depth.is_some()
    }

    fn indices(&self, frame: Option<usize>, count: usize) -> Result<Range<usize>, Fault> {
        let indices = match (frame, self.range) {
            (Some(_), Some(_)) => return Err("choose --range or --frame".into()),
            (Some(i), None) => i..i.saturating_add(1),
            (None, Some(spec)) => {
                let (start, end) = spec.split_once(':').ok_or("expected --range START:END")?;
                super::number(start)?..super::number(end)?
            }
            (None, None) => 0..count,
        };
        if indices.is_empty() || indices.end > count {
            return Err(
                format!("expected a nonempty frame range within 0:{count} (end excluded)").into(),
            );
        }
        Ok(indices)
    }

    pub fn export(
        &self,
        dir: &str,
        frame: Option<usize>,
        board: &Storyboard,
        look: &realism_cli::Options,
        video: &mut Video,
        callouts: Option<Value>,
    ) -> Result<Value, Fault> {
        let dest = Path::new(dir);
        let parent = output_directory(dest)?;
        let range = self.indices(frame, video.frame_count())?;
        let [w, h] = board.size;
        let count = range.len();
        if count > 3600 || count.saturating_mul(w * h) > 256_000_000 {
            return Err("pass export exceeds 3,600 frames or 256 megapixels. Use a shorter --range START:END".into());
        }
        if dest.try_exists()? {
            return Err("choose a new directory for render passes".into());
        }
        let settings = look.prepare(video, board, dest, frame)?;
        let temp = tempfile::tempdir_in(parent)?;
        let root = temp.path();
        let mut frames = Vec::new();
        let mut metadata_bytes = 0usize;
        let mut clipped = 0u64;
        let mut bytes = 0usize;
        let mut shot = 0;
        let mut end = board.shots[0].frames;
        for i in range {
            while i >= end {
                shot += 1;
                end += board.shots[shot].frames;
            }
            let mut bundle = video.passes(i, &self.mask, self.depth)?;
            let name = format!("{i:06}");
            let folder = root.join(&name);
            fs::create_dir(&folder)?;
            for (layer, png) in bundle.images {
                bytes += png.len();
                fs::write(folder.join(format!("{layer}.png")), png)?;
            }
            let meta = &mut bundle.metadata;
            meta["dir"] = json!(name);
            meta["shot"] = json!(shot);
            meta["seconds"] = json!(i as f64 / f64::from(board.fps));
            clipped += meta["clippedPixels"].as_u64().unwrap_or(0);
            metadata_bytes += serde_json::to_vec(meta)?.len();
            if metadata_bytes > 16 << 20 {
                return Err("pass metadata exceeds 16 MiB. Use a shorter --range START:END".into());
            }
            frames.push(bundle.metadata);
        }
        let mut manifest = json!({"version":1,"fps":board.fps,"size":board.size,"storyboard":board,
            "realism":settings,"layers":{
                "beauty":"sRGB studio or film shading",
                "depth":"gray16, zero background, metres toward camera = (value - 32768) * depthRange / 32767",
                "normal":"RGB8 right, up, toward camera, decode as 2 * value / 255 - 1",
                "parts":"RGB8 part colors from frame legend, black background",
                "mask":"gray8, 255 for selected visible surfaces, 0 elsewhere"
            },"projection":"orthographic","sampling":"Data layers use pixel centers and blended alpha >= 0.5",
            "frames":frames});
        if let Some(plan) = callouts {
            manifest["callouts"] = plan;
            let layers = &mut manifest["layers"];
            layers["beauty"] = json!("sRGB with tracked callouts");
            layers["clean"] = json!("sRGB without callouts");
            layers["overlay"] = json!("sRGB callouts with straight alpha, RGBA8");
        }
        let data = serde_json::to_string(&manifest)?;
        fs::write(root.join("manifest.json"), &data)?;
        // An HTML parser recognizes closing script tags even inside JSON.
        let html = VIEWER.replacen("__FETA_PASSES__", &data.replace('<', "\\u003c"), 1);
        fs::write(root.join("index.html"), html)?;
        // Reserve a fresh destination only after the last frame is encoded.
        fs::create_dir(dest)?;
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            fs::rename(entry.path(), dest.join(entry.file_name()))?;
        }
        Ok(
            json!({"passes":dir,"frames":count,"size":board.size,"fps":board.fps,
            "pngBytes":bytes,"clippedPixels":clipped,"manifest":"manifest.json","viewer":"index.html"}),
        )
    }
}
