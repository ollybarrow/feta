//! Read-only FDM inspection. No command is executed or sent to a machine.
mod commands;
mod motion;
mod report;
mod template;
#[cfg(test)]
mod tests;
mod words;

use super::{firmware::Firmware, Settings};
pub(super) use report::{analyze, preview};
use serde::Serialize;

const MAX_BYTES: usize = 128 << 20;
const XYZ: [u8; 3] = *b"XYZ";
type Point = [f64; 3];

#[derive(Clone, Copy, Default)]
struct Extruder {
    e: f64,
    debt: f64,
}

#[derive(Default, Serialize)]
struct Layer {
    z: Option<f64>,
    count: usize,
    moves: Vec<(f64, f64, f64, f64, u8)>,
    #[serde(skip)]
    categories: [usize; 3],
}

#[derive(Default)]
struct Path {
    layers: Vec<Layer>,
    markers: bool,
    pending: bool,
    stride: usize,
}

struct Job {
    bed: Point,
    firmware: Firmware,
    pos: Point,
    offset: Point,
    relative: bool,
    relative_e: bool,
    unit: f64,
    flow: f64,
    speed: f64,
    feed: f64,
    tools: [Extruder; 16],
    tool: usize,
    role: u8,
    path: Path,
    low: Point,
    high: Point,
    out_of_bed: usize,
    travel_moves: usize,
    extrusion_moves: usize,
    travel: f64,
    extrusion: f64,
    filament: f64,
    retracted: f64,
    motion_time: f64,
    slicer_time: Option<f64>,
    elapsed_time: Option<f64>,
    slicer: Option<&'static str>,
    nozzle: Option<f64>,
    bed_temp: Option<f64>,
    warnings: Vec<String>,
    complete: bool,
}

impl Job {
    fn new(bed: Point, firmware: Firmware, stride: usize) -> Self {
        Self {
            bed,
            firmware,
            pos: [0.; 3],
            offset: [0.; 3],
            relative: false,
            relative_e: false,
            unit: 1.,
            flow: 1.,
            speed: 1.,
            feed: 0.,
            tools: [Extruder::default(); 16],
            tool: 0,
            role: 6,
            path: Path {
                stride,
                ..Default::default()
            },
            low: [f64::INFINITY; 3],
            high: [f64::NEG_INFINITY; 3],
            out_of_bed: 0,
            travel_moves: 0,
            extrusion_moves: 0,
            travel: 0.,
            extrusion: 0.,
            filament: 0.,
            retracted: 0.,
            motion_time: 0.,
            slicer_time: None,
            elapsed_time: None,
            slicer: None,
            nozzle: None,
            bed_temp: None,
            warnings: Vec::new(),
            complete: true,
        }
    }

    fn warn(&mut self, text: &str) {
        if self.warnings.len() < 32 && !self.warnings.iter().any(|s| s == text) {
            self.warnings.push(text.into());
        }
    }

    fn incomplete(&mut self, text: &str) {
        self.complete = false;
        self.warn(text);
    }
}

fn parse(data: &[u8], settings: &Settings, stride: usize) -> Result<Job, String> {
    if data.len() > MAX_BYTES || data.contains(&0) {
        return Err("expected plain-text G-code up to 128 MiB".into());
    }
    let bed = settings.bed_mm;
    if !bed.iter().all(|&d| d.is_finite() && d > 0.) {
        return Err("bed dimensions must be positive and finite".into());
    }
    let text = std::str::from_utf8(data).map_err(|_| "expected UTF-8 G-code")?;
    let mut job = Job::new(bed, Firmware::parse(&settings.firmware)?, stride);
    for (n, row) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        if row.len() > 16384 {
            return Err(format!("G-code line {} exceeds 16 KiB", n + 1));
        }
        let row = if let Some((before, c)) = row.split_once(';') {
            job.comment(c.trim());
            before
        } else {
            row
        };
        let mut line = row.split('*').next().unwrap().trim();
        let context = |e: String| format!("G-code line {}: {e}", n + 1);
        while line.starts_with('(') {
            line = line
                .split_once(')')
                .ok_or_else(|| context("unterminated comment".into()))?
                .1
                .trim_start();
        }
        if line.is_empty() || line == "%" {
            continue;
        }
        let code = words::command(&mut line).map_err(context)?;
        job.command(&code, line).map_err(context)?;
    }
    // A trailing marker with no further deposits is not a print layer.
    if job.path.layers.len() > 1 && job.path.layers.last().unwrap().z.is_none() {
        let trailing = job.path.layers.pop().unwrap();
        let previous = job.path.layers.last_mut().unwrap();
        previous.count += trailing.count;
        previous.moves.extend(trailing.moves);
    }
    if !job.motion_time.is_finite() {
        return Err("motion duration out of range".into());
    }
    if job.travel_moves + job.extrusion_moves == 0 {
        return Err("no linear XYZ motion found in G-code".into());
    }
    if job.extrusion_moves == 0 {
        job.incomplete("No deposited segments detected.");
    }
    if job.out_of_bed > 0 {
        job.warn("Extruding moves leave the rectangular build volume.");
    }
    Ok(job)
}
