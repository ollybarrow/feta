use super::{part, run, vector, Session};
use serde_json::{json, Value};

const TOOL: &str = "scene_thicken";

fn skin() -> Value {
    json!({"type":"spline_surface","tolerance":0.05,"grid":[
        [[0,0,0],[20,0,0],[40,0,0]],
        [[0,30,0],[20,30,0],[40,30,0]]
    ]})
}

fn load(shape: Value) -> Session {
    let mut s = Session::default();
    run(
        &mut s,
        "load",
        json!({"scene":{"version":1,"unit":"mm","name":"Display","parts":[
            {"name":"visor","shape":shape,"color":"#BADCAF"},
            {"name":"screen","shape":{"type":"box","size":[44,32,2],"center":[20,15,-8]}}
        ]}}),
    )
    .unwrap();
    s
}

#[test]
fn protect_reference_face_through_preview_commit_revision_and_undo() {
    let mut s = load(skin());
    let hits = run(
        &mut s,
        "discover_tools",
        json!({"query":"thicken surface","limit":1}),
    )
    .unwrap();
    assert_eq!(hits["ranked"][0], TOOL);
    let schema = run(&mut s, "discover_tools", json!({"name":TOOL})).unwrap();
    let sample = schema["tool"]["inputSchema"]["examples"][0].clone();
    let demo = run(&mut s, TOOL, sample).unwrap();
    assert!(demo["panels"][0]["referenceTriangles"].as_u64().unwrap() > 4);
    let original = s.scene();
    let mut recipe = json!({"lockParts":["visor"],"steps":[{"op":TOOL,"args":{
        "parts":["visor"],"thicknessMm":2,"reverse":true}}]});
    assert!(run(&mut s, "model_recipe", recipe.clone()).is_err());
    recipe["lockParts"] = json!(["screen"]);
    let job = json!({"ifRevision":1,"steps":[{"op":"model_recipe","args":recipe}]});
    let mut preview = job.clone();
    preview["dryRun"] = json!(true);
    let check = run(&mut s, "transaction", preview).unwrap();
    assert_eq!(s.scene(), original);
    assert_eq!(s.revision, 1);
    let result = run(&mut s, "transaction", job.clone()).unwrap();
    assert_eq!(result["committed"], true);
    assert_eq!(result["changedParts"], json!(["visor"]));
    assert_eq!(result["recipes"], check["recipes"]);
    let step = &result["recipes"][0]["steps"][0];
    assert_eq!(step["bakedParts"], json!([]));
    let report = &step["panels"][0];
    for pass in ["native", "packed"] {
        assert_eq!(report[pass]["watertight"], true);
        assert!((report[pass]["minWallMm"].as_f64().unwrap() - 2.).abs() < 1e-5);
    }
    assert_eq!(s.scene().parts[1], original.parts[1]);
    assert_eq!(s.scene().parts[0].color, original.parts[0].color);
    assert_eq!(
        run(&mut s, "transaction", job).unwrap_err().code,
        "revision_conflict"
    );
    let file = feta::glb::packed(&s.meshes()).unwrap();
    let model = feta::inspect::import::glb(&file).unwrap();
    let m = &model.meshes[0];
    for z in [0., 0.002] {
        for x in [0., 0.02, 0.04] {
            for y in [0., 0.03] {
                assert!(m.positions.contains(&[x, y, z]));
            }
        }
    }
    let revised = run(&mut s, TOOL, json!({"parts":["visor"],"thicknessMm":3})).unwrap();
    let v = &part(&revised, "visor")["shape"];
    assert_eq!(v["type"], "spline_panel");
    assert_eq!(v["surface"]["flip"], true);
    assert_eq!(v["thickness"], 0.003);
    run(&mut s, "undo", json!({"ifRevision":2})).unwrap();
    assert_eq!(s.scene(), original);
}

#[test]
fn panel_partial_edits_and_similarity_transforms_keep_dimensions() {
    let mut surface = skin();
    surface.as_object_mut().unwrap().remove("type");
    let mut s = load(json!({"type":"spline_panel","surface":surface,"thickness":2}));
    for change in [
        json!({"surface":{"tolerance":0.25}}),
        json!({"thickness":3}),
    ] {
        run(
            &mut s,
            "edit",
            json!({"name":"visor","changes":{"unit":"mm","shape":change}}),
        )
        .unwrap();
    }
    let scale = run(
        &mut s,
        "scene_scale",
        json!({"parts":["visor"],"factor":2,"pivot":[0,0,0]}),
    )
    .unwrap();
    let shape = &part(&scale, "visor")["shape"];
    vector(&shape["surface"]["grid"][1][2], [0.08, 0.06, 0.]);
    assert_eq!(shape["surface"]["tolerance"], 0.0005);
    assert_eq!(shape["thickness"], 0.006);
    let mirror = run(
        &mut s,
        "scene_mirror",
        json!({"axis":"x","plane":0,"parts":["visor"]}),
    )
    .unwrap();
    let v = &part(&mirror, "visor")["shape"];
    assert_eq!(v["surface"]["flip"], true);
    vector(&v["surface"]["grid"][1][2], [-0.04, 0.03, 0.]);
    let resize = run(
        &mut s,
        "scene_resize",
        json!({"parts":["visor"],"size":[0.06,0.03,0.003]}),
    )
    .unwrap();
    assert_eq!(resize["bakedParts"], json!(["visor"]));
}

#[test]
fn a_fold_bad_selection_or_impossible_wall_never_changes_the_scene() {
    let mut tight = skin();
    for row in tight["grid"].as_array_mut().unwrap() {
        row[1][2] = json!(20);
    }
    let mut s = load(tight);
    let before = s.scene();
    let fold = json!({"parts":["visor"],"thicknessMm":15});
    let err = run(&mut s, TOOL, fold.clone()).unwrap_err();
    assert!(err.message.contains("fold"), "{err:?}");
    for args in [
        fold,
        json!({"parts":["visor","screen"],"thicknessMm":2}),
        json!({"parts":["visor"],"thicknessMm":0}),
        json!({"parts":["visor"],"thicknessMm":2,"minWallMm":3}),
    ] {
        let recipe = json!({"steps":[{"op":TOOL,"args":args}]});
        let job = json!({"ifRevision":1,"steps":[{"op":"model_recipe","args":recipe}]});
        assert!(run(&mut s, "transaction", job).is_err());
        assert_eq!(s.revision, 1);
        assert_eq!(s.scene(), before);
    }
}
