use super::near;
use base64::{engine::general_purpose::STANDARD, Engine};
use feta::{model::Mesh, operations::run, printing::three_mf, session::Session};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    io::{Cursor, Read},
};
use zip::ZipArchive;

const TOOL: &str = "print_plates";

fn fixture() -> Session {
    let block = |name: &str, x: i32, size: [i32; 3]| json!({"name":name, "shape":{"type":"box","center":[x,-70,21],"size":size}});
    let scene = json!({"name":"Cabinet","version":1,"unit":"mm","parts":[
        block("Top & lid", -150, [70,88,4]), block("Shelf", 0, [86,6,52]),
        block("Tab", 80, [2,16,36]), block("Wall", 400, [300,300,40]),
        {"name":"Sheet","shape":{"type":"mesh","positions":[[0,0,0],[10,0,0],[0,0,10]],"indices":[0,2,1]}}
    ]});
    let mut session = Session::default();
    run(&mut session, "load", json!({"scene":scene})).unwrap();
    session
}

fn request() -> Value {
    json!({"parts":["Tab","Top & lid","Shelf"],"bedMm":[110,85,120],"ifRevision":1})
}

type Point = [f64; 3];

// The 3MF reader restores Feta's Y-up metres. Measure the delivered
// triangles in printer coordinates, independently of the placement report.
fn measure(mesh: &Mesh) -> (Point, Point) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for &i in &mesh.indices {
        let [x, y, z] = mesh.positions[i as usize];
        for (axis, v) in [x, -z, y].into_iter().enumerate() {
            let mm = f64::from(v) * 1000.;
            lo[axis] = lo[axis].min(mm);
            hi[axis] = hi[axis].max(mm);
        }
    }
    (lo, hi)
}

fn verify_plate(plate: &Value, data: &[u8], names: &mut HashSet<String>) {
    let meshes = three_mf::read(data).unwrap();
    let placements = plate["placements"].as_array().unwrap();
    assert!(!meshes.is_empty());
    assert_eq!(meshes.len(), placements.len());
    let mut occupied: Vec<(Point, Point)> = vec![];
    for mesh in meshes {
        assert!(names.insert(mesh.name.clone()));
        let placement = placements
            .iter()
            .find(|p| p["parts"] == json!([mesh.name]))
            .unwrap();
        let (lo, hi) = measure(&mesh);
        // The lid must turn in-plane. Keeping each broad face flat puts the
        // tab beside the shelf, never upright in the remaining strip by the lid.
        let expected = match mesh.name.as_str() {
            "Top & lid" => [88., 70., 4.],
            "Shelf" => [86., 52., 6.],
            "Tab" => [36., 16., 2.],
            name => panic!("unexpected part {name}"),
        };
        for i in 0..3 {
            near(&placement["bounds_mm"]["min"][i], lo[i]);
            near(&placement["bounds_mm"]["max"][i], hi[i]);
            assert!((hi[i] - lo[i] - expected[i]).abs() < 0.001);
        }
        assert!(lo[0] >= 4.999 && hi[0] <= 105.001 && lo[1] >= 4.999 && hi[1] <= 80.001);
        assert!(lo[2].abs() < 0.001);
        for (start, end) in &occupied {
            assert!((0..2).any(|i| (lo[i] - end[i]).max(start[i] - hi[i]) >= 4.999));
        }
        occupied.push((lo, hi));
    }
}

