use base64::{engine::general_purpose::STANDARD, Engine};
use feta::{operations::run, session::Session};
use serde_json::{json, Value};
use std::{
    f64::consts::PI,
    fs,
    io::{Cursor, Read},
};
use zip::ZipArchive;

const EDIT: &str = "optimise_for_manufacturing";
const PACK: &str = "prepare_production";

fn example(op: &str) -> Value {
    run(
        &mut Session::default(),
        "discover_tools",
        json!({"name":op}),
    )
    .unwrap()["tool"]["inputSchema"]["examples"][0]
        .take()
}
fn call(op: &str, overrides: Value) -> Value {
    let mut args = example(op);
    for (k, v) in overrides.as_object().unwrap() {
        args[k] = v.clone();
    }
    let out = run(&mut Session::default(), op, args).unwrap_or_else(|e| panic!("{op}: {e:?}"));
    assert_eq!(out["revision"], 0);
    out
}
fn near(v: &Value, x: f64) {
    assert!(
        (v.as_f64().unwrap() - x).abs() < 1e-6 * x.abs().max(1.),
        "{v} vs {x}"
    );
}

#[test]
fn pocket_geometry_depth_and_machine_limits() {
    let op = "cnc_milling";
    let ok = call(op, json!({"maxRpm":3000,"stepDownMm":3}));
    assert_eq!(ok["pass"], true);
    assert_eq!(ok["spindleLimited"], true);
    near(&ok["feedMmMin"], 360.);
    near(&ok["depthPasses"], 3.);
    near(&ok["averageStepDownMm"], 8. / 3.);
    let removed = (2400. - (4. - PI) * 36.) * 8.;
    near(&ok["removedMm3"], removed);
    near(&ok["idealMinutes"], removed / (8. / 3. * 4. * 360.));
    let bad = call(
        op,
        json!({"cornerRadiusMm":1,"fluteLengthMm":6,"maxFeedMmMin":350}),
    );
    assert_eq!(bad["pass"], false);
    assert_eq!(
        bad["issues"],
        json!([
            "internal_radius_too_small",
            "insufficient_flute_length",
            "feed_limit"
        ])
    );
}

#[test]
fn bend_development_preserves_signed_stations_and_reloads() {
    let op = "sheet_metal_bend";
    let result = call(op, json!({"bendsDeg":[90,-90]}));
    let allowance = PI * 3.8 / 2.;
    near(&result["blankLengthMm"], 100. + 2. * allowance);
    near(&result["bends"][0]["centerMm"], 15. + allowance / 2.);
    near(&result["bends"][1]["degrees"], -90.);
    let mut session = Session::default();
    run(&mut session, "load", json!({"scene":result["scene"]})).unwrap();
    let report = run(
        &mut session,
        EDIT,
        json!({"process":"sheet_metal","stockThicknessMm":2}),
    )
    .unwrap();
    assert_eq!(report["pass"], true);
    assert_eq!(report["changes"], json!([]));
    let bad = call(op, json!({"flangesMm":[5,8,12]}));
    assert_eq!(bad["pass"], false);
    assert_eq!(bad["shortFlanges"], json!([2]));
    assert!(bad.get("scene").is_none());
}

#[test]
fn laser_compensates_inner_and_outer_edges_and_checks_the_entire_batch() {
    let op = "laser_cut_plan";
    let layout = call(op, json!({}));
    assert_eq!(layout["pass"], true);
    assert_eq!(layout["rotationDeg"], 90);
    assert_eq!(layout["capacity"], 14);
    assert_eq!(layout["originsMm"][1], json!([43., 2.]));
    let local = &layout["localPath"];
    assert_eq!(local["circleXYRadiusMm"][0], json!([20., 10., 2.4]));
    assert_eq!(local["outerMinMm"], json!([-0.1, -0.1]));
    let path = 6. * (2. * (80.2 + 40.2) + 2. * 4.8 * PI);
    near(&layout["seconds"], path / 25. + 18. * 0.4);
    let over = call(op, json!({"copies":15}));
    assert_eq!(over["unplaced"], 1);
    for bad in [
        json!({"marginMm":0.1}),
        json!({"gapMm":0.3}),
        json!({"holesMm":[[2,5,4]]}),
        json!({"holesMm":[[20,20,2],[21,20,2]]}),
        json!({"holesMm":[[20,20,0.2]]}),
    ] {
        let out = call(op, bad);
        assert_eq!(out["pass"], false);
        assert!(out.get("localPath").is_none());
    }
}

