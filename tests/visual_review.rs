//! Follow an observed problem from the rendered pixels to a guarded edit.
use feta::{operations::run, session::Session};
use serde_json::{json, Value};

fn panel() -> Session {
    let mut session = Session::default();
    let scene = include_str!("../examples/vision/panel.json");
    session.load(serde_json::from_str(scene).unwrap()).unwrap();
    session
}

fn options() -> Value {
    json!({"frameWidthM":0.128,"target":[0,0,0],"point":[188,184],
        "region":[180,176,16,16],"requiredParts":["status"]})
}

fn open_cover(s: &mut Session) {
    run(
        s,
        "edit",
        json!({"ifRevision":1,"name":"cover",
        "changes":{"unit":"mm","shape":{"center":[41,-28,9]}}}),
    )
    .unwrap();
}

#[test]
fn a_selected_pixel_identifies_the_occluder_and_confirms_the_repair() {
    let mut s = panel();
    let current = s.scene();
    let mut args = options();
    args["ifRevision"] = json!(1);
    let report = run(&mut s, "visual_review", args.clone()).unwrap();
    assert_eq!(report["pass"], false);
    assert_eq!(report["point"]["part"], "cover");
    let xyz = &report["point"]["worldM"];
    for (coord, want) in [0.03025, -0.02825, 0.010].into_iter().enumerate() {
        assert!((xyz[coord].as_f64().unwrap() - want).abs() < 1e-7);
    }
    assert_eq!(
        report["region"]["parts"],
        json!([{"name":"cover","pixels":256}])
    );
    let issues = report["issues"].as_array().unwrap();
    let hidden = issues.iter().find(|i| i["part"] == "status").unwrap();
    assert_eq!(hidden["kind"], "occluded");
    assert_eq!(hidden["severity"], "error");
    assert_eq!(hidden["primaryBlocker"]["name"], "cover");
    assert_eq!(hidden["bounds"], json!([180, 176, 16, 16]));
    args["annotate"] = json!(true);
    let marked = run(&mut s, "visual_review", args.clone()).unwrap();
    assert_ne!(marked["pngBase64"], report["pngBase64"]);
    assert_eq!(marked["point"], report["point"]);
    assert_eq!(marked["parts"], report["parts"]);
    assert_eq!(s.scene(), current);
    open_cover(&mut s);
    assert_eq!(
        run(&mut s, "visual_review", args).unwrap_err().code,
        "revision_conflict"
    );
    let stale =
        json!({"ifRevision":report["revision"],"name":"cover","changes":{"color":"#ffffff"}});
    assert_eq!(
        run(&mut s, "edit", stale).unwrap_err().code,
        "revision_conflict"
    );
    let fixed = run(&mut s, "visual_review", options()).unwrap();
    assert_eq!(fixed["pass"], true);
    assert_eq!(fixed["point"]["part"], "status");
    assert_eq!(fixed["region"]["parts"][0]["name"], "status");
    assert_eq!(s.revision, 2);

    // Geometry changed inside an unchanged outline. Only the colour test can tell.
    let diff = run(
        &mut s,
        "visual_review",
        json!({"frameWidthM":0.128,"target":[0,0,0],
        "images":false,"reference":{"imageBase64":report["pngBase64"],"colorTolerance":0}}),
    )
    .unwrap();
    assert_eq!(diff["pass"], false);
    let comparison = &diff["comparison"];
    assert_eq!(comparison["iou"], 1.0);
    assert!(comparison["appearancePixels"].as_u64().unwrap() > 0);
    assert!(comparison["regions"]
        .as_array()
        .unwrap()
        .iter()
        .any(|region| region["parts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|part| part["name"] == "status")));
}

#[test]
fn contrast_gate_counts_horizontal_neighbours_without_wrapping_rows() {
    let mut s = Session::default();
    for (name, x) in [("left", -0.5), ("right", 0.5)] {
        run(
            &mut s,
            "put",
            json!({"part":{"name":name,"color":"#ffffff",
            "shape":{"type":"box","size":[1,2,1],"center":[x,0,0]}}}),
        )
        .unwrap();
    }
    let args = json!({"size":64,"frameWidthM":2,"minEdgeContrast":10,"images":false});
    let report = run(&mut s, "visual_review", args.clone()).unwrap();
    let weak = &report["contrast"]["weakPairs"][0];
    assert_eq!(report["pass"], false);
    assert_eq!(weak["samples"], 64);
    assert_eq!(weak["bounds"], json!([31, 0, 2, 64]));
    assert_eq!(weak["meanContrast"], 0.0);
    s.edit("right", json!({"color":"#000000"})).unwrap();
    assert_eq!(run(&mut s, "visual_review", args).unwrap()["pass"], true);
}

#[test]
fn background_and_invalid_selections_never_guess_a_part() {
    let mut s = panel();
    let review = run(
        &mut s,
        "visual_review",
        json!({"size":64,"point":[0,0],
        "region":[0,0,1,1],"images":false}),
    )
    .unwrap();
    assert_eq!(review["pass"], true);
    assert!(review["point"]["part"].is_null() && review["point"]["worldM"].is_null());
    assert_eq!(review["region"]["parts"], json!([]));
    assert_eq!(review["region"]["backgroundPixels"], 1);
    for bad in [
        json!({"size":64,"point":[64,0]}),
        json!({"point":[-1,1]}),
        json!({"region":[2,3,u64::MAX,5]}),
        json!({"region":[1,1,0,1]}),
        json!({"requiredParts":["noSuchPart"]}),
        json!({"requiredParts":["cover","cover"]}),
        json!({"images":false,"annotate":true}),
        json!({"minEdgeContrast":256}),
        json!({"size":385}),
        json!({"view":"invalid"}),
        json!({"target":[0,0]}),
        json!({"reference":{"imageBase64":"not_png"}}),
    ] {
        assert!(run(&mut s, "visual_review", bad.clone()).is_err(), "{bad}");
    }
    assert_eq!(s.revision, 1);
}

#[test]
fn planned_visual_checks_gate_delivery_without_embedding_images() {
    let mut s = panel();
    let plan = run(
        &mut s,
        "plan_design",
        json!({"brief":"Check status light visibility",
        "inputs":{"visual":options()}}),
    )
    .unwrap();
    assert_eq!(plan["domains"], json!(["visual"]));
    let input = json!({"workflow":plan["workflow"]});
    let report = run(&mut s, "run_workflow", input.clone()).unwrap();
    assert_eq!(report["status"], "failed");
    let steps = report["steps"].as_array().unwrap();
    let review = steps.iter().find(|step| step["id"] == "visual").unwrap();
    assert_eq!(review["tool"], "visual_review");
    assert_eq!(review["result"]["point"]["part"], "cover");
    assert!(review["result"].get("pngBase64").is_none());
    assert_eq!(steps.last().unwrap()["blockedBy"], json!(["visual"]));
    open_cover(&mut s);
    let checked = run(&mut s, "run_workflow", input).unwrap();
    assert_eq!(checked["status"], "completed", "{checked}");
    assert_eq!(s.revision, 2);
}