#[test]
fn export_only_requested_solids_across_flat_full_scale_plates() {
    let mut s = fixture();
    let scene = s.scene();
    let out = run(&mut s, TOOL, request()).unwrap();
    assert_eq!(out["filename"], "plate-set.zip");
    assert_eq!(out["mimeType"], "application/zip");
    assert_eq!(out["revision"], 1);
    let bytes = STANDARD
        .decode(out["dataBase64"].as_str().unwrap())
        .unwrap();
    assert_eq!(out["bytes"], bytes.len());
    let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
    assert_eq!(archive.len(), 3);
    let mut read = |name: &str| {
        let mut data = vec![];
        archive
            .by_name(name)
            .unwrap()
            .read_to_end(&mut data)
            .unwrap();
        data
    };
    let manifest: Value = serde_json::from_slice(&read("manifest.json")).unwrap();
    assert_eq!(manifest, out["manifest"]);
    assert_eq!(manifest["partCount"], 3);
    assert_eq!(manifest["plateCount"], 2);
    assert_eq!(manifest["revision"], 1);
    near(&manifest["marginMm"], 5.);
    near(&manifest["gapMm"], 5.);
    let plates = manifest["plates"].as_array().unwrap();
    assert_eq!(plates.len(), 2);
    let mut names = HashSet::new();
    for (index, plate) in plates.iter().enumerate() {
        let filename = format!("plate-{:02}.3mf", index + 1);
        assert_eq!(plate["file"], filename);
        verify_plate(plate, &read(&filename), &mut names);
    }
    assert_eq!(names.len(), 3);
    let again = run(&mut s, TOOL, request()).unwrap();
    assert_eq!(out["dataBase64"], again["dataBase64"]);
    assert_eq!(s.scene(), scene);
    assert_eq!(s.revision, 1);
}

#[test]
fn never_scale_or_drop_parts_to_meet_a_plate_limit() {
    let mut s = fixture();
    let before = s.scene();
    let mut job = request();
    job["maxPlates"] = json!(2);
    // Two usable plate areas of 100 x 75. Increasing the gap from 5
    // to 8 mm stops the 52 mm shelf and 16 mm tab sharing one plate.
    job["gapMm"] = json!(8);
    assert!(run(&mut s, TOOL, job.clone()).is_err());
    job["maxPlates"] = json!(3);
    let report = run(&mut s, TOOL, job).unwrap();
    assert_eq!(report["manifest"]["plateCount"], 3);
    for (key, value) in [
        ("maxPlates", json!(0)),
        ("maxPlates", json!(1)),
        ("maxPlates", json!(65)),
        ("marginMm", json!(-1)),
        ("gapMm", json!(-1)),
        ("bedMm", json!([50, 40, 30])),
        ("parts", json!([])),
        ("parts", json!(["Shelf", "Shelf"])),
        ("parts", json!(["Shelf", "Missing"])),
        ("parts", json!(["Shelf", "Sheet"])),
        ("scale", json!(0.9)),
        ("copies", json!(2)),
        ("dir", json!("unused")),
    ] {
        let mut args = request();
        args[key] = value;
        assert!(run(&mut s, TOOL, args).is_err(), "{key}");
    }
    let mut stale = request();
    stale["ifRevision"] = json!(0);
    assert_eq!(
        run(&mut s, TOOL, stale).unwrap_err().code,
        "revision_conflict"
    );
    assert_eq!(s.revision, 1);
    assert_eq!(s.scene(), before);
}

#[test]
fn standalone_job_preserves_the_live_design_and_reports_thin_walls() {
    let mut session = fixture();
    let before = session.scene();
    let args = json!({
        "ifRevision": 1, "parts": ["Film"], "bedMm": [100,110,50],
        "scene": {"version":1, "name":"Fascia", "unit":"mm", "parts":[
            {"name":"Film","shape":{"type":"box","size":[20,30,0.4]}}
        ]}
    });
    let out = run(&mut session, TOOL, args).unwrap();
    assert_eq!(out["revision"], 1);
    assert_eq!(out["manifest"]["revision"], Value::Null);
    let tray = &out["manifest"]["plates"][0];
    assert_eq!(tray["checks"]["pass"], false);
    let part = &tray["checks"]["parts"][0];
    assert_eq!(part["name"], "Film");
    assert_eq!(part["issues"], json!(["thin_wall"]));
    near(&part["min_wall_mm"], 0.4);
    near(&tray["placements"][0]["size_mm"][2], 0.4);
    assert_eq!(session.scene(), before);
    assert_eq!(session.revision, 1);
}
