//! Keep film time independent of camera cuts. Resolve one pose for every pass
//! of a frame, including the reference learner and its foreground mask.
use super::{
    framing, realism::Studio, Background, Camera, Document, Lights, Session, Shadow, Storyboard,
    Video, World, V,
};
use crate::{animation, motion, project::Snapshot};
use serde_json::Value;

pub(super) struct Playback {
    pub(super) bytes: Vec<u8>,
    pub(super) fps: u32,
    pub(super) duration: f64,
    // Shot ends and the first-pose center for tracking. Never refit the zoom.
    cuts: Vec<(usize, Option<(String, V)>)>,
}

pub(super) struct Frame<'a> {
    pub world: &'a World,
    pub rest: Option<&'a World>,
    pub lights: &'a Lights,
    pub shadow: &'a Shadow,
    pub studio: Option<&'a Studio>,
    pub camera: Camera,
    pub background: Background,
    pub index: usize,
    pub detail: bool,
}

impl Video {
    /// Compile a read-only copy of an active scene with the native motion solver.
    pub fn from_motion(
        session: &Session,
        board: &Storyboard,
        motion: &Value,
    ) -> Result<Self, String> {
        let snapshot = Snapshot {
            scene: session.scene(),
            groups: Default::default(),
        };
        Self::from_snapshot_motion(&snapshot, board, motion)
    }

    /// Preserve groups for semantic selectors in a project snapshot.
    pub fn from_snapshot_motion(
        source: &Snapshot,
        board: &Storyboard,
        spec: &Value,
    ) -> Result<Self, String> {
        board.validate()?;
        let result = motion::animate(source, spec, &Default::default(), false, true)?;
        let bytes = result
            .model
            .ok_or("motion checks failed; inspect the report from feta animate")?;
        Self::from_animation(bytes, board)
    }

    /// Opt into playback of a single clip produced by Feta's GLB writer.
    pub fn from_animation(bytes: Vec<u8>, board: &Storyboard) -> Result<Self, String> {
        board.validate()?;
        let (first, duration) = animation::first_pose(&bytes)?;
        let world = World::from_doc(Document::from_bytes(first)?)?;
        let mut video = Self::prepare(world, board)?;
        let mut end = 0;
        let mut cuts = Vec::new();
        for shot in &board.shots {
            end += shot.frames;
            let target = if let Some(name) = &shot.focus {
                Some((name.clone(), framing::extent(&video.world, Some(name))?.0))
            } else {
                None
            };
            cuts.push((end, target));
        }
        video.playback = Some(Playback {
            bytes,
            duration,
            fps: board.fps,
            cuts,
        });
        Ok(video)
    }

    /// Approximate extra bytes per concurrent motion pose, beyond the render
    /// buffers. Include decoded textures, geometry and transient GLB copies.
    pub fn pose_bytes(&self) -> usize {
        use std::mem::size_of_val;
        let Some(clip) = &self.playback else {
            return 0;
        };
        let mut bytes = clip
            .bytes
            .len()
            .saturating_mul(3)
            .saturating_add(size_of_val(self.world.verts.as_slice()))
            .saturating_add(size_of_val(self.world.tris.as_slice()));
        for image in &self.world.surface.images {
            bytes = bytes.saturating_add(size_of_val(image.pixels.as_slice()).saturating_mul(2));
        }
        bytes
    }

    /// Clip-relative seconds, including the final hold, for a valid film frame.
    pub fn playback_time(&self, index: usize) -> Option<f64> {
        let clip = self.playback.as_ref()?;
        (index < self.frame_count())
            .then(|| (index as f64 / f64::from(clip.fps)).min(clip.duration))
    }

    pub(super) fn with_frame<T>(
        &self,
        index: usize,
        render: impl FnOnce(&Frame<'_>) -> Result<T, String>,
    ) -> Result<T, String> {
        let &(mut camera, background) = self
            .frames
            .get(index)
            .ok_or_else(|| format!("expected frame 0..{}", self.frames.len() - 1))?;
        let detail = self.detail[index];
        let lights = &self.lights;
        let Some(clip) = self.playback.as_ref().filter(|_| index != 0) else {
            return render(&Frame {
                world: &self.world,
                rest: None,
                shadow: &self.shadow,
                studio: self.studio.as_ref(),
                camera,
                background,
                index,
                detail,
                lights,
            });
        };
        let seconds = index as f64 / f64::from(clip.fps);
        let bytes = animation::pose(&clip.bytes, seconds)?;
        let world = World::from_doc(Document::from_bytes(bytes)?)?;
        if world.tris.len() != self.world.tris.len() || world.verts.len() != self.world.verts.len()
        {
            return Err("motion changed mesh topology".into());
        }
        let shot = clip.cuts.partition_point(|(end, _)| *end <= index);
        if let Some((name, initial)) = &clip.cuts[shot].1 {
            let center = framing::extent(&world, Some(name))?.0;
            camera.focus = camera.focus + (center - *initial);
        }
        let shadow = Shadow::new(&world, lights.key, V::UP)?;
        let studio = self
            .studio
            .as_ref()
            .map(|s| s.relight(&world, self.world.size))
            .transpose()?;
        render(&Frame {
            world: &world,
            rest: Some(&self.world),
            shadow: &shadow,
            studio: studio.as_ref(),
            camera,
            background,
            index,
            detail,
            lights,
        })
    }
}
