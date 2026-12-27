//! Undistorted pinhole observations. Pixel coordinates start at the top
//! left corner, so the first pixel centre is (0.5, 0.5).
use super::{epipolar, Pixel, Result};
use crate::{
    model::math::{add, cross, dot, scale, sub, unit, V},
    operations::vision::markers,
};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Input {
    eye: V,
    target: V,
    up: V,
    focal_px: f64,
    principal_px: Pixel,
    pixels: Option<Vec<Vec<Pixel>>>,
    markers: Option<Value>,
}

pub(super) struct Camera {
    pub eye: V,
    pub points: Vec<Vec<Option<Pixel>>>,
    pub matched: bool,
    forward: V,
    right: V,
    down: V,
    focal: f64,
    principal: Pixel,
}

impl Camera {
    pub fn read(value: Value, first: Option<&Self>, limit: f64) -> Result<Self> {
        if value.get("pixels").is_some() == value.get("markers").is_some() {
            return Err("each view requires either pixels or markers".into());
        }
        let input = Input::deserialize(value)?;
        if input.focal_px <= 0. || input.eye.iter().chain(&input.target).any(|x| x.abs() > 1e9) {
            return Err(
                "expected positive focalPx and eye and target coordinates within ±1e9".into(),
            );
        }
        let forward = unit(sub(input.target, input.eye)).ok_or("eye and target must differ")?;
        let up = unit(input.up).ok_or("expected a nonzero up vector")?;
        let side = cross(forward, up);
        if dot(side, side) < 1e-12 {
            return Err("up is parallel to the viewing direction".into());
        }
        let right = unit(side).ok_or("invalid camera basis")?;
        let mut view = Self {
            eye: input.eye,
            points: Vec::new(),
            matched: false,
            forward,
            right,
            down: cross(forward, right),
            focal: input.focal_px,
            principal: input.principal_px,
        };
        let points = match (input.pixels, input.markers) {
            (Some(grid), None) => grid,
            (None, Some(source)) if source["order"] == "epipolar" => {
                let anchor =
                    first.ok_or("epipolar matching requires a complete ordered first view")?;
                let dots = markers::unordered(source, anchor.points.len(), anchor.points[0].len())?;
                view.points = epipolar::assign(anchor, &view, dots, limit)?;
                view.matched = true;
                return Ok(view);
            }
            (None, Some(source)) => markers::extract(source)?,
            _ => return Err("empty view".into()),
        };
        let columns = points.first().map_or(0, Vec::len);
        if !(2..=64).contains(&columns)
            || !(2..=64).contains(&points.len())
            || points.iter().any(|row| row.len() != columns)
        {
            return Err("expected a rectangular grid with 2..64 rows and columns".into());
        }
        view.points = points
            .into_iter()
            .map(|r| r.into_iter().map(Some).collect())
            .collect();
        Ok(view)
    }

    pub fn direction(&self, [x, y]: Pixel) -> V {
        let x = scale(self.right, x - self.principal[0]);
        let y = scale(self.down, y - self.principal[1]);
        add(scale(self.forward, self.focal), add(x, y))
    }

    pub fn ray(&self, pixel: Pixel) -> Result<V> {
        unit(self.direction(pixel)).ok_or_else(|| "invalid ray".into())
    }

    pub fn error(&self, point: V, [x, y]: Pixel) -> Result<f64> {
        let delta = sub(point, self.eye);
        let depth = dot(delta, self.forward);
        if depth <= 0. {
            return Err("reconstructed point must be in front of every camera".into());
        }
        let project = |v| self.focal * (dot(delta, v) / depth);
        let dx = project(self.right) - (x - self.principal[0]);
        let dy = project(self.down) - (y - self.principal[1]);
        Ok(dx.hypot(dy))
    }
}
