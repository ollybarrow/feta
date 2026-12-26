use super::{edit, json, part, run, Session, Value};
use feta::model::Mesh;

const TOOL: &str = "scene_split_panel";

fn request() -> Value {
    json!({"parts":["Back"],"bedMm":[180,130,60],"marginMm":5,
        "keyDepthMm":8,"clearanceMm":0.25,"minWebMm":3})
}

fn close(x: f64, expected: f64) {
    assert!((x - expected).abs() < 0.02, "{x} vs {expected}");
}

fn range(m: &Mesh, axis: usize) -> [f64; 2] {
    let xs = m
        .indices
        .iter()
        .map(|&i| f64::from(m.positions[i as usize][axis]) * 1000.);
    [
        xs.clone().fold(f64::INFINITY, f64::min),
        xs.fold(f64::NEG_INFINITY, f64::max),
    ]
}

#[test]
fn boxes_fit_flat_with_two_flared_keys_in_the_reopened_glb() {
    for (k, axis) in ["x", "y", "z"].iter().enumerate() {
        let mut size = [300, 82, 3];
        size.rotate_right(k);
        let mut args = request();
        args["scene"] = json!({"version":1,"unit":"mm","name":"Rail","parts":[
            {"name":"Back","shape":{"type":"box","size":size,"center":[24,24,24]}}
        ]});
        let result = edit(TOOL, args);
        let report = &result["split"];
        assert_eq!(report["axis"], *axis);
        assert_eq!(report["sections"], json!(["Back", "Back 2"]));
        let seam = &report["seams"][0];
        let root = seam["positionMm"].as_f64().unwrap();
        for field in ["nativeGapMm", "packedGapMm"] {
            assert!((0.25..=0.30).contains(&seam[field].as_f64().unwrap()));
        }

        let mut s = Session::default();
        run(&mut s, "load", json!({"scene":result["scene"]})).unwrap();
        let bytes = feta::glb::packed(&s.meshes()).unwrap();
        let parts = feta::inspect::import::glb(&bytes).unwrap().meshes;
        let cross = (k + 1) % 3;
        assert_eq!(parts.len(), 2);
        for m in &parts {
            let [lo, hi] = range(m, k);
            assert!(hi - lo <= 170.01);
            let [a, b] = range(m, cross);
            close(b - a, 82.);
            let [a, b] = range(m, (k + 2) % 3);
            close(b - a, 3.);
            if m.name == "Back 2" {
                close(lo, root + 0.265);
                close(hi, 174.);
                continue;
            }
            close(lo, -126.);
            close(hi, root + 8.);
            // A butt joint or a straight tongue would also pass the bounds check.
            for center in [3.5, 44.5] {
                for sign in [-1., 1.] {
                    for (x, radius) in [(root, 5.2), (root + 8., 8.)] {
                        assert!(m.indices.iter().any(|&i| {
                            let p = m.positions[i as usize].map(|c| f64::from(c) * 1000.);
                            (p[k] - x).abs() < 0.02
                                && (p[cross] - center - sign * radius).abs() < 0.02
                        }));
                    }
                }
            }
        }
    }
}

fn assembly() -> Value {
    // The sketch and its origin are both offset. Equal thirds would cut two bores.
    let holes =
        [-190, -73, 0, 73, 190].map(|x| json!({"type":"circle","center":[x+11,-7],"radius":5}));
    json!({"version":1,"unit":"mm","name":"Display","parts":[
        {"name":"Back","color":"#32875A","shape":{"type":"profile_extrusion",
            "origin":[23,21,-32],"plane":"xz","distance":-3,"tolerance":0.01,
            "profile":{"type":"rectangle","center":[11,-7],"size":[440,82],"radius":8},
            "holes":holes}},
        {"name":"Screen","shape":{"type":"box","center":[34,10,-39],"size":[420,5,60]}}
    ]})
}

