use super::near;
use base64::{engine::general_purpose::STANDARD, Engine};
use feta::{operations::run, printing::three_mf, session::Session};
use serde_json::{json, Value};
use std::io::{Cursor, Read};
use zip::ZipArchive;

const TOOL: &str = "print_plates";

// An off-origin prism tilted in all axes. A cardinal build direction will
// neither fit this bed nor put its large face on the plate.
fn setup() -> (Session, Value, Vec<[f64; 3]>) {
    let mut vertices = Vec::new();
    for z in [0., 5.] {
        for (x, y) in [(0., 70.), (40., 70.), (40., 0.), (0., 0.)] {
            vertices.push([
                140. + (12. * x - 4. * y + 3. * z) / 13.,
                -210. + (5. * x + 9.6 * y - 7.2 * z) / 13.,
                10. + 0.6 * y + 0.8 * z,
            ]);
        }
    }
    let indices = vec![
        0, 1, 2, 0, 2, 3, 4, 6, 5, 4, 7, 6, 0, 4, 5, 0, 5, 1, 1, 5, 6, 1, 6, 2, 2, 6, 7, 2, 7, 3,
        3, 7, 4, 3, 4, 0,
    ];
    let mut s = Session::default();
    let scene = json!({"version":1,"unit":"mm","name":"Display","parts":[
        {"name":"Lid","shape":{"type":"mesh","positions":vertices,"indices":indices}},
        {"name":"Cable","shape":{"type":"box","size":[2,5,1]}}]});
    run(&mut s, "load", json!({"scene":scene})).unwrap();
    let args = json!({"ifRevision":1,"parts":["Lid"],"bedMm":[80.1,50.1,6],
        "firstLayer":{"heightMm":0.2,"minAreaMm2":2799,"minMarginMm":19.99}});
    (s, args, vertices)
}

#[test]
fn measured_slice_reorients_and_packs_without_editing_the_scene() {
    let (mut s, args, source) = setup();
    let before = s.scene();
    let hits = run(
        &mut s,
        "discover_tools",
        json!({"query":"first layer","limit":1}),
    )
    .unwrap();
    assert_eq!(hits["ranked"][0], TOOL);
    let schema = run(&mut s, "discover_tools", json!({"name":TOOL})).unwrap();
    assert!(schema["tool"]["inputSchema"]["properties"]["firstLayer"].is_object());
    let mut flat = args.clone();
    flat.as_object_mut().unwrap().remove("firstLayer");
    assert!(run(&mut s, TOOL, flat).is_err());
    let output = run(&mut s, TOOL, args.clone()).unwrap();
    assert_eq!(output["manifest"]["firstLayer"], args["firstLayer"]);
    let plate = &output["manifest"]["plates"][0];
    let p = &plate["placements"][0];
    let layer = &p["first_layer"];
    near(&layer["height_mm"], 0.2);
    assert!((layer["area_mm2"].as_f64().unwrap() - 2800.).abs() < 0.01);
    near(&layer["margin_mm"], 20.);
    for (k, length) in [70., 40., 5.].into_iter().enumerate() {
        near(&p["size_mm"][k], length);
    }
    let bytes = STANDARD
        .decode(output["dataBase64"].as_str().unwrap())
        .unwrap();
    let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut file = vec![];
    archive
        .by_name("plate-01.3mf")
        .unwrap()
        .read_to_end(&mut file)
        .unwrap();
    let actual = three_mf::read(&file).unwrap();
    assert_eq!(actual.len(), 1);
    assert_eq!(actual[0].name, "Lid");
    let rotation: [[f64; 3]; 3] = serde_json::from_value(layer["rotation"].clone()).unwrap();
    for input in source {
        let expected: [f64; 3] = std::array::from_fn(|k| {
            let mapped: f64 = rotation[k].iter().zip(input).map(|(a, b)| a * b).sum();
            mapped + layer["translation_mm"][k].as_f64().unwrap()
        });
        assert!(actual[0].positions.iter().any(|&[x, y, z]| {
            [x, -z, y]
                .iter()
                .zip(expected)
                .all(|(&v, t)| (f64::from(v) * 1000. - t).abs() < 0.0001)
        }));
    }
    assert_eq!(
        run(&mut s, TOOL, args).unwrap()["dataBase64"],
        output["dataBase64"]
    );
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, 1);
}

