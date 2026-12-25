use super::*;

fn select(tolerance: f64) -> Session {
    let scene = json!({"version":1,"name":"Cutouts","unit":"mm","parts":[
        {"name":"Port","shape":{"type":"profile_extrusion","tolerance":tolerance,
            "distance":3,"profile":{"type":"rectangle","size":[90,60]},
            "holes":[{"type":"circle","radius":10}]}},
        {"name":"Slant","shape":{"type":"profile_extrusion","tolerance":0.01,"distance":3,
            "profile":{"type":"polygon","points":[[0,0],[10,7],[30,21],[30,80],[0,80]]}}}
    ]});
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":scene})).unwrap();
    s
}

#[test]
fn distinguish_nominal_chord_error_from_mesh_agreement() {
    let args = json!({"parts":["Port"],"sheetMm":[100,70]});
    let coarse = run(&mut select(1.), TOOL, args.clone()).unwrap_err();
    assert!(coarse.message.contains("chord error"));
    let out = run(&mut select(0.01), TOOL, args).unwrap();
    let cuts = paths(&out, 1);
    let inner = &cuts[0];
    let mut peak: f64 = 0.;
    for (a, b) in inner.iter().zip(inner.iter().cycle().skip(1)) {
        let r = ((a[0] + b[0]) / 2. - 50.).hypot((a[1] + b[1]) / 2. - 35.);
        peak = peak.max((10. - r).abs());
    }
    assert!(peak > 0.001 && peak < 0.01);
    assert!((peak - out["maxChordErrorMm"].as_f64().unwrap()).abs() < 1e-8);
    assert!(out["maxErrorMm"].as_f64().unwrap() < 0.00001);
}

#[test]
fn keep_mesh_edge_breaks_and_identify_stock_variants() {
    let mut s = select(0.01);
    let sheet =
        |s: &mut Session, w| run(s, TOOL, json!({"parts":["Slant"],"sheetMm":[w,90]})).unwrap();
    let small = sheet(&mut s, 40);
    let large = sheet(&mut s, 60);
    assert_ne!(small["filename"], large["filename"]);
    assert_eq!(small["dataBase64"], large["dataBase64"]);
    let cuts = paths(&small, 0);
    assert_eq!(cuts[0].len(), 5);
    assert!(cuts[0].contains(&[15., 12.]));
}
