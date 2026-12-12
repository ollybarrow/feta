use super::*;
use feta::operations::Fault;
use serde_json::{json, Value};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::JoinHandle,
};

type Output = Result<Value, Fault>;
#[derive(Clone, Default)]
pub(super) struct Running(Arc<Mutex<Option<JoinHandle<Output>>>>, Arc<AtomicBool>);

impl Running {
    fn start(&self, args: Vec<String>, ctx: Context) {
        let failed = self.1.clone();
        *self.0.lock().unwrap() = Some(std::thread::spawn(move || {
            let result = crate::studio::run(&args);
            failed.store(result.is_err(), Ordering::Release);
            ctx.request_repaint();
            result
        }));
    }
    pub fn failed(&self) -> bool {
        self.1.load(Ordering::Acquire)
    }
}

pub(in crate::live) fn window(root: &Path, view: View, start: Option<Vec<String>>) -> Output {
    let path = root.to_path_buf();
    let state = if start.is_some() {
        Project::default()
    } else {
        project::read(root, view.candidate.as_deref())?
    };
    let selected = view
        .frame
        .and_then(|n| state.frames.get(n - 1))
        .map(|f| f.id.clone());
    let movie = view.movie.is_some();
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size(if movie { [1120., 630.] } else { [1344., 844.] })
            .with_resizable(!movie)
            .with_min_inner_size([900., 600.])
            .with_title("Feta Studio · Live"),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    let cap = match &view.movie {
        Some(path) => Some(capture::Capture::movie(path)?),
        None => view
            .snapshot
            .as_deref()
            .map(capture::Capture::new)
            .transpose()?,
    };
    let result = cap.as_ref().map(|c| c.result.clone());
    let worker = Running::default();
    let running = worker.clone();
    eframe::run_native(
        "Feta Studio",
        options,
        Box::new(move |cc| {
            setup(&cc.egui_ctx);
            let gpu = cc.wgpu_render_state.clone().ok_or("Studio requires wgpu")?;
            if let Some(args) = start {
                running.start(args, cc.egui_ctx.clone());
            }
            Ok(Box::new(App {
                root: path,
                state,
                gpu,
                running,
                active: selected,
                candidate: view.candidate,
                subject: Pane::default(),
                previous: Pane::default(),
                compare: view.compare,
                paint: view.paint.unwrap_or(Paint::Original),
                orbit: Orbit::default(),
                play: None,
                swarm: view.swarm.then(swarm::Player::default),
                next_scan: Instant::now(),
                capture: cap,
                input: String::new(),
                notice: String::new(),
                confirm_stop: false,
                error: None,
            }))
        }),
    )
    .map_err(|e| format!("live window: {e}"))?;
    if let Some(result) = result {
        return result
            .lock()
            .unwrap()
            .take()
            .ok_or("capture interrupted")?
            .map_err(Into::into);
    }
    if let Some(thread) = worker.0.lock().unwrap().take() {
        return thread.join().map_err(|_| "Studio thread stopped")?;
    }
    Ok(json!({"project":root,"closed":true}))
}
