//! Launch a fixed, local slicer on geometry only. Never load project settings,
//! user-provided INI scripts, macros or executable paths from the model.
use super::{bounded, gcode, resin, Settings, LIMIT};
use crate::operations::Fault;
use serde_json::{json, Value};
use std::{
    env, fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub(super) fn config(s: &Settings) -> String {
    let [x, y, z] = s.bed_mm;
    let mut ini=format!("# Feta print settings for review\nbed_shape = 0x0,{x}x0,{x}x{y},0x{y}\nmax_print_height = {z}\n");
    macro_rules! set {
        ($($key:ident : $val:expr),+ $(,)?) => {{
            use std::fmt::Write;
            $(writeln!(ini,concat!(stringify!($key)," = {}"),$val).unwrap();)+
        }};
    }
    let supports = usize::from(s.supports != "none");
    let plate_only = usize::from(s.supports == "bed");
    set!(layer_height:s.layer_mm,post_process:"");
    if s.process == "resin" {
        set!(printer_technology:"SLA",sla_archive_format:"SL1",
            display_width:x,display_height:y,display_pixels_x:s.pixels[0],display_pixels_y:s.pixels[1],
            display_orientation:"landscape",initial_layer_height:s.layer_mm,
            exposure_time:s.exposure_s,initial_exposure_time:s.initial_exposure_s,
            pad_enable:usize::from(s.pad),supports_enable:supports,support_buildplate_only:plate_only);
    } else {
        let speed = s.speed_mm_s;
        let pattern = if s.infill_percent == 100. {
            "rectilinear"
        } else {
            &s.pattern
        };
        set!(printer_technology:"FFF",binary_gcode:0,gcode_flavor:s.firmware,
            filament_type:s.material.to_ascii_uppercase(),filament_diameter:s.filament_mm,
            filament_density:s.density,filament_cost:s.price_kg,nozzle_diameter:s.nozzle_mm,
            first_layer_height:s.layer_mm,first_layer_temperature:s.temperature_c,temperature:s.temperature_c,
            first_layer_bed_temperature:s.bed_temperature_c,bed_temperature:s.bed_temperature_c,
            perimeters:s.walls,top_solid_layers:s.solid_layers,bottom_solid_layers:s.solid_layers,
            fill_density:format!("{}%",s.infill_percent),fill_pattern:pattern,
            perimeter_speed:speed,external_perimeter_speed:speed*0.7,infill_speed:speed,
            solid_infill_speed:speed,top_solid_infill_speed:speed*0.65,first_layer_speed:speed.min(20.),
            retract_length:s.retract_mm,support_material:supports,support_material_buildplate_only:plate_only,
            support_material_threshold:(90.-s.overhang_deg).round().clamp(1.,89.),
            brim_width:s.brim_mm,skirts:s.skirt_loops,skirt_distance:3,raft_layers:s.raft_layers);
    }
    ini
}

fn program() -> PathBuf {
    if let Some(path) = env::var_os("FETA_PRUSA_SLICER") {
        let p = PathBuf::from(path);
        if p.components().count() > 1 && p.is_relative() {
            if let Ok(cwd) = env::current_dir() {
                return cwd.join(p);
            }
        }
        return p;
    }
    if let Some(home) = env::home_dir() {
        let exe = home.join(".local/share/feta/slicer/prusa-slicer");
        if exe.is_file() {
            return exe;
        }
    }
    if cfg!(target_os = "macos") {
        let app = PathBuf::from("/Applications/PrusaSlicer.app/Contents/MacOS/PrusaSlicer");
        if app.is_file() {
            return app;
        }
    }
    if cfg!(windows) {
        "prusa-slicer-console.exe".into()
    } else {
        "prusa-slicer".into()
    }
}

fn invoke(dir: &Path, s: &Settings, name: &str) -> Result<(), Fault> {
    let fdm = s.process == "fdm";
    let log = dir.join("slicer.log");
    let output = fs::File::create(&log)?;
    let mut command = Command::new(program());
    command
        .current_dir(dir)
        .args([
            "--datadir",
            "config",
            "--threads",
            "2",
            "--config-compatibility",
            "disable",
            "--load",
            "settings.ini",
            "--post-process",
            "",
            "--dont-arrange",
            "--center",
        ])
        .arg(format!("{},{}", s.bed_mm[0] / 2., s.bed_mm[1] / 2.));
    if fdm {
        command.args(["--no-binary-gcode", "--export-gcode"]);
    } else {
        command.arg("--export-sla");
    }
    let mut child=command.args(["--output",name,"plate.stl"])
        .stdin(Stdio::null()).stdout(output.try_clone()?).stderr(output)
        .spawn().map_err(|e|format!("cannot start local PrusaSlicer. Set FETA_PRUSA_SLICER to its executable or use print prepare ({e})"))?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            if fs::metadata(&log)?.len() > 4 << 20 {
                return Err("slicer log exceeded 4 MiB".into());
            }
            if status.success() && dir.join(name).is_file() {
                return Ok(());
            }
            let mut file = fs::File::open(&log)?;
            let start = file.metadata()?.len().saturating_sub(2048);
            file.seek(SeekFrom::Start(start))?;
            let mut tail = vec![];
            file.take(2048).read_to_end(&mut tail)?;
            return Err(format!(
                "PrusaSlicer did not produce {name} ({status}): {}",
                String::from_utf8_lossy(&tail).trim()
            )
            .into());
        }
        if start.elapsed() > Duration::from_secs(600)
            || fs::metadata(&log).is_ok_and(|m| m.len() > 4 << 20)
            || fs::metadata(dir.join(name)).is_ok_and(|m| m.len() > LIMIT)
        {
            let _ = child.kill();
            let _ = child.wait();
            return Err("slicing exceeded the 10 minute or output size limit".into());
        }
        std::thread::sleep(Duration::from_millis(60));
    }
}

