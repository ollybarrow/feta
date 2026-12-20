//! Keyframe references contribute a bounded color correction only. Occlusion,
//! camera motion, shading and silhouette always come from the original triangles.
mod aperture;
mod finish;
mod lighting;
mod stage;
mod transfer;
use super::{raster, Background, Camera, Frame, Image, Shadow, Video, World, V};
use crate::inspect::shade::shade;
use finish::Finish;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Arc;
use transfer::Transfer;

pub(super) struct Studio {
    cinema: bool,
    luxury: bool,
    finishes: Arc<[Finish]>,
    floor: stage::Floor,
    direction: V,
    key: Shadow,
    keys: BTreeMap<usize, Arc<Transfer>>,
}

impl Video {
    pub fn enable_realism(
        &mut self,
        mode: &str,
        luxury: bool,
        finishes: &BTreeMap<String, String>,
        protect: &[String],
    ) -> Result<(), String> {
        let cinema = match mode {
            "cinematic" => true,
            "commercial" => false,
            _ => return Err("expected commercial or cinematic realism".into()),
        };
        let direction = V(-0.66, 0.81, 0.72).unit();
        self.studio = Some(Studio {
            cinema,
            luxury,
            finishes: finish::assign(&self.world, finishes, protect)?.into(),
            floor: stage::Floor::fit(&self.world),
            direction,
            key: Shadow::new(&self.world, direction, V::UP)?,
            keys: BTreeMap::new(),
        });
        Ok(())
    }

    /// Learn on a small, ungraded, foreground-only version of the same 3D pose.
    pub fn reference(&mut self, index: usize, bytes: &[u8]) -> Result<Value, String> {
        let studio = self.studio.as_ref().ok_or("reference needs realism")?;
        if studio.keys.contains_key(&index) || studio.keys.len() >= 32 {
            return Err("choose up to 32 unique reference frames".into());
        }
        let image = Image::decode(bytes)?;
        // Match keyframe_png's antialiasing and composite translucent pixels
        // against the actual stage, while excluding the empty background.
        let size = self.proof_size().map(|n| n * 2);
        let transfer = self.with_frame(index, |frame| {
            let studio = frame.studio.ok_or("reference needs realism")?;
            let mut sample = studio.draw(frame, size, false).resolve_four_samples();
            let mask: Vec<_> = sample.pixels.iter().map(|p| p[3] > 0).collect();
            studio.backdrop(&mut sample, frame.camera, frame.background);
            for (p, visible) in sample.pixels.iter_mut().zip(mask) {
                if !visible {
                    p[3] = 0;
                }
            }
            Transfer::learn(&sample, &image)
        })?;
        let report = json!({"frame":index,"match":transfer.report()});
        self.studio
            .as_mut()
            .unwrap()
            .keys
            .insert(index, Arc::new(transfer));
        Ok(report)
    }

    fn proof_size(&self) -> [usize; 2] {
        let longest = self.size[0].max(self.size[1]);
        self.size
            .map(|n| (n * longest.min(768) + longest / 2) / longest)
    }

    /// Fixed-size input for an external image editor even for UHD movies.
    pub fn keyframe_png(&self, index: usize) -> Result<Vec<u8>, String> {
        let mut png = Vec::new();
        self.image_at(index, self.proof_size())?
            .encode_png(&mut png, false)?;
        Ok(png)
    }
}

impl Studio {
    pub(super) fn relight(&self, world: &World, initial_size: f32) -> Result<Self, String> {
        Ok(Self {
            cinema: self.cinema,
            luxury: self.luxury,
            finishes: self.finishes.clone(),
            direction: self.direction,
            floor: self.floor.follow(world, initial_size),
            key: Shadow::new(world, self.direction, V::UP)?,
            keys: self.keys.clone(),
        })
    }

    fn grades(&self, index: usize) -> Option<(&Transfer, &Transfer, f32)> {
        let left = self.keys.range(..=index).next_back();
        let right = self.keys.range(index..).next();
        let (&a, first) = left.or(right)?;
        let (&b, last) = right.or(left)?;
        if a == b {
            return Some((first, first, 0.));
        }
        let t = (index - a) as f32 / (b - a) as f32;
        Some((first, last, t * t * (3. - 2. * t)))
    }
    pub(super) fn draw(&self, frame: &Frame<'_>, [w, h]: [usize; 2], grade: bool) -> Image {
        let world = frame.world;
        let camera = frame.camera;
        let pixel = camera.width / w as f32;
        let grades = if grade {
            self.grades(frame.index)
        } else {
            None
        };
        raster::paint(
            world,
            camera,
            [w, h],
            Background::Transparent,
            |id, b, ao| {
                let tri = &world.tris[id];
                if matches!(self.finishes[id], Finish::Preserve)
                    || world.surface.materials[tri.mat].unlit
                {
                    return shade(world, frame.lights, frame.shadow, camera, tri, b, ao);
                }
                let color = self.shade(frame, id, b, ao, pixel);
                let Some((a, z, t)) = grades else {
                    return color;
                };
                let start = a.apply(color);
                if t == 0. {
                    return start;
                }
                let end = z.apply(color);
                std::array::from_fn(|i| {
                    (start[i] as f32 * (1. - t) + end[i] as f32 * t).round() as u8
                })
            },
            |image, depths, hits| {
                if self.cinema && frame.detail {
                    aperture::focus(image, depths, pixel, |i| {
                        let id = hits[i].tri as usize;
                        matches!(self.finishes[id], Finish::Preserve)
                            || world.surface.materials[world.tris[id].mat].unlit
                    });
                }
            },
        )
    }
}