#[test]
fn preserve_bore_walls_and_rounded_ends_through_a_guarded_split() {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":assembly()})).unwrap();
    let original = s.scene();
    let proposal = run(&mut s, TOOL, request()).unwrap();
    assert_eq!(s.scene(), original);
    let names = ["Back", "Back 2", "Back 3"];
    assert_eq!(proposal["split"]["sections"], json!(names));
    let seams: Vec<_> = proposal["split"]["seams"]
        .as_array()
        .unwrap()
        .iter()
        .map(|seam| seam["positionMm"].as_f64().unwrap())
        .collect();
    assert_eq!(seams.len(), 2);

    let recipe =
        json!({"steps":[{"op":TOOL,"args":request(),"saveAs":"tiles"}],"lockParts":["Back"]});
    let mut job = json!({"ifRevision":1,"steps":[{"op":"model_recipe","args":recipe}]});
    let locked = run(&mut s, "transaction", job.clone()).unwrap_err();
    assert!(locked.message.contains("locked part"));
    assert_eq!(s.scene(), original);
    job["steps"][0]["args"]["lockParts"] = json!(["Screen"]);
    job["dryRun"] = json!(true);
    let preview = run(&mut s, "transaction", job.clone()).unwrap();
    assert_eq!(preview["committed"], false);
    assert_eq!(s.scene(), original);
    job["dryRun"] = json!(false);
    let result = run(&mut s, "transaction", job.clone()).unwrap();
    assert_eq!(result["committed"], true);
    assert_eq!(result["recipes"], preview["recipes"]);
    assert_eq!(result["recipes"][0]["steps"][0]["split"], proposal["split"]);
    assert_eq!(result["recipes"][0]["selections"]["tiles"], json!(names));
    assert!(s.scene().parts.contains(&original.parts[1]));
    let mut probes = [vec![], vec![], vec![]];
    for x in [-156., -39., 34., 107., 224.] {
        for &base in &seams {
            // Radius 5 plus 3 mm web must clear the entire 8 mm key and its recess.
            assert!(x + 8. <= base + 0.01 || x - 8. >= base + 8.25);
        }
        let owner = seams.partition_point(|&base| base < x);
        probes[owner].extend([[x - 5., 19.5, -39.], [x + 5., 19.5, -39.]]);
    }
    for (i, name) in names.iter().enumerate() {
        let p = part(&proposal, name);
        assert_eq!(p["color"], "#32875A");
        assert_eq!(p["shape"]["type"], "profile_extrusion");
        let count = p["shape"]["holes"].as_array().map_or(0, Vec::len);
        assert_eq!(count * 2, probes[i].len());
        if i != 1 {
            let sign = if i == 0 { -1. } else { 1. };
            let d = 8. / 2f64.sqrt();
            probes[i].push([34. + sign * (212. + d), 19.5, -6. + d]);
        }
        let check = json!({"name":name,"unit":"mm","points":probes[i],"tolerance":0.04});
        let measured = run(&mut s, "measure_surface_error", check).unwrap();
        assert_eq!(measured["pass"], true, "{measured}");
    }
    let stale = run(&mut s, "transaction", job).unwrap_err();
    assert_eq!(stale.code, "revision_conflict");
    run(&mut s, "undo", json!({"ifRevision":2})).unwrap();
    assert_eq!(s.scene(), original);
}

#[test]
fn reject_impossible_beds_blocked_seams_and_name_collisions() {
    let mut s = Session::default();
    let mut args = request();
    args["scene"] = assembly();
    for (key, value) in [
        ("parts", json!(["Back", "Screen"])),
        ("bedMm", json!([180, 130, 2])),
        ("bedMm", json!([70, 70, 60])),
        ("marginMm", json!(-1)),
        ("clearanceMm", json!(-1)),
        ("keyDepthMm", json!(0)),
        ("minWebMm", json!(-1)),
    ] {
        let mut bad = args.clone();
        bad[key] = value;
        assert!(run(&mut s, TOOL, bad).is_err(), "{key}");
    }
    let mut blocked = args.clone();
    blocked["scene"]["parts"][0]["shape"]["holes"] =
        json!([{"type":"rectangle","center":[11,-7],"size":[360,12]}]);
    assert!(run(&mut s, TOOL, blocked).is_err());
    args["scene"]["parts"][1]["name"] = json!("Back 2");
    assert!(run(&mut s, TOOL, args).is_err());
    assert_eq!(s.revision, 0);
}