#[test]
fn injection_accounts_for_projected_area_shrink_and_pressure() {
    let op = "injection_moulding";
    let out = call(op, json!({}));
    assert_eq!(out["pass"], true);
    near(&out["cavitySizeMm"][0], 80. / 0.985);
    near(
        &out["requiredClampKN"],
        (2. * 4000. / (0.985 * 0.985) + 250.) * 35. * 1.15 / 1000.,
    );
    near(&out["flowRatio"], 45.);
    let bad = call(
        op,
        json!({"availableClampKN":100,"draftDeg":0.8,"maxFlowRatio":40}),
    );
    assert_eq!(bad["pass"], false);
    assert_eq!(
        bad["issues"],
        json!(["flow_ratio", "draft", "clamp_capacity"])
    );
}

#[test]
fn optimisation_respects_datums_locks_and_the_original_session() {
    let mut s = Session::default();
    let scene = example(EDIT)["scene"].take();
    run(&mut s, "load", json!({"scene":scene})).unwrap();
    let out = run(
        &mut s,
        EDIT,
        json!({"process":"injection_moulding","ifRevision":1}),
    )
    .unwrap();
    assert_eq!(s.revision, 1);
    assert_eq!(out["before"]["pass"], false);
    assert_eq!(out["pass"], true);
    assert_eq!(out["scene"]["parts"][0]["shape"]["type"], "section_loft");
    let source = serde_json::to_value(s.scene()).unwrap();
    assert_eq!(source["parts"][0]["shape"]["type"], "box");
    let edited = run(&mut s, EDIT, json!({"minWallMm":3.})).unwrap();
    assert_eq!(edited["pass"], true);
    near(&edited["scene"]["parts"][0]["shape"]["center"][1], 0.0005);
    assert_eq!(serde_json::to_value(s.scene()).unwrap(), source);
    for block in [
        json!({"lockedParts":["plate"]}),
        json!({"maxChangeMm":0.3}),
        json!({"maxBlankMm":[100,2.2,100]}),
    ] {
        let out = call(EDIT, block);
        assert_eq!(out["pass"], false);
        assert_eq!(out["changes"], json!([]));
        assert_eq!(out["scene"], source);
        assert!(!out["blocked"].as_array().unwrap().is_empty());
    }
    let err = run(&mut s, EDIT, json!({"ifRevision":0})).unwrap_err();
    assert_eq!(err.code, "revision_conflict");
}

#[test]
fn optimisation_declines_a_gauge_that_enters_another_part() {
    let mut args = example(EDIT);
    args["scene"]["parts"].as_array_mut().unwrap().push(json!({
        "name":"cap","shape":{"type":"box","center":[0,0.0023,0],"size":[0.04,0.002,0.03]}
    }));
    args["lockedParts"] = json!(["cap"]);
    let result = run(&mut Session::default(), EDIT, args).unwrap();
    assert_eq!(result["pass"], false);
    assert_eq!(result["changes"], json!([]));
    assert_eq!(result["blocked"][0]["reason"], "overlapping_bounds");
}