pub(super) fn slice(destination: &Path, s: &Settings, layers: u64) -> Result<Value, Fault> {
    if layers > 20000
        || (s.process == "resin"
            && layers * u64::from(s.pixels[0]) * u64::from(s.pixels[1]) > 24_000_000_000)
    {
        return Err("too many layers or pixels for one sliced job".into());
    }
    let job = tempfile::tempdir()?;
    let dir = job.path();
    fs::create_dir(dir.join("config"))?;
    for file in ["plate.stl", "settings.ini"] {
        fs::copy(destination.join(file), dir.join(file))?;
    }
    let fdm = s.process == "fdm";
    let file = if fdm { "plate.gcode" } else { "plate.sl1" };
    invoke(dir, s, file)?;
    let data = bounded(&dir.join(file))?;
    let (mut report, preview, html) = if fdm {
        let report = gcode::analyze(&data, s.bed_mm, s.filament_mm, s.density, s.price_kg)?;
        if report["extrusion_moves"] == 0 {
            return Err("slicer produced no material extrusion".into());
        }
        if report["out_of_bed_moves"] != 0 {
            return Err(Fault {
                code: "outside_bed".into(),
                message: "detected out-of-bed extrusion in sliced output".into(),
                report: Some(report),
            });
        }
        (report, "toolpaths.html", gcode::preview(&data, s.bed_mm)?)
    } else {
        let (meta, html) = resin::inspect(&data, s, true)?;
        (
            meta,
            "masks.html",
            html.ok_or("missing resin layer preview")?,
        )
    };
    fs::write(destination.join(file), &data)?;
    fs::write(destination.join(preview), html)?;
    fs::copy(dir.join("slicer.log"), destination.join("slicer.log"))?;
    report["file"] = json!(file);
    report["bytes"] = json!(data.len());
    report["preview"] = json!(preview);
    Ok(report)
}
