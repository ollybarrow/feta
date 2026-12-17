use super::{model, run};
use serde_json::json;
use std::fs;

#[test]
fn rejects_unsafe_or_invalid_settings_and_never_publishes_failed_jobs() {
    let tmp = model();
    let d = tmp.path();
    for flags in [
        ["--part", "missing"],
        ["--copies", "0"],
        ["--bed-mm", "19x19x19"],
        ["--scale", "-1"],
        ["--layer-mm", "1"],
        ["--overhang-deg", "-1"],
        ["--supports", "yes"],
        ["--pattern", "grid\npost_process = nope"],
        ["--price-kg", "NaN"],
    ] {
        run(d, &["cube.json", flags[0], flags[1], "-o", "bad"], false);
    }
    for bad in [
        r#"{"copies":1,"copies":2}"#,
        r#"{"post_process":"unexpected"}"#,
    ] {
        fs::write(d.join("profile.json"), bad).unwrap();
        run(
            d,
            &["cube.json", "--profile", "profile.json", "-o", "bad"],
            false,
        );
    }
    let open = json!({"version":1,"name":"test","parts":[{"name":"sheet","shape":{"type":"mesh",
    "positions":[[0,0,0],[0.01,0,0],[0,0,0.01]],"indices":[0,2,1]}}]});
    fs::write(d.join("open.json"), open.to_string()).unwrap();
    let bad = run(d, &["slice", "open.json", "-o", "bad"], false);
    assert_eq!(bad["error"]["code"], "invalid_geometry");
    assert!(!d.join("bad").exists());
    assert_eq!(fs::read_dir(d).unwrap().count(), 3);
}

#[test]
fn saved_profiles_replay_without_crossing_material_or_process_settings() {
    let tmp = model();
    let d = tmp.path();
    let profiles = run(d, &["profiles"], true);
    for (preset, settings) in profiles["presets"].as_object().unwrap() {
        assert_eq!(settings.get("pixels").is_some(), preset == "resin");
        assert_eq!(settings.get("temperature_c").is_none(), preset == "resin");
        fs::write(d.join("profile.json"), settings.to_string()).unwrap();
        let quote = run(
            d,
            &["estimate", "cube.json", "--profile", "profile.json"],
            true,
        );
        assert_eq!(quote["profile"], *settings);
    }
    fs::write(
        d.join("profile.json"),
        profiles["presets"]["strong"].to_string(),
    )
    .unwrap();
    let quote = run(
        d,
        &[
            "estimate",
            "cube.json",
            "--profile",
            "profile.json",
            "--material",
            "petg",
            "--bed-temperature-c",
            "85",
            "--infill",
            "100",
        ],
        true,
    );
    let profile = &quote["profile"];
    assert_eq!(profile["temperature_c"], 235);
    assert_eq!(profile["bed_temperature_c"], 85);
    assert_eq!(profile["walls"], 4);
    assert_eq!(profile["pattern"], "rectilinear");
    run(d, &["estimate", "cube.json", "--pad"], false);
    run(
        d,
        &[
            "estimate",
            "cube.json",
            "--preset",
            "resin",
            "--infill",
            "10",
        ],
        false,
    );
}