#[test]
fn package_has_dimensioned_views_safe_names_and_net_material_cost() {
    let mut args = example(PACK);
    args["scene"]["parts"][0]["name"] = json!("=x, \"a\"/../../../escape");
    let out = run(&mut Session::default(), PACK, args).unwrap();
    assert_eq!(out["pass"], true);
    near(&out["bom"]["totalMassG"], 69.12);
    near(&out["bom"]["totalMaterialCost"], 0.27648);
    let bytes = STANDARD
        .decode(out["dataBase64"].as_str().unwrap())
        .unwrap();
    assert_eq!(out["bytes"], bytes.len());
    let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
    assert!(zip
        .file_names()
        .map(Result::unwrap)
        .all(|name| !name.contains("..") && !name.contains("escape")));
    let mut read = |name: &str| {
        let mut data = Vec::new();
        zip.by_name(name).unwrap().read_to_end(&mut data).unwrap();
        data
    };
    assert!(read("assembly.pdf").starts_with(b"%PDF"));
    assert!(read("assembly.svg").starts_with(b"<svg"));
    assert!(read("parts/001.svg").starts_with(b"<svg"));
    assert!(read("model.glb").starts_with(b"glTF"));
    assert!(read("faceted.step").starts_with(b"ISO-10303-21;"));
    assert!(String::from_utf8(read("parts/001.dxf"))
        .unwrap()
        .contains("ENTITIES"));
    assert!(String::from_utf8(read("bom.csv"))
        .unwrap()
        .contains("\"'=x, \"\"a\"\"/"));
    let manifest: Value = serde_json::from_slice(&read("manifest.json")).unwrap();
    assert_eq!(manifest["reports"], out["reports"]);
    assert_eq!(manifest["bom"], out["bom"]);
    let mut loaded = Session::default();
    loaded
        .load(serde_json::from_slice(&read("scene.json")).unwrap())
        .unwrap();
}

#[test]
fn package_reports_failures_and_never_overwrites_files() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("plate.zip");
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":example(PACK)["scene"]})).unwrap();
    let args = json!({"path":file,"minWallMm":3.,"ifRevision":1});
    let out = run(&mut s, PACK, args.clone()).unwrap();
    assert_eq!(out["status"], "needs_review");
    assert_eq!(out["pass"], false);
    assert!(out.get("dataBase64").is_none());
    let mut zip = ZipArchive::new(fs::File::open(&file).unwrap()).unwrap();
    let mut signature = [0; 2];
    zip.by_name("model.3mf")
        .unwrap()
        .read_exact(&mut signature)
        .unwrap();
    assert_eq!(&signature, b"PK");
    drop(zip);
    let before = fs::read(&file).unwrap();
    assert!(run(&mut s, PACK, args).is_err());
    assert_eq!(before, fs::read(&file).unwrap());
    let invalid = dir.path().join("no.zip");
    assert!(run(&mut s, PACK, json!({"path":invalid,"pricePerKg":1})).is_err());
    assert!(run(&mut s, PACK, json!({"path":invalid,"ifRevision":0})).is_err());
    assert!(!invalid.exists());
    assert_eq!(s.revision, 1);
}

#[test]
fn malformed_values_and_conflicting_settings_are_rejected() {
    for (op, key, bad) in [
        ("cnc_milling", "stepDownMm", json!(0.)),
        ("injection_moulding", "partSizeMm", json!([1, 2])),
        ("injection_moulding", "partProjectedAreaMm2", json!(5000)),
        ("laser_cut_plan", "holesMm", json!([[4, 5, "6"]])),
        ("sheet_metal_bend", "bendsDeg", json!([0, 90])),
        ("sheet_metal_bend", "bendsDeg", json!([90])),
        (PACK, "material", json!("=bad\nrow")),
        (PACK, "quantity", json!(0)),
        (EDIT, "overhangDeg", json!(50)),
        (EDIT, "lockedParts", json!(["unknown"])),
        (EDIT, "minWallMm", json!(5.)),
        (EDIT, "maxBlankMm", json!([1, 2, []])),
    ] {
        let mut input = example(op);
        input[key] = bad;
        assert!(
            run(&mut Session::default(), op, input).is_err(),
            "{op}: {key}"
        );
    }
}
