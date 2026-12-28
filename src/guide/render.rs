//! Flat orthographic assembly illustrations. All positions are in metres
//! except the explicit offsets supplied by the assembly author.
mod arrow;
mod camera;
mod ink;
mod raster;
#[cfg(test)]
mod tests;

use feta::model::Mesh;

const AA: usize = 4;
const PRINT: usize = 2;
const FIT: f64 = 0.87;
const SIDE: f64 = 0.87;
const PAPER: Color = [255; 3];
const INK: Color = [41, 50, 60];
const INSTALLED: Color = [241, 243, 245];
const INSTALLED_SIDE: Color = [224, 228, 231];
const GREY: Color = [158, 167, 175];
const CREASE_COS: f64 = 0.913545; // 24 degrees
type Color = [u8; 3];
type Point = [f64; 2];
type Vec3 = [f64; 3];

pub(super) struct Body<'a> {
    pub mesh: &'a Mesh,
    pub color: Option<Color>,
    pub offset_mm: [f32; 3],
}

pub(super) struct Picture {
    pub rgb: Vec<u8>,
    pub print: Vec<u8>,
    pub anchors: Vec<Option<[usize; 2]>>,
}

pub(super) fn draw(
    bodies: &[Body<'_>],
    width: usize,
    height: usize,
    view: [f32; 3],
    scale: Option<f32>,
) -> Result<Picture, String> {
    if width.min(height) < 8 || width.saturating_mul(height) > 2_000_000 {
        return Err("invalid guide illustration dimensions".into());
    }
    let size = [width, height];
    let camera = camera::Camera::fit(bodies, size, view, scale)?;
    let mut buffer = raster::Buffer::new(size);
    let mut guides = Vec::new();
    for (id, body) in bodies.iter().enumerate() {
        let vertices = camera.vertices(body);
        buffer.paint(&vertices, body, id, camera.vertical())?;
        guides.push(arrow::Guide::new(&vertices, camera.motion(body)?));
    }
    let strokes = ink::trace(&buffer, size);
    let mut print = ink::finish(buffer, size, strokes, &mut guides);
    for guide in &guides {
        guide.paint(&mut print, size);
    }
    Ok(Picture {
        rgb: screen(&print, width),
        print,
        anchors: guides.into_iter().map(|g| g.anchor).collect(),
    })
}

// Average the four print pixels, including their arrow coverage, into
// one display pixel. The two editions share a single visibility pass.
fn screen(print: &[u8], width: usize) -> Vec<u8> {
    let stride = width * PRINT * 3;
    let mut rgb = Vec::with_capacity(print.len() / (PRINT * PRINT));
    for rows in print.chunks_exact(stride * PRINT) {
        for x in (0..stride).step_by(PRINT * 3) {
            for k in x..x + 3 {
                let sum = rows[k] as u16
                    + rows[k + 3] as u16
                    + rows[k + stride] as u16
                    + rows[k + stride + 3] as u16;
                rgb.push(((sum + 2) / 4) as u8);
            }
        }
    }
    rgb
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(a: Vec3) -> Option<Vec3> {
    let length = dot(a, a).sqrt();
    (length.is_finite() && length > 0.).then(|| a.map(|v| v / length))
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
