use super::{
    swarm::{Plan, Scene},
    Frame, Paint,
};
use eframe::{
    egui::{self, TextureId},
    egui_wgpu::RenderState,
};
use feta::inspect::{LiveMesh, LiveTarget, Orbit};
use std::sync::mpsc::{sync_channel, Receiver, TryRecvError};

struct Ready {
    frame: Frame,
    mesh: LiveMesh,
    plan: Option<Plan>,
}

type Reply = Result<Ready, String>;

#[derive(Default)]
pub(super) struct Pane {
    request: Option<(Frame, Paint, bool)>,
    pending: Option<Receiver<Reply>>,
    queued: bool,
    ready: Option<Ready>,
    pub error: Option<String>,
    target: Option<(LiveTarget, TextureId)>,
    last: Option<Orbit>,
}

fn prepare(gpu: &RenderState, mut frame: Frame, paint: Paint, swarm: bool) -> Reply {
    frame.inspect()?;
    let d = gpu.device.clone();
    let q = gpu.queue.clone();
    let mesh = match (&frame.glb, &paint) {
        (Some(path), Paint::Original) => LiveMesh::open(d, q, path)?,
        _ => LiveMesh::from_scene(d, q, frame.scene(paint)?)?,
    };
    let plan = if swarm {
        Some(Plan::new(mesh.nodes(), frame.owner_map()?))
    } else {
        None
    };
    Ok(Ready { frame, mesh, plan })
}

impl Pane {
    // At most one decode in flight per pane. Drop obsolete results during scrubbing.
    pub fn update(
        &mut self,
        gpu: &RenderState,
        ctx: &egui::Context,
        frame: Option<&Frame>,
        paint: &Paint,
        swarm: bool,
    ) -> bool {
        let desired = frame.cloned().map(|frame| (frame, paint.clone(), swarm));
        let mut changed = false;
        if self.request != desired {
            self.request = desired;
            self.queued = true;
            self.error = None;
            self.ready = None;
            self.last = None;
            changed = true;
        }
        if let Some(rx) = &self.pending {
            let answer = match rx.try_recv() {
                Ok(v) => v,
                Err(TryRecvError::Empty) => return changed,
                Err(TryRecvError::Disconnected) => Err("Geometry worker stopped".into()),
            };
            self.pending = None;
            if !self.queued {
                match answer {
                    Ok(ready) => self.ready = Some(ready),
                    Err(e) => self.error = Some(e),
                }
                return true;
            }
        }
        if self.queued {
            self.queued = false;
            if let Some((frame, paint, swarm)) = self.request.clone() {
                let (tx, rx) = sync_channel(1);
                self.pending = Some(rx);
                let gpu = gpu.clone();
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(prepare(&gpu, frame, paint, swarm));
                    ctx.request_repaint();
                });
            } else if let Some((_, id)) = self.target.take() {
                gpu.renderer.write().free_texture(&id);
            }
        }
        changed
    }
    pub fn loaded(&self) -> bool {
        self.ready.is_some()
    }
    pub fn inspected(&self) -> Option<&Frame> {
        self.ready.as_ref().map(|p| &p.frame)
    }
    pub fn invalidate(&mut self) {
        self.last = None;
    }
    pub fn counts(&self) -> Option<(usize, usize)> {
        self.ready
            .as_ref()
            .map(|p| (p.mesh.parts, p.mesh.triangles))
    }
    fn resize(&mut self, gpu: &RenderState, size: [u32; 2]) -> Result<(), String> {
        let Some(ready) = &self.ready else {
            return Ok(());
        };
        if self.target.as_ref().is_none_or(|(t, _)| t.size != size) {
            let target = ready.mesh.target(size)?;
            let mut renderer = gpu.renderer.write();
            if let Some((_, id)) = self.target.take() {
                renderer.free_texture(&id);
            }
            let id = renderer.register_native_texture(
                &gpu.device,
                &target.sampled,
                wgpu::FilterMode::Linear,
            );
            self.target = Some((target, id));
            self.last = None;
        }
        Ok(())
    }
    pub fn swarm(
        &mut self,
        gpu: &RenderState,
        size: [u32; 2],
        orbit: Orbit,
        t: f32,
    ) -> Result<Option<Scene>, String> {
        self.resize(gpu, size)?;
        let Some(ready) = &self.ready else {
            return Ok(None);
        };
        let plan = ready.plan.as_ref().ok_or("No assembly plan")?;
        let (target, id) = self.target.as_ref().unwrap();
        let sample = plan.sample(ready.mesh.nodes(), t);
        let projection = ready.mesh.draw_animated(target, orbit, &sample.poses)?;
        self.last = None;
        Ok(Some(Scene {
            image: *id,
            sample,
            projection,
            owners: plan.owners.clone(),
        }))
    }

    pub fn image(
        &mut self,
        gpu: &RenderState,
        size: [u32; 2],
        orbit: Orbit,
        other: &Self,
    ) -> Result<Option<TextureId>, String> {
        self.resize(gpu, size)?;
        let Some(ready) = &self.ready else {
            return Ok(None);
        };
        let (target, id) = self.target.as_ref().unwrap();
        if self.last != Some(orbit) {
            ready
                .mesh
                .draw(target, orbit, other.ready.as_ref().map(|p| &p.mesh))?;
            self.last = Some(orbit);
        }
        Ok(Some(*id))
    }
}
