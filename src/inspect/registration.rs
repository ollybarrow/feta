use super::{
    camera_width, fs, json, numbers, read, sheet, vector, Background, Camera, Image, Path, Studio,
    Value,
};

impl Studio {
    pub(super) fn registration(
        &self,
        file: &Path,
        reference: &Path,
        dest: &Path,
    ) -> Result<Value, String> {
        let cfg = read(file)?;
        let index = cfg["reference"]
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or("invalid reference number")?;
        let photo = Image::decode(&fs::read(reference).map_err(|e| e.to_string())?)?;
        let right = vector(&cfg["right"])?.unit();
        let up = vector(&cfg["up"])?.unit();
        if right.dot(right) < 0.99 || up.dot(up) < 0.99 || right.dot(up).abs() > 0.001 {
            return Err("registration axes must be perpendicular".into());
        }
        let [x, y] = numbers(&cfg["pixel_anchor"])?;
        let scale = camera_width(&cfg["pixels_per_unit"])?;
        let focus = vector(&cfg["world_anchor"])?
            + right * (((photo.w - 1) as f32 * 0.5 - x) / scale)
            + up * ((y - (photo.h - 1) as f32 * 0.5) / scale);
        let cam = Camera::new(right.cross(up), up, focus, photo.w as f32 / scale)?;
        let reduce = (1200. / photo.w.max(photo.h) as f32).min(1.);
        let (w, h) = (
            (photo.w as f32 * reduce).round().max(1.) as usize,
            (photo.h as f32 * reduce).round().max(1.) as usize,
        );
        let mut rendered = self.draw(cam, w, h);
        if self.background != Background::Studio {
            self.save_frame(&mut rendered, &dest.join("registered-view.png"))?;
        }
        sheet(
            &[
                (&photo, &format!("Supplied reference {index}")),
                (&rendered, "GLB at declared orthographic registration"),
            ],
            w,
            h,
        )
        .save(&dest.join("registered.png"))?;
        let mut out = cfg;
        out["reference_dimensions"] = json!([photo.w, photo.h]);
        Ok(out)
    }
    pub(super) fn focals(&self, path: &Path, dest: &Path) -> Result<Value, String> {
        let cfg = read(path)?;
        let views = cfg
            .as_array()
            .filter(|a| (1..=4).contains(&a.len()))
            .ok_or("expected one to four frozen focal views")?;
        let mut frames = Vec::new();
        for (i, v) in views.iter().enumerate() {
            let c = Camera::new(
                vector(&v["toward_camera"])?,
                vector(&v["up"])?,
                vector(&v["target"])?,
                camera_width(&v["width"])?,
            )?;
            let label = v["label"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or("missing focal label")?;
            let mut image = self.draw(c, 1280, 768);
            self.save_frame(&mut image, &dest.join(format!("focal-{:02}.png", i + 1)))?;
            frames.push((image, label))
        }
        let panels: Vec<_> = frames.iter().map(|(im, label)| (im, *label)).collect();
        sheet(&panels, 800, 480).save(&dest.join("focal.png"))?;
        Ok(cfg)
    }
}
