use base64::{engine::general_purpose::STANDARD, Engine};
use feta::{operations::run, session::Session};
use serde_json::{json, Value};

fn scene() -> Session {
    let mut s = Session::default();
    for part in [
        json!({"name":"Rail","color":"#243455",
            "shape":{"type":"box","size":[2,0.1,0.14]}}),
        json!({"name":"Slide","color":"#FF1005",
            "shape":{"type":"box","size":[0.3,0.3,0.2],"center":[-0.5,0.22,0]}}),
    ] {
        run(&mut s, "put", json!({"part":part})).unwrap();
    }
    s
}

fn motion() -> Value {
    json!({
        "name":"Stroke","parameters":{"length":0.5},"duration":"$length","fps":16,
        "joints":[{"id":"track","kind":"slider","parts":["Slide"],"axis":[1,0,0],
            "keys":[[0,0],["$length",1]]}],
        "checks":[{"kind":"travel","joint":"track","min":0.98}]
    })
}

#[test]
fn discovery_uses_the_animate_schema_for_both_read_only_tools() {
    let mut s = Session::default();
    let animate = run(&mut s, "discover_tools", json!({"name":"animate"})).unwrap();
    let plan = &animate["tool"]["inputSchema"]["properties"]["plan"];
    assert_eq!(plan["properties"]["joints"]["type"], "array");
    for (query, name) in [
        ("film moving parts", "plan_video"),
        ("preview joint motion", "video_frame"),
    ] {
        let hits = run(
            &mut s,
            "discover_tools",
            json!({
                "query":query,"limit":1,"details":true
            }),
        )
        .unwrap();
        assert_eq!(hits["ranked"][0], name);
        assert_eq!(hits["groups"]["delivery"][0]["readOnly"], true);
        let descriptor = run(&mut s, "discover_tools", json!({"name":name})).unwrap();
        assert_eq!(
            &descriptor["tool"]["inputSchema"]["properties"]["motion"],
            plan
        );
    }
}

fn red_center(frame: &Value) -> f64 {
    let bytes = STANDARD
        .decode(frame["pngBase64"].as_str().unwrap())
        .unwrap();
    let mut reader = png::Decoder::new(bytes.as_slice()).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).unwrap();
    let mut sum = 0;
    let mut count = 0;
    for (i, pixel) in pixels.chunks_exact(info.color_type.samples()).enumerate() {
        if pixel[0] > 100 && pixel[1] < pixel[0] / 2 && pixel[2] < pixel[0] / 2 {
            sum += i % info.width as usize;
            count += 1;
        }
    }
    assert!(count > 10);
    sum as f64 / f64::from(count)
}

#[test]
fn preview_samples_global_time_across_cuts_and_holds_without_mutating_the_model() {
    let mut s = scene();
    let before = s.inspect(None).unwrap();
    let plan = run(
        &mut s,
        "plan_video",
        json!({
            "motion":motion(),"size":[160,90],"seconds":1,"fps":8,"ifRevision":2
        }),
    )
    .unwrap();
    assert_eq!(plan["frames"], 8);
    assert_eq!(plan["revision"], 2);
    let mut board = plan["storyboard"].clone();
    assert!(board.get("motion").is_none());
    // Fixed camera in every shot isolates the slide's travel across the two cuts.
    for shot in board["shots"].as_array_mut().unwrap() {
        shot["from"] = json!([0, 0, 1]);
        shot["to"] = json!([0, 0, 1]);
    }
    let mut preview = |frame| {
        run(
            &mut s,
            "video_frame",
            json!({
                "frame":frame,"storyboard":board,"motion":motion(),"ifRevision":plan["revision"]
            }),
        )
        .unwrap()
    };
    let start = preview(0);
    let middle = preview(2);
    let end = preview(7);
    assert_eq!(start["motionTimeSeconds"], 0.);
    assert_eq!(middle["motionTimeSeconds"], 0.25);
    assert_eq!(end["motionTimeSeconds"], 0.5);
    assert!(red_center(&start) + 10. < red_center(&middle));
    assert!(red_center(&middle) + 10. < red_center(&end));
    let still = run(&mut s, "video_frame", json!({"storyboard":board,"frame":7})).unwrap();
    assert!(still.get("motionTimeSeconds").is_none());
    assert!(red_center(&still) < red_center(&end));
    assert_eq!(s.inspect(None).unwrap(), before);
}

#[test]
fn invalid_or_failing_motion_never_silently_renders_static() {
    let mut s = scene();
    let mut failed = motion();
    failed["checks"][0]["min"] = json!(2);
    let shot = json!({"frames":1,"from":[0,0,1],"to":[0,0,1]});
    let board = json!({"fps":24,"size":[96,64],"shots":[shot]});
    for invalid in [Value::Null, json!("path.json"), json!({}), failed] {
        assert!(run(&mut s, "plan_video", json!({"motion":invalid})).is_err());
        let args = json!({"storyboard":board,"frame":0,"motion":invalid});
        assert!(run(&mut s, "video_frame", args).is_err());
    }
    assert_eq!(s.revision, 2);
}
