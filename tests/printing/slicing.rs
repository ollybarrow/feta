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
fn inspect_honors_firmware_extrusion_modes_in_the_report_and_viewer() {
    let tmp = model();
    let d = tmp.path();
    fs::write(
        d.join("job.gcode"),
        "G1 X10 E1 F600\nM83\nG90\nG1 X221 E1\n",
    )
    .unwrap();
    for firmware in ["klipper", "reprapfirmware", "marlin", "marlin2"] {
        let view = format!("{firmware}.html");
        let args = ["inspect", "job.gcode", "--firmware", firmware, "-o", &view];
        let report = run(d, &args, true);
        let html = fs::read_to_string(d.join(view)).unwrap();
        let deposits = matches!(firmware, "klipper" | "reprapfirmware");
        assert_eq!(report["in_bed"], !deposits, "{firmware}");
        assert_eq!(report["out_of_bed_moves"], u8::from(deposits));
        near(&report["filament_mm"], if deposits { 2. } else { 1. });
        let role = if deposits { 7 } else { 0 };
        assert!(html.contains(&format!("[10.0,0.0,221.0,0.0,{role}]")));
    }
}

#[test]
fn relative_axes_and_absolute_extrusion_follow_the_selected_firmware() {
    let tmp = model();
    let d = tmp.path();
    for (firmware, m82_first, g91_first) in [
        ("marlin2", 2., 1.),
        ("klipper", 2., 2.),
        ("reprapfirmware", 1., 1.),
    ] {
        let profile = json!({"firmware": firmware});
        fs::write(d.join("profile.json"), profile.to_string()).unwrap();
        for (modes, expected) in [("M82\nG91", m82_first), ("G91\nM82", g91_first)] {
            let data = format!("G1 X10 E1 F600\n{modes}\nG1 X20 E1\nG90\nG1 X40 E1\n");
            fs::write(d.join("job.gcode"), data).unwrap();
            let report = run(
                d,
                &["inspect", "job.gcode", "--profile", "profile.json"],
                true,
            );
            assert_eq!(report["complete"], true, "{firmware} {modes}");
            near(&report["filament_mm"], expected);
            near(
                &report["printed_bounds_mm"]["max"][0],
                if expected == 2. { 30. } else { 10. },
            );
        }
    }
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