#[test]
fn impossible_or_invalid_limits_do_not_fall_back_to_unchecked_poses() {
    let (mut s, args, _) = setup();
    let before = s.scene();
    for (key, value) in [
        ("minAreaMm2", json!(2801)),
        ("minMarginMm", json!(20.1)),
        ("minMarginMm", json!(-1)),
        ("heightMm", json!(0)),
        ("axis", json!("x")),
    ] {
        let mut job = args.clone();
        job["firstLayer"][key] = value;
        assert!(run(&mut s, TOOL, job).is_err(), "{key}");
    }
    for v in [json!(null), json!({}), json!([0.2, 1, 1])] {
        let mut job = args.clone();
        job["firstLayer"] = v;
        assert!(run(&mut s, TOOL, job).is_err());
    }
    let mut stale = args.clone();
    stale["ifRevision"] = json!(0);
    assert_eq!(
        run(&mut s, TOOL, stale).unwrap_err().code,
        "revision_conflict"
    );
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, 1);
}

// Only +/-Y fits the short build volume. Both faces have a shallow relief
// so the tile rests on two edges. The slice 0.1 mm above them is two 1 x 20
// strips and the gap between them must not count towards the area.
#[test]
fn edge_supported_tiles_require_enough_material_on_each_placement() {
    let section = [[-10, -2], [0, -1], [10, -2], [10, 2], [0, 1], [-10, 2]];
    let mut points = vec![];
    let mut faces = vec![];
    for z in [0, 20] {
        points.extend(section.map(|[x, y]| [x, y, z]));
    }
    for [i, j, k] in [[0, 1, 4], [0, 4, 5], [1, 2, 3], [1, 3, 4]] {
        faces.extend([k, j, i, i + 6, j + 6, k + 6]);
    }
    for i in 0..6 {
        let j = (i + 1) % 6;
        faces.extend([i, j, i + 6, j, j + 6, i + 6]);
    }
    let tile = json!({"type":"mesh","positions":points,"indices":faces});
    for p in &mut points {
        p[0] += 40;
    }
    let second = json!({"type":"mesh","positions":points,"indices":faces});
    let mut s = Session::default();
    let mut job = json!({"scene":{"version":1,"unit":"mm","name":"Tiles","parts":[
        {"name":"A","shape":tile},{"name":"B","shape":second}]},
        "parts":["A","B"],"bedMm":[60,32,4.1],"maxPlates":1});
    assert!(run(&mut s, TOOL, job.clone()).is_err());
    job["firstLayer"] = json!({"heightMm":0.2,"minAreaMm2":39.99,"minMarginMm":9.99});
    let result = run(&mut s, TOOL, job.clone()).unwrap();
    let placements = result["manifest"]["plates"][0]["placements"]
        .as_array()
        .unwrap();
    assert_eq!(placements.len(), 2);
    for p in placements {
        near(&p["contact_mm2"], 0.);
        assert!((p["first_layer"]["area_mm2"].as_f64().unwrap() - 40.).abs() < 0.001);
        near(&p["first_layer"]["margin_mm"], 10.);
    }
    job["firstLayer"]["minAreaMm2"] = json!(40.01);
    assert!(run(&mut s, TOOL, job).is_err());
}

// A rotated tile needs a support plane spanning the gap. No triangle
// normal points along this plane's normal, and the short bed rules out
// balancing on the ends.
#[test]
fn tilt_to_rest_on_separate_edges() {
    let ring: Vec<_> = [
        [-10., -2.],
        [0., -1.],
        [10., -2.],
        [10., 2.],
        [0., 1.],
        [-10., 2.],
    ]
    .map(|[x, y]| [0.8 * x - 0.6 * y, 0.6 * x + 0.8 * y, 0.])
    .to_vec();
    let other: Vec<_> = ring.iter().map(|p| [p[0], p[1], 20.]).collect();
    let tile = json!({"type":"section_loft","sections":[ring,other]});
    let mut s = Session::default();
    let mut job = json!({"scene":{"version":1,"unit":"mm","name":"Tilting","parts":[
        {"name":"A","shape":tile}]},"parts":["A"],"bedMm":[32,32,4.1],
        "firstLayer":{"heightMm":0.2,"minAreaMm2":39.99,"minMarginMm":9.99}});
    let result = run(&mut s, TOOL, job.clone()).unwrap();
    let p = &result["manifest"]["plates"][0]["placements"][0];
    near(&p["contact_mm2"], 0.);
    near(&p["first_layer"]["margin_mm"], 10.);
    assert!((p["first_layer"]["area_mm2"].as_f64().unwrap() - 40.).abs() < 0.001);
    job["firstLayer"]["minAreaMm2"] = json!(40.01);
    assert!(run(&mut s, TOOL, job).is_err());
}
