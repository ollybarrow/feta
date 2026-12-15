//! Rebuild the README motorcycle, check the exported geometry and render a 4K PNG.
//! Run from the repo root with cargo run --locked --release --example heritage.
use feta::{
    audit, glb,
    inspect::photo::{Settings, UHD_4K},
    model::Surface,
    project::{self, Edit, Snapshot},
    semantic,
};
use serde::Deserialize;
use serde_json::json;
use std::{
    collections::BTreeSet,
    env,
    error::Error,
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Finish {
    select: Vec<String>,
    color: Option<String>,
    material: Surface,
    #[serde(default)]
    keep_base_color_png: bool,
}

fn scrambler(base: &Path) -> Result<Snapshot> {
    let mut model = Snapshot {
        scene: serde_json::from_slice(&fs::read(base.join("scene.json"))?)?,
        groups: Default::default(),
    };
    let mut edits = Vec::new();
    for entry in fs::read_dir(base.join("scrambler/edits"))? {
        let path = entry?.path();
        if path.extension().is_some_and(|s| s == "json") {
            edits.push(path);
        }
    }
    edits.sort();
    for (i, file) in edits.iter().enumerate() {
        let edit: Edit = serde_json::from_slice(&fs::read(file)?)?;
        if edit.base != i as u64 + 1 {
            return Err(format!("Unexpected revision in {}", file.display()).into());
        }
        model = semantic::apply(&model, &edit.ops)?;
    }
    Ok(model)
}

// Use the same named selections and part locks as a normal history edit.
fn finish(model: &Snapshot, palette: &Path) -> Result<Snapshot> {
    let finishes: Vec<Finish> = serde_json::from_slice(&fs::read(palette)?)?;
    let mut ops = vec![json!({"op":"rename","name":"Meridian 650 • Heritage"})];
    let mut painted = BTreeSet::new();
    for rule in finishes {
        for selector in &rule.select {
            let names = semantic::select(model, selector)?;
            for source in model.scene.parts.iter().filter(|p| names.contains(&p.name)) {
                if !painted.insert(&source.name) {
                    return Err(format!("Two finishes selected {}", source.name).into());
                }
                let mut part = source.clone();
                let mut material = rule.material.clone();
                if rule.keep_base_color_png {
                    material.base_color_png = part.material.and_then(|m| m.base_color_png);
                }
                part.material = Some(material);
                if let Some(color) = &rule.color {
                    part.color = Some(color.clone());
                }
                ops.push(json!({"op":"put","part":part}));
            }
        }
    }
    Ok(semantic::apply(model, &ops)?)
}

fn main() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let out = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("out/heritage"));
    if args.next().is_some() || out.exists() {
        return Err("Choose a new output directory with -- NEW_DIR".into());
    }
    let base = Path::new("benchmarks/meridian-650");
    let inputs = base.join("heritage");
    eprintln!("Replaying the touring bike edits and applying the Heritage finishes…");
    let model = finish(&scrambler(base)?, &inputs.join("palette.json"))?;
    let session = project::session(&model)?;
    let (bytes, triangles, _) = glb::packed_with_counts(&session.meshes())?;
    let plan = audit::Plan::parse(&fs::read_to_string(
        base.join("scrambler/measurements.json"),
    )?)?;
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(&out)?;
    let glb = out.join("model.glb");
    fs::write(&glb, bytes)?;
    fs::write(out.join("scene.json"), serde_json::to_vec(&model.scene)?)?;
    let report = plan.inspect(&glb)?;
    fs::write(out.join("audit.json"), serde_json::to_vec_pretty(&report)?)?;
    if !report.pass {
        return Err("Measurement failure. Inspect audit.json".into());
    }
    let settings = Settings {
        size: UHD_4K,
        samples: 32,
        bounces: 2,
        rotation: 120.,
        fov: Some(29.),
        hdri: Some(inputs.join("amber-ice.hdr")),
        camera: serde_json::from_slice(&fs::read(inputs.join("camera.json"))?)?,
        ..Default::default()
    };
    eprintln!(
        "{} checks passed. Rendering 3840 × 2160 on the CPU…",
        report.results.len()
    );
    let start = Instant::now();
    let png = out.join("heritage.png");
    fs::write(&png, settings.render(&glb)?.ok_or("Missing PNG")?)?;
    println!(
        "{}",
        json!({"parts":model.scene.parts.len(),"triangles":triangles,
        "checks":report.results.len(),"render_ms":start.elapsed().as_millis(),
        "model":glb,"image":png})
    );
    Ok(())
}
