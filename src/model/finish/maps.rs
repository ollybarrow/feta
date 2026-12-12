use super::{pattern::pixel, Preset};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{cell::RefCell, collections::VecDeque, sync::Arc};

pub(super) const N: usize = 256;

#[derive(PartialEq)]
struct Recipe {
    preset: Option<Preset>,
    seed: u32,
    strength: [f32; 7],
    edges: Vec<u8>,
}

type Maps = [Arc<str>; 3];
thread_local! {
    // Reuse identical tiles on repeated parts, with bounded lifetime and size.
    static CACHE: RefCell<VecDeque<(Recipe,Maps)>>=const { RefCell::new(VecDeque::new()) };
}

pub(super) fn generate(
    preset: Option<Preset>,
    seed: u32,
    strength: [f32; 7],
    edges: Vec<u8>,
) -> Result<Maps, String> {
    let recipe = Recipe {
        preset,
        seed,
        strength,
        edges,
    };
    CACHE.with_borrow_mut(|cache| {
        if let Some((_, maps)) = cache.iter().find(|(r, _)| r == &recipe) {
            return Ok(maps.clone());
        }
        let maps = recipe.bake()?;
        if cache.len() >= 16 {
            cache.pop_front();
        }
        cache.push_back((recipe, maps.clone()));
        Ok(maps)
    })
}

impl Recipe {
    fn bake(&self) -> Result<Maps, String> {
        let sample: Vec<_> = (0..N * N)
            .map(|i| {
                let edge = self.edges.get(i).copied().unwrap_or(0) as f32 / 255.;
                pixel(i % N, i / N, self.preset, self.seed, self.strength, edge)
            })
            .collect();
        let mut color = Vec::with_capacity(N * N);
        let mut mr = Vec::with_capacity(3 * N * N);
        let mut normal = Vec::with_capacity(3 * N * N);
        let byte = |t: f32| (t * 255.).round() as u8;
        for (i, &[c, r, m, _]) in sample.iter().enumerate() {
            color.push(byte(c));
            mr.extend([255, byte(r), byte(m)]);
            let (x, y) = (i % N, i / N);
            let h = |x: usize, y: usize| sample[(y % N) * N + x % N][3];
            let dx = h(x + N - 1, y) - h(x + 1, y);
            // glTF tangent +Y points along increasing V.
            let dy = h(x, y + N - 1) - h(x, y + 1);
            let inv = 0.5 / (1. + dx * dx + dy * dy).sqrt();
            normal.extend([dx, dy, 1.].map(|v| byte(0.5 + inv * v)));
        }
        Ok([
            encode(color, png::ColorType::Grayscale)?,
            encode(mr, png::ColorType::Rgb)?,
            encode(normal, png::ColorType::Rgb)?,
        ]
        .map(Arc::from))
    }
}

fn encode(data: Vec<u8>, color: png::ColorType) -> Result<String, String> {
    let mut bytes = vec![];
    let mut encoder = png::Encoder::new(&mut bytes, N as u32, N as u32);
    encoder.set_color(color);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(&data).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(STANDARD.encode(bytes))
}
