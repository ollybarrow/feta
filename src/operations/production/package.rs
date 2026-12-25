use super::{
    screen::{Process, Rules},
    Fault, Session,
};
use crate::{
    drawing,
    exchange::Format,
    glb,
    model::valid_name,
    operations::{spatial, write_new},
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    io::{Cursor, Write},
    path::Path,
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

pub(super) struct Bundle {
    zip: ZipWriter<Cursor<Vec<u8>>>,
    files: Vec<Value>,
    total: usize,
}

impl Bundle {
    pub(super) fn new() -> Self {
        Self {
            zip: ZipWriter::new(Cursor::new(Vec::new())),
            files: Vec::new(),
            total: 0,
        }
    }
    pub(super) fn finish(self) -> Result<Vec<u8>, Fault> {
        Ok(self.zip.finish().map_err(|e| e.to_string())?.into_inner())
    }

    pub(super) fn add(&mut self, name: &str, data: &[u8]) -> Result<(), Fault> {
        self.total += data.len();
        if self.total > 64 << 20 {
            return Err(
                "production package exceeds 64 MiB before compression. Split the assembly".into(),
            );
        }
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        self.zip
            .start_file(name, options)
            .map_err(|e| e.to_string())?;
        self.zip.write_all(data)?;
        self.files.push(json!({"filename":name,"bytes":data.len()}));
        Ok(())
    }
}

// Quoting a field alone does not stop spreadsheet formula interpretation.
fn csv_label(text: &str) -> String {
    let guard = if text.starts_with(['=', '+', '-', '@']) {
        "'"
    } else {
        ""
    };
    format!("\"{guard}{}\"", text.replace('"', "\"\""))
}

fn bill(input: &Session, args: &Value) -> Result<(Value, String), Fault> {
    let material = args["material"].as_str().unwrap_or("Unspecified");
    if !valid_name(material) {
        return Err("invalid material label".into());
    }
    let qty = args["quantity"].as_u64().unwrap_or(1);
    let density = args["densityGcm3"].as_f64();
    let price = args["pricePerKg"].as_f64();
    if density.is_none() && price.is_some() {
        return Err("material pricePerKg requires densityGcm3".into());
    }
    let mut items = Vec::new();
    let mut csv=String::from("item,part,quantity,stock,x_mm,y_mm,z_mm,volume_each_mm3,mass_each_g,material_cost_total\r\n");
    let mut total_mass = Some(0.);
    for (i, m) in input.meshes().into_iter().enumerate() {
        let info = spatial::inspect(m);
        let size = serde_json::from_value::<[f64; 3]>(info["size"].clone())?.map(|v| v * 1000.);
        let volume = info["volumeM3"].as_f64().map(|v| v * 1e9);
        let mass = volume.zip(density).map(|(v, d)| v * d / 1000.);
        let cost = mass.zip(price).map(|(m, p)| m * p * qty as f64 / 1000.);
        total_mass = total_mass.zip(mass).map(|(sum, m)| sum + m * qty as f64);
        let id = i + 1;
        items.push(
            json!({"item":id,"part":m.name,"quantity":qty,"stock":material,"sizeMm":size,
            "volumeEachMm3":volume,"massEachG":mass,"materialCostTotal":cost}),
        );
        let [x, y, z] = size;
        let cell = |x: Option<f64>| x.map(|v| format!("{v:.6}")).unwrap_or_default();
        csv.push_str(&format!(
            "{id},{},{qty},{},{x:.6},{y:.6},{z:.6},{},{},{}\r\n",
            csv_label(&m.name),
            csv_label(material),
            cell(volume),
            cell(mass),
            cell(cost)
        ));
    }
    let total_cost = total_mass.zip(price).map(|(m, p)| m * p / 1000.);
    Ok((
        json!({"items":items,"assemblies":qty,"densityGcm3":density,"pricePerKg":price,
        "totalMassG":total_mass,"totalMaterialCost":total_cost,
        "basis":"Net part volume. No stock waste, tooling, labour or overhead. Missing data or unverified solids leave totals unknown."}),
        csv,
    ))
}

pub(super) fn build(input: &Session, rules: &Rules, args: &Value) -> Result<Value, Fault> {
    let path = args["path"].as_str().map(Path::new);
    if let Some(dest) = path {
        if !dest
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
        {
            return Err("path must name a new .zip file".into());
        }
        if dest.try_exists()? {
            return Err("choose a new production ZIP path".into());
        }
    }
    let meshes = input.meshes();
    if meshes.iter().map(|m| m.indices.len() / 3).sum::<usize>() > 100_000 {
        return Err("package supports 100000 triangles. Split the scene or simplify curves".into());
    }
    let report = rules.report(input)?;
    let (bom, csv) = bill(input, args)?;
    let status = if report["pass"] == true {
        "screen_passed"
    } else {
        "needs_review"
    };
    let mut archive = Bundle::new();
    archive.add("scene.json", &serde_json::to_vec(&input.scene())?)?;
    archive.add("model.glb", &glb::packed(&meshes)?)?;
    archive.add("bom.csv", csv.as_bytes())?;
    archive.add("bom.json", &serde_json::to_vec_pretty(&bom)?)?;
    archive.add("checks.json", &serde_json::to_vec_pretty(&report)?)?;
    archive.add(
        "assembly.svg",
        &drawing::encode(&meshes, "svg", "sheet", None)?,
    )?;
    archive.add(
        "assembly.pdf",
        &drawing::encode(&meshes, "pdf", "sheet", None)?,
    )?;
    for (i, m) in meshes.iter().enumerate() {
        // Numbered file names are linked to BOM rows. User part labels never
        // become archive paths, including labels containing slashes.
        let file = format!("parts/{:03}", i + 1);
        archive.add(
            &format!("{file}.svg"),
            &drawing::encode(&[m], "svg", "sheet", None)?,
        )?;
        if rules.process.flat() {
            archive.add(
                &format!("{file}.dxf"),
                &drawing::encode(&[m], "dxf", "top", None)?,
            )?;
        }
    }
    if rules.process == Process::Fdm {
        archive.add("model.3mf", &Format::ThreeMf.encode(&meshes)?)?;
    } else {
        archive.add("faceted.step", &Format::Step.encode(&meshes)?)?;
    }
    let mut result = json!({"process":args["process"].as_str().unwrap_or("fdm"),"pass":report["pass"],"status":status,
        "bom":bom,"reports":report,"files":archive.files,
        "review":"Engineer review required. Dimensions in mm. Scene and GLB in metres. DXFs are top projections without kerf offsets. Check fit, tolerances, materials and machine limits."});
    archive.add("manifest.json", &serde_json::to_vec_pretty(&result)?)?;
    result["files"] = Value::Array(std::mem::take(&mut archive.files));
    let bytes = archive.finish()?;
    result["bytes"] = json!(bytes.len());
    result["mimeType"] = json!("application/zip");
    result["filename"] = json!("production.zip");
    if let Some(dest) = path {
        write_new(dest, &bytes, |path| {
            let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
            zip::ZipArchive::new(file)
                .map(|_| ())
                .map_err(|e| e.to_string())
        })?;
        result["filename"] = json!(dest.file_name().and_then(|s| s.to_str()));
        result["path"] = json!(dest);
    } else {
        if bytes.len() > 6 << 20 {
            return Err("inline ZIP exceeds 6 MiB. Supply path for a new ZIP file".into());
        }
        result["dataBase64"] = Value::String(STANDARD.encode(bytes));
    }
    Ok(result)
}
