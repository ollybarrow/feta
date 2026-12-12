use super::{
    geometry::World,
    math::{vector, V},
};
use serde_json::{json, Value};
#[derive(Clone, Copy)]
pub(super) struct Camera {
    pub focus: V,
    pub right: V,
    pub up: V,
    pub toward: V,
    pub width: f32,
}
impl Camera {
    pub fn new(toward: V, up: V, focus: V, width: f32) -> Result<Self, String> {
        let toward = toward.unit();
        let right = up.cross(toward).unit();
        let up = toward.cross(right);
        if !focus.finite()
            || !toward.finite()
            || !up.finite()
            || up.dot(up) < 0.99
            || !width.is_finite()
            || width <= 0.
        {
            return Err("invalid camera frame".into());
        }
        Ok(Self {
            toward,
            right,
            up,
            focus,
            width,
        })
    }
    pub fn fit(world: &World, toward: V, up: V, aspect: f32) -> Result<Self, String> {
        let mut c = Self::new(toward, up, world.center, world.size)?;
        let (mut lo, mut hi) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
        for v in &world.verts {
            let p = v.p - c.focus;
            for (k, s) in [p.dot(c.right), p.dot(c.up)].into_iter().enumerate() {
                lo[k] = lo[k].min(s);
                hi[k] = hi[k].max(s)
            }
        }
        c.focus = c.focus + c.right * ((lo[0] + hi[0]) * 0.5) + c.up * ((lo[1] + hi[1]) * 0.5);
        c.width = ((hi[0] - lo[0]).max((hi[1] - lo[1]) * aspect) * 1.11).max(world.size * 1e-5);
        Ok(c)
    }
    pub fn project(self, point: V, w: usize, h: usize) -> V {
        let v = point - self.focus;
        let scale = w as f32 / self.width;
        V(
            w as f32 * 0.5 + v.dot(self.right) * scale,
            h as f32 * 0.5 - v.dot(self.up) * scale,
            v.dot(self.toward),
        )
    }
    pub fn json(self) -> Value {
        json!({"width":self.width,"target_gltf":self.focus.array(),"toward_camera_gltf":self.toward.array()})
    }
}

pub(super) fn axes(config: &Value) -> Result<(V, V), String> {
    let front = config
        .get("front")
        .map(vector)
        .transpose()?
        .unwrap_or(V::FRONT)
        .unit();
    let up = config
        .get("up")
        .map(vector)
        .transpose()?
        .unwrap_or(V::UP)
        .unit();
    if front.dot(front) < 0.99 || up.dot(up) < 0.99 || front.dot(up).abs() > 0.01 {
        return Err("camera front and up must be perpendicular unit directions".into());
    }
    Ok((front, up))
}

/// Check an authored camera before other components have been assembled.
pub fn validate_camera(path: &std::path::Path) -> Result<(), String> {
    let camera = super::read(path)?;
    axes(&camera)?;
    let detail = &camera["detail"];
    if let Some(target) = detail.get("target") {
        vector(target)?;
    }
    if let Some(width) = detail.get("width") {
        camera_width(width)?;
    }
    if !matches!(
        detail["view"].as_str().unwrap_or("hero"),
        "front" | "side" | "hero"
    ) {
        return Err("unknown detail view".into());
    }
    Ok(())
}

pub(super) fn camera_width(v: &Value) -> Result<f32, String> {
    v.as_f64()
        .map(|x| x as f32)
        .filter(|x| x.is_finite() && *x > 0.)
        .ok_or("expected a positive finite camera width".into())
}
