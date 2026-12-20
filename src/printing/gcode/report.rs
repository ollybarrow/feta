//! Summarize measured moves and generate a bounded preview from the same parser.
use super::{parse, template, Layer, Point, Settings};
use serde::Serialize;
use serde_json::{json, Value};

const MAX_SEGMENTS: usize = 160_000;

pub(in crate::printing) fn analyze(data: &[u8], settings: &Settings) -> Result<Value, String> {
    let diameter = settings.filament_mm;
    let density = settings.density;
    let price_kg = settings.price_kg;
    if ![diameter, density, price_kg].iter().all(|n| n.is_finite())
        || diameter <= 0.
        || density <= 0.
        || price_kg < 0.
    {
        return Err(
            "expected positive filament diameter and density, and non-negative price".into(),
        );
    }
    let job = parse(data, settings, 0)?;
    let mass = job.filament * std::f64::consts::PI * (diameter / 2.).powi(2) * density / 1000.;
    let cost = mass * price_kg / 1000.;
    if !mass.is_finite() || !cost.is_finite() {
        return Err("material estimate out of range".into());
    }
    let bounds = (job.extrusion_moves > 0).then(|| json!({"min":job.low,"max":job.high}));
    let slicer_time = job.slicer_time.or(job.elapsed_time);
    Ok(json!({
        "slicer":job.slicer,"complete":job.complete,"warnings":job.warnings,
        "layers":job.path.layers.iter().filter(|layer|layer.z.is_some()).count(),
        "bed_mm":job.bed,"printed_bounds_mm":bounds,
        "in_bed":job.out_of_bed==0 && job.extrusion_moves>0 && job.complete,
        "out_of_bed_moves":job.out_of_bed,
        "travel_moves":job.travel_moves,"extrusion_moves":job.extrusion_moves,
        "travel_mm":job.travel,"extrusion_mm":job.extrusion,
        "filament_mm":job.filament,"retracted_mm":job.retracted,"mass_g":mass,"cost":cost,
        "time_s":slicer_time.unwrap_or(job.motion_time),"slicer_time_s":slicer_time,
        "motion_time_s":job.motion_time,"max_nozzle_c":job.nozzle,"max_bed_c":job.bed_temp
    }))
}

pub(in crate::printing) fn preview(data: &[u8], settings: &Settings) -> Result<String, String> {
    // Count first, then keep at most the sample budget plus three per layer.
    // All displayed segments use their own endpoints. No invented joins.
    let source = parse(data, settings, 0)?;
    if source.extrusion_moves == 0 {
        return Err("no deposited toolpath to preview".into());
    }
    let segments: usize = source.path.layers.iter().map(|l| l.count).sum();
    let stride = segments.div_ceil(MAX_SEGMENTS).max(1);
    let job = parse(data, settings, stride)?;
    let drawn: usize = job.path.layers.iter().map(|l| l.moves.len()).sum();
    // Embed only finite numerical measurements, never printer commands,
    // paths, filenames, free-form comments or user-provided labels.
    #[derive(Serialize)]
    struct Viewer {
        bed: Point,
        layers: Vec<Layer>,
        skipped: usize,
        seconds: f64,
        filament: f64,
        warnings: usize,
    }
    let data = Viewer {
        bed: job.bed,
        layers: job.path.layers,
        skipped: segments - drawn,
        seconds: job
            .slicer_time
            .or(job.elapsed_time)
            .unwrap_or(job.motion_time),
        filament: job.filament,
        warnings: job.warnings.len(),
    };
    let json = serde_json::to_string(&data).map_err(|e| e.to_string())?;
    Ok(template::HTML.replace("__FETA_DATA__", &json))
}
