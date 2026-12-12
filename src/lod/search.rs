//! Search from the master every time. Byte cost includes JSON, PNGs and padding.
use super::{bake_selected, generate, textures};
use feta::{
    audit::{Plan, Report},
    inspect,
    model::{Mesh, Scene},
    operations::Fault,
    optimize,
};
use std::{fs, path::Path};

pub(super) struct Source<'a> {
    pub scene: &'a Scene,
    pub high: &'a [&'a Mesh],
    pub total: usize,
    pub span: f32,
    pub bytes: usize,
    pub plan: Option<&'a Plan>,
    pub bake_size: usize,
}

pub(super) struct Candidate {
    pub file: Vec<u8>,
    pub triangles: usize,
    pub vertices: usize,
    pub textures: usize,
    pub palette: bool,
    pub baked: Vec<String>,
    pub audit: Option<Report>,
    pub tol: f32,
    pub attempts: usize,
}

impl Source<'_> {
    fn sample(&self, tol: f32) -> Result<Candidate, Fault> {
        let mut low = if tol == 0. {
            self.high.iter().map(|m| (*m).clone()).collect()
        } else {
            let ratio = (self.span * 0.00009 / tol).clamp(0.03, 0.65);
            generate(self.scene, self.high, tol, ratio, tol * 1.2)
        };
        let baked = bake_selected(self.high, &mut low, self.bake_size);
        // Try lossless PNGs first. Only allow a palette approximation if
        // the measured packed size actually requires it.
        let pack = |parts: &[Mesh]| optimize::pack_level(&parts.iter().collect::<Vec<_>>());
        let mut textures = textures::compress(&mut low, usize::MAX)?;
        let (mut file, triangles, vertices) = pack(&low)?;
        let mut palette = false;
        if file.len() > self.bytes && textures > 0 {
            let available = self
                .bytes
                .saturating_sub(file.len().saturating_sub(textures) + 128);
            let reduced = textures::compress(&mut low, available)?;
            if reduced < textures {
                file = pack(&low)?.0;
                textures = reduced;
                palette = true;
            }
        }
        Ok(Candidate {
            file,
            triangles,
            vertices,
            textures,
            palette,
            baked,
            audit: None,
            tol,
            attempts: 0,
        })
    }

    fn check(&self, path: &Path, c: &mut Candidate) -> Result<bool, Fault> {
        fs::write(path, &c.file)?;
        let bounds = inspect::part_bounds(path)?;
        if bounds.len() != self.high.len()
            || bounds.iter().zip(self.high).any(|(p, m)| p.name != m.name)
        {
            return Err("LOD changed part names or count".into());
        }
        if let Some(plan) = self.plan {
            let report = plan.inspect(path)?;
            if !report.pass {
                return Ok(false);
            }
            c.audit = Some(report);
        }
        Ok(true)
    }

    pub fn fit(&self, dir: &Path, target: usize, i: usize) -> Result<Candidate, Fault> {
        if target < self.high.len() {
            return Err("triangle budget below part count".into());
        }
        let seed = self.span * 0.000267 * (self.total as f32 / target as f32).max(1.).powf(0.75);
        let mut tol = if self.total <= target { 0. } else { seed };
        let mut lower = 0.;
        let mut best: Option<Candidate> = None;
        let mut smallest = (usize::MAX, usize::MAX);
        let mut rejected = 0;
        let mut attempts = 0;
        for _ in 0..12 {
            attempts += 1;
            let mut c = self.sample(tol)?;
            smallest = (smallest.0.min(c.triangles), smallest.1.min(c.file.len()));
            let pressure =
                (c.triangles as f32 / target as f32).max(c.file.len() as f32 / self.bytes as f32);
            if c.triangles <= target && c.file.len() <= self.bytes {
                if self.check(&dir.join("candidate.glb"), &mut c)? {
                    best = Some(c);
                    if tol == 0. || pressure >= 0.995 {
                        break;
                    }
                    tol = if lower > 0. {
                        (tol + lower) * 0.5
                    } else {
                        tol * pressure.powf(1.45).clamp(0.32, 0.9)
                    };
                    continue;
                }
                rejected += 1;
            }
            lower = tol;
            if let Some(ok) = &best {
                if ok.tol - tol <= ok.tol * 0.01 {
                    break;
                }
                tol = (ok.tol + tol) * 0.5;
            } else if tol == 0. {
                tol = seed;
            } else {
                tol *= pressure.powf(1.55).clamp(1.045, 2.2);
            }
        }
        let mut c = best.ok_or_else(|| {
            format!(
                "no valid lod{i} within {target} triangles and {} bytes after {attempts} trials \
             (observed minima {} triangles, {} bytes, {rejected} failed audits)",
                self.bytes, smallest.0, smallest.1
            )
        })?;
        c.attempts = attempts;
        Ok(c)
    }
}
