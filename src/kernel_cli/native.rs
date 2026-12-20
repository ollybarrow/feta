//! Independent Rust reference. Compare world coordinates natively, then encode
//! the extrema for comparison with the integer-only Rattle implementation.
use feta::{
    model::Mesh,
    session::{MAX_PARTS, MAX_VERTICES},
};
use serde_json::{json, Value};

pub(super) struct Check {
    pub request: Vec<u8>,
    pub expected: Vec<u8>,
    pub report: Value,
}

struct Bounds {
    min: [f32; 3],
    max: [f32; 3],
}

impl Bounds {
    fn indexed(mesh: &Mesh) -> Result<Self, String> {
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for &id in &mesh.indices {
            let point = mesh
                .positions
                .get(id as usize)
                .ok_or("invalid vertex index")?;
            for i in 0..3 {
                min[i] = min[i].min(point[i]);
                max[i] = max[i].max(point[i]);
            }
        }
        Ok(Self { min, max })
    }

    fn write(&self, out: &mut Vec<u8>) {
        for v in self.min.into_iter().chain(self.max) {
            let bits = if v == 0.0 { 0 } else { v.to_bits() };
            let key = if v < 0.0 { !bits } else { bits ^ (1 << 31) };
            out.extend_from_slice(&key.to_le_bytes());
        }
    }

    fn relation(&self, other: &Self) -> u8 {
        let mut contact = false;
        for i in 0..3 {
            let lo = self.min[i].max(other.min[i]);
            let hi = self.max[i].min(other.max[i]);
            if lo > hi {
                return 0;
            }
            contact |= lo == hi;
        }
        if contact {
            1
        } else {
            2
        }
    }
}

fn word(bytes: &mut Vec<u8>, n: usize) {
    // Counts are bounded before serialization, including validated storyboards.
    bytes.extend_from_slice(&(n as u32).to_le_bytes());
}

pub(super) fn measure(meshes: &[&Mesh], shots: &[usize]) -> Result<Check, String> {
    if meshes.is_empty() || meshes.len() > MAX_PARTS {
        return Err(format!("expected 1..{MAX_PARTS} kernel parts"));
    }
    let mut request = b"FK01".to_vec();
    word(&mut request, meshes.len());
    let mut expected = b"FR01".to_vec();
    let mut bounds = Vec::new();
    let mut parts = Vec::new();
    let (mut vertices, mut triangles) = (0, 0);
    for &m in meshes {
        let n = m.positions.len();
        let t = m.indices.len() / 3;
        if n < 3 || t == 0 || !m.indices.len().is_multiple_of(3) {
            return Err(format!("invalid triangle mesh {:?}", m.name));
        }
        vertices += n;
        triangles += t;
        if vertices > MAX_VERTICES || triangles > 2_000_000 {
            return Err("kernel limit is 1,000,000 vertices and 2,000,000 triangles".into());
        }
        word(&mut request, n);
        word(&mut request, t);
        for v in m.positions.iter().flatten() {
            if !v.is_finite() {
                return Err("kernel requires finite coordinates".into());
            }
            request.extend_from_slice(&v.to_le_bytes());
        }
        for id in &m.indices {
            request.extend_from_slice(&id.to_le_bytes());
        }
        let b = Bounds::indexed(m)?;
        b.write(&mut expected);
        parts.push(json!({"name":m.name,"min":b.min,"max":b.max}));
        bounds.push(b);
    }

    let mut counts = [0_usize; 3];
    let mut candidates = Vec::new();
    for (i, a) in bounds.iter().enumerate() {
        for (j, b) in bounds.iter().enumerate().skip(i + 1) {
            let class = a.relation(b);
            counts[class as usize] += 1;
            expected.push(class);
            if class > 0 && candidates.len() < 32 {
                candidates.push(json!({"parts":[meshes[i].name,meshes[j].name],
                    "relation":if class==1 {"touching"} else {"overlapping"}}));
            }
        }
    }

    word(&mut request, shots.len());
    let mut frames = 0;
    for (shot, &duration) in shots.iter().enumerate() {
        word(&mut request, duration);
        for local in 0..duration {
            expected.push(shot as u8);
            word(&mut expected, local);
        }
        frames += duration;
    }
    let [separate, touching, overlapping] = counts;
    let report = json!({
        "engine":"rust","comparison":{"status":"not_requested"},
        "parts":parts.len(),"vertices":vertices,"triangles":triangles,"boundsMetres":parts,
        "boxPairs":{"total":separate+touching+overlapping,"separate":separate,
            "touching":touching,"overlapping":overlapping,"sample":candidates},
        "timeline":{"shots":shots.len(),"frames":frames}
    });
    Ok(Check {
        request,
        expected,
        report,
    })
}
