use base64::{engine::general_purpose::STANDARD, Engine};
use feta::{operations::run, session::Session};
use serde_json::json;
use std::io::{Cursor, Write};

#[test]
fn manufacture_repairs_only_the_returned_copy_and_rechecks_it() {
    let mut s = Session::default();
    let part = json!({"name":"tetra","shape":{"type":"mesh",
        "positions":[[0,0,0],[1,0,0],[0,1,0],[0,0,1],[0,0,0]],
        "indices":[0,1,2,4,1,3,2,0,3,1,2,4]}});
    run(&mut s, "put", json!({"part":part})).unwrap();
    let original = json!(s.scene());
    let initial = run(&mut s, "manufacture", json!({})).unwrap();
    assert_eq!(initial["wall_mm"], 0.8);
    assert_eq!(initial["overhang_deg"], 45.);
    assert_eq!(initial["pass"], false);
    assert!(initial.get("scene").is_none());

    let result = run(
        &mut s,
        "manufacture",
        json!({
            "ifRevision":1,"repair":true,"overhangDeg":90,"wallMm":1.2
        }),
    )
    .unwrap();
    assert_eq!(result["revision"], 1);
    assert_eq!(result["before"]["pass"], false);
    assert_eq!(result["pass"], true);
    assert_eq!(result["wall_mm"], 1.2);
    let changes = &result["repair"]["changes"][0]["edits"];
    assert_eq!(changes["removed_duplicate_faces"], 1);
    assert_eq!(changes["filled_loops"], 1);
    assert_eq!(json!(s.scene()), original);
    assert_eq!(s.revision, 1);
    run(
        &mut s,
        "load",
        json!({"scene":result["scene"],"ifRevision":1}),
    )
    .unwrap();
    let verified = run(
        &mut s,
        "manufacture",
        json!({"overhangDeg":90,"wallMm":1.2}),
    )
    .unwrap();
    assert_eq!(verified["parts"], result["parts"]);
    assert_eq!(verified["revision"], 2);
}

#[test]
fn component_catalog_uses_the_native_tables_and_can_filter_by_name() {
    let mut s = Session::default();
    for (kind, expected) in [
        ("wiring", feta::wiring::catalog()),
        ("electronics", feta::electronics::catalog()),
        ("print", feta::printing::profiles()),
    ] {
        let mut value = run(&mut s, "component_catalog", json!({"kind":kind})).unwrap();
        assert_eq!(
            value.as_object_mut().unwrap().remove("revision"),
            Some(json!(0))
        );
        assert_eq!(value, expected);
    }
    for (kind, query, key, name) in [
        ("electronics", "dip", "footprints", "footprint"),
        ("wiring", "Socket", "connectors", "kind"),
        ("print", "PETG", "materials", "material"),
    ] {
        let result = run(
            &mut s,
            "component_catalog",
            json!({"kind":kind,"query":query}),
        )
        .unwrap();
        let entries = result[key].as_array().unwrap();
        assert_eq!(entries.len(), 1);
        assert!(entries[0][name]
            .as_str()
            .unwrap()
            .to_lowercase()
            .contains(&query.to_lowercase()));
    }
    let preset = run(
        &mut s,
        "component_catalog",
        json!({"kind":"print","query":"STRONG"}),
    )
    .unwrap();
    assert_eq!(preset["presets"]["strong"]["walls"], 4);
    assert!(preset["materials"].as_array().unwrap().is_empty());
}

#[test]
fn imports_kicad_board_text_and_passes_the_result_to_electronics() {
    let mut s = Session::default();
    let text = r#"(kicad_pcb (general (thickness 1.6))
        (gr_rect (start 20 15) (end 60 45) (layer "Edge.Cuts"))
        (footprint "Test:J" (layer "F.Cu") (at 30 25)
         (property "Reference" "J1") (pad "1" smd rect (at 0 0) (size 1 2) (layers "F.Cu"))))"#;
    let result = run(&mut s, "import_kicad", json!({"text":text})).unwrap();
    let plan = &result["plan"];
    assert_eq!(plan["size_mm"], json!([40., 30.]));
    assert_eq!(plan["components"][0]["reference"], "J1");
    let board = run(&mut s, "electronics", json!({"plan":plan})).unwrap();
    assert!(!board["scene"]["parts"].as_array().unwrap().is_empty());
    assert_eq!(s.revision, 0);
}

fn sl1() -> Vec<u8> {
    let mut mask = vec![];
    let mut png = png::Encoder::new(&mut mask, 2, 2);
    png.set_color(png::ColorType::Grayscale);
    png.write_header()
        .unwrap()
        .write_image_data(&[127; 4])
        .unwrap();
    let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file("config.ini", opts).unwrap();
    zip.write_all(
        b"layerHeight = 0.05\nusedMaterial = 10\nprintTime = 90\nexpTime = 3\nexpTimeFirst = 24\n",
    )
    .unwrap();
    zip.start_file("part00000.png", opts).unwrap();
    zip.write_all(&mask).unwrap();
    zip.finish().unwrap().into_inner()
}

#[test]
fn print_inspection_reads_both_file_formats_with_profile_overrides() {
    let mut s = Session::default();
    let data =
        STANDARD.encode("G21\nG90\nM82\nG1 X1 Y2 Z0.2 F900\nG1 X15 E1\nG1 Z0.4\nG1 X120 E2\n");
    let result = run(
        &mut s,
        "inspect_print",
        json!({"format":"gcode","dataBase64":data,
        "settings":{"bed_mm":[100,100,100]}}),
    )
    .unwrap();
    assert_eq!(result["layers"], 2);
    assert_eq!(result["in_bed"], false);
    assert_eq!(result["out_of_bed_moves"], 1);
    assert!(result.get("preview").is_none());
    let mask = STANDARD.encode(sl1());
    let resin = run(
        &mut s,
        "inspect_print",
        json!({"format":"sl1","dataBase64":mask,
        "settings":{"density":1.25}}),
    )
    .unwrap();
    assert_eq!(resin["layers"], 1);
    assert_eq!(resin["pixels"], json!([2, 2]));
    assert_eq!(resin["mass_g"], 12.5);
    assert_eq!(s.revision, 0);
}

#[test]
fn rejects_malformed_inputs_and_stale_revisions() {
    let mut s = Session::default();
    run(
        &mut s,
        "put",
        json!({"part":{"name":"A","shape":{"type":"box","size":[1,1,1]}}}),
    )
    .unwrap();
    for (op, args) in [
        ("manufacture", json!({"wallMm":0})),
        ("manufacture", json!({"overhangDeg":91})),
        ("manufacture", json!({"repair":"path"})),
        ("component_catalog", json!({"kind":"unknown"})),
        ("component_catalog", json!({"kind":"print","query":5})),
        ("import_kicad", json!({"text":"test.kicad_pcb"})),
        ("inspect_print", json!({"format":"gcode","dataBase64":"??"})),
        (
            "inspect_print",
            json!({"format":"../board","dataBase64":"YQ=="}),
        ),
        ("inspect_print", json!({"format":"sl1","dataBase64":"YQ=="})),
        (
            "inspect_print",
            json!({"format":"gcode","dataBase64":"YQ==","settings":{"preset":"resin"}}),
        ),
    ] {
        assert!(run(&mut s, op, args.clone()).is_err(), "{op} {args}");
    }
    let stale = run(&mut s, "manufacture", json!({"ifRevision":0})).unwrap_err();
    assert_eq!(stale.code, "revision_conflict");
    assert_eq!(s.revision, 1);
}
