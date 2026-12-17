use super::{model, near, run};
use serde_json::json;
use std::fs;

#[test]
fn gcode_inspection_reports_outside_extrusion_and_writes_a_standalone_viewer() {
    let tmp = model();
    let d = tmp.path();
    fs::write(
        d.join("job.gcode"),
        "G21\nG90\nM82\nG1 X1 Y2 Z0.2 F900\nG1 X15 E1\nG1 Z0.4\nG1 X300 E2\n",
    )
    .unwrap();
    let args = ["inspect", "job.gcode", "-o", "view.html"];
    let result = run(d, &args, true);
    assert_eq!(result["in_bed"], false);
    assert_eq!(result["out_of_bed_moves"], 1);
    assert_eq!(result["layers"], 2);
    near(&result["filament_mm"], 2.);
    assert!(fs::read_to_string(d.join("view.html"))
        .unwrap()
        .contains("<canvas"));
    run(d, &args, false);
}

#[test]
#[ignore = "needs PrusaSlicer with FFF and SLA support"]
fn slice_real_jobs_and_reinspect_paths_and_masks() {
    let tmp = model();
    let d = tmp.path();
    let fdm = run(
        d,
        &["slice", "cube.json", "--brim-mm", "2", "-o", "fdm"],
        true,
    );
    assert_eq!(fdm["slice"]["in_bed"], true, "{fdm}");
    assert_eq!(fdm["slice"]["layers"], 100);
    assert!(d.join("fdm/toolpaths.html").is_file());
    let checked = run(d, &["inspect", "fdm/plate.gcode"], true);
    assert_eq!(checked["filament_mm"], fdm["slice"]["filament_mm"]);
    let resin = run(
        d,
        &[
            "slice",
            "cube.json",
            "--preset",
            "resin",
            "--pixels",
            "480x270",
            "--layer-mm",
            "0.1",
            "-o",
            "sla",
        ],
        true,
    );
    assert_eq!(resin["slice"]["layers"], 200);
    assert!(d.join("sla/masks.html").is_file());
    let checked = run(d, &["inspect", "sla/plate.sl1"], true);
    near(&checked["material_ml"], 8.);
    assert_eq!(checked["pixels"], json!([480, 270]));
}
