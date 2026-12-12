use super::{connect, dimensions, scene::Target, Camera, Environment, Scene, World};
use std::sync::Arc;
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{Key, NamedKey},
    window::{Window, WindowId},
};

struct View {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    scene: Scene,
    target: Target,
}

struct Orbit<'a> {
    world: &'a World,
    sky: &'a Environment,
    camera: Camera,
    size: PhysicalSize<u32>,
    exposure: f32,
    cursor: Option<(f64, f64)>,
    dragging: bool,
    view: Option<View>,
    error: Option<String>,
}

pub(super) fn run(
    world: &World,
    camera: Camera,
    w: usize,
    h: usize,
    exposure: f32,
    sky: &Environment,
) -> Result<(), String> {
    let events = EventLoop::new().map_err(|e| e.to_string())?;
    let mut app = Orbit {
        world,
        sky,
        camera,
        exposure,
        size: PhysicalSize::new(w as u32, h as u32),
        cursor: None,
        dragging: false,
        view: None,
        error: None,
    };
    events.run_app(&mut app).map_err(|e| e.to_string())?;
    app.error.map_or(Ok(()), Err)
}

impl Orbit<'_> {
    fn open(&self, events: &ActiveEventLoop) -> Result<View, String> {
        let attributes = Window::default_attributes()
            .with_title("Feta · Drag to orbit · Scroll to zoom · Esc to exit")
            .with_inner_size(self.size);
        let window = events
            .create_window(attributes)
            .map_err(|e| e.to_string())?;
        let window = Arc::new(window);
        let instance = wgpu::Instance::default();
        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| e.to_string())?;
        let (device, queue, adapter) = connect(&instance, Some(&surface))?;
        let PhysicalSize { width, height } = window.inner_size();
        dimensions(&device, width as usize, height as usize)?;
        let mut config = surface
            .get_default_config(&adapter, width, height)
            .ok_or("unsupported GPU surface")?;
        config.format = surface
            .get_capabilities(&adapter)
            .formats
            .into_iter()
            .find(|f| f.is_srgb())
            .ok_or("GPU surface needs an sRGB format")?;
        surface.configure(&device, &config);
        let scene = Scene::new(device, queue, config.format, self.world, self.sky)?;
        let target = scene.target(width, height);
        window.request_redraw();
        Ok(View {
            window,
            surface,
            config,
            scene,
            target,
        })
    }

    fn change(&mut self, event: WindowEvent) -> Result<(), String> {
        let Some(view) = self.view.as_mut() else {
            return Ok(());
        };
        match event {
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                self.dragging = state == ElementState::Pressed;
            }
            WindowEvent::Focused(false) => {
                self.dragging = false;
                self.cursor = None;
            }
            WindowEvent::CursorMoved { position, .. } => {
                let previous = self.cursor.replace((position.x, position.y));
                let Some((x, y)) = previous.filter(|_| self.dragging) else {
                    return Ok(());
                };
                let dx = (position.x - x) as f32 * 0.006;
                let dy = (position.y - y) as f32 * 0.006;
                let c = self.camera;
                let toward = c.toward * dx.cos() - c.right * dx.sin();
                let dir = toward * dy.cos() + c.up * dy.sin();
                let up = c.up * dy.cos() - toward * dy.sin();
                self.camera = Camera::new(dir, up, c.focus, c.width)?;
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let ticks = match delta {
                    MouseScrollDelta::LineDelta(_, n) => n,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 120.,
                };
                let size = self.world.size;
                self.camera.width =
                    (self.camera.width * (-ticks * 0.12).exp()).clamp(size * 0.002, size * 100.);
            }
            WindowEvent::Resized(PhysicalSize { width, height }) if width > 0 && height > 0 => {
                dimensions(&view.scene.device, width as usize, height as usize)?;
                view.config.width = width;
                view.config.height = height;
                view.surface.configure(&view.scene.device, &view.config);
                view.target = view.scene.target(width, height);
            }
            WindowEvent::RedrawRequested => {
                let frame = match view.surface.get_current_texture() {
                    Ok(frame) => frame,
                    Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                        view.surface.configure(&view.scene.device, &view.config);
                        view.window.request_redraw();
                        return Ok(());
                    }
                    Err(wgpu::SurfaceError::Timeout) => {
                        view.window.request_redraw();
                        return Ok(());
                    }
                    Err(e) => return Err(e.to_string()),
                };
                view.scene
                    .present(&view.target, frame, self.camera, self.exposure);
                return Ok(());
            }
            _ => return Ok(()),
        }
        view.window.request_redraw();
        Ok(())
    }
}

impl ApplicationHandler for Orbit<'_> {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.view.is_none() {
            match self.open(events) {
                Ok(view) => self.view = Some(view),
                Err(e) => {
                    self.error = Some(e);
                    events.exit();
                }
            }
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match &event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::KeyboardInput { event, .. }
                if event.logical_key == Key::Named(NamedKey::Escape) =>
            {
                events.exit()
            }
            _ => {
                if let Err(e) = self.change(event) {
                    self.error = Some(e);
                    events.exit();
                }
            }
        }
    }
}
