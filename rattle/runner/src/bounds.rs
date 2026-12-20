//! Exact ordering for finite binary32, including subnormals. Collapse signed zero.
//! Use unsigned keys so the scalar contracts need no floating-point assumptions.
use super::Input;
use geometry::{axis, lower, triangle, upper};

fn key(bits: u32) -> Option<u32> {
    let magnitude = bits & 0x7fff_ffff;
    if magnitude >= 0x7f80_0000 {
        return None;
    }
    if bits > 0x8000_0000 {
        Some(!bits)
    } else {
        Some(magnitude | 0x8000_0000)
    }
}

pub struct Bounds {
    min: [u32; 3],
    max: [u32; 3],
}

impl Bounds {
    fn include(&mut self, point: [u32; 3]) {
        for i in 0..3 {
            self.min[i] = lower(self.min[i], point[i]);
            self.max[i] = upper(self.max[i], point[i]);
        }
    }

    pub fn write(&self, answer: &mut Vec<u8>) {
        for i in 0..3 {
            answer.extend_from_slice(&self.min[i].to_le_bytes());
        }
        for i in 0..3 {
            answer.extend_from_slice(&self.max[i].to_le_bytes());
        }
    }

    pub fn relation(&self, other: &Self) -> u8 {
        let mut class = 2;
        for i in 0..3 {
            let overlap = axis(self.min[i], self.max[i], other.min[i], other.max[i]);
            class = lower(class, overlap);
        }
        class as u8
    }
}

pub struct Budget {
    vertices: u32,
    triangles: u32,
}

impl Budget {
    pub fn new() -> Self {
        Self {
            vertices: 1_000_000,
            triangles: 2_000_000,
        }
    }

    pub fn measure(&mut self, input: &mut Input<'_>) -> Option<Bounds> {
        let vertices = input.word()?;
        let faces = input.word()?;
        if vertices < 3 || vertices > self.vertices || faces == 0 || faces > self.triangles {
            return None;
        }
        self.vertices -= vertices;
        self.triangles -= faces;
        let mut points = Vec::new();
        for _ in 0..vertices {
            let x = key(input.word()?)?;
            let y = key(input.word()?)?;
            let z = key(input.word()?)?;
            points.push([x, y, z]);
        }
        let mut bounds = Bounds {
            min: [u32::MAX; 3],
            max: [0; 3],
        };
        for _ in 0..faces {
            let a = input.word()?;
            let b = input.word()?;
            let c = input.word()?;
            if !triangle(a, b, c, vertices) {
                return None;
            }
            bounds.include(points[a as usize]);
            bounds.include(points[b as usize]);
            bounds.include(points[c as usize]);
        }
        Some(bounds)
    }
}
