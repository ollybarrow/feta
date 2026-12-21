use super::Video;
use crate::{
    inspect::{video::Storyboard, Image},
    session::Session,
};
use serde_json::{json, Value};

fn film() -> Video {
    let scene = json!({"version":1,"name":"Proof","parts":[
        {"name":"Pin","shape":{"type":"box","size":[1,1,0.5]}},
        {"name":"Key","shape":{"type":"box","size":[0.1,0.1,0.1],"center":[0.7,0,0]}}
    ]});
    let mut session = Session::default();
    session
        .load(serde_json::from_value(scene).unwrap())
        .unwrap();
    let board: Storyboard = serde_json::from_value(json!({"fps":4,"size":[320,240],
        "shots":[{"frames":8,"from":[0,0,1],"to":[30,0,1]}]}))
    .unwrap();
    Video::from_session(&session, &board).unwrap()
}

fn cue() -> Value {
    json!({"text":"Lens","part":"Pin","slot":"topLeft","start":1,"end":7,"fade":2})
}

#[test]
fn random_access_fades_leave_plates_and_learning_inputs_clean() {
    let mut video = film();
    video
        .enable_realism("commercial", false, &Default::default(), &[])
        .unwrap();
    let reference = video.keyframe_png(1).unwrap();
    let proof = video.png(1).unwrap();
    video.set_callouts(&json!({"cues":[cue()]})).unwrap();
    assert!(video.keyframe_png(1).unwrap() == reference);
    assert!(video.pass(1, "clean", &[], None).unwrap().0 == proof);
    let mut first = None;
    for (i, alpha) in [
        (1, 85),
        (0, 0),
        (4, 255),
        (6, 85),
        (5, 170),
        (7, 0),
        (1, 85),
    ] {
        let (png, info) = video.pass(i, "overlay", &[], None).unwrap();
        let pixels = Image::decode(&png).unwrap().pixels;
        if alpha == 0 {
            assert_eq!(info["callouts"], json!([]));
            assert!(pixels.iter().all(|p| p[3] == 0));
        } else {
            let point = &info["callouts"][0]["target"];
            let [x, y] = [0, 1].map(|j| point[j].as_u64().unwrap() as usize);
            assert_eq!(pixels[y * 320 + x], [255, 88, 41, alpha]);
        }
        if i == 1 {
            if let Some(ref bytes) = first {
                assert!(bytes == &png);
            }
            first = Some(png);
        }
    }
}

#[test]
fn holes_and_card_coverage_never_create_a_false_target() {
    let mut video = film();
    video.set_callouts(&json!({"cues":[cue()]})).unwrap();
    let mut tracker = video.tracker(3).unwrap();
    tracker.mark(120 * 320 + 130, 0);
    tracker.mark(120 * 320 + 190, 0);
    let label = &tracker.finish().report[0];
    assert_eq!(label["pixels"], 2);
    assert_eq!(label["target"], json!([130, 120]));
    let mut tracker = video.tracker(3).unwrap();
    tracker.mark(20 * 320 + 20, 0);
    let covered = tracker.finish();
    assert_eq!(covered.report[0]["status"], "covered");
    assert!(covered.report[0]["target"].is_null());
    assert!(covered.image.pixels.iter().all(|p| p[3] == 0));
}

#[test]
fn invalid_replacements_keep_the_accepted_plan_and_adjacent_cues_can_share_a_slot() {
    let mut video = film();
    let mut a = cue();
    a["start"] = json!(0);
    a["end"] = json!(4);
    let mut b = cue();
    b["start"] = json!(4);
    b["end"] = json!(8);
    video.set_callouts(&json!({"cues":[a,b]})).unwrap();
    for (field, value) in [
        ("text", json!("  ")),
        ("detail", json!("Line\nbreak")),
        ("fade", json!(4)),
        ("text", json!("🔭")),
        ("detail", Value::Null),
        ("text", json!("W".repeat(64))),
    ] {
        let mut bad = cue();
        bad[field] = value;
        assert!(video.set_callouts(&json!({"cues":[bad]})).is_err());
    }
    assert!(video
        .set_callouts(&json!({"cues":[cue()],"accent":"studio"}))
        .is_err());
    assert!(video
        .set_callouts(&json!({"cues":vec![cue();129]}))
        .is_err());
    assert_eq!(video.callouts.unwrap().labels.len(), 2);
}

#[test]
fn a_hidden_card_frees_the_space_for_a_different_pointer() {
    let mut video = film();
    let mut right = cue();
    right["part"] = json!("Key");
    right["slot"] = json!("topRight");
    video.set_callouts(&json!({"cues":[cue(),right]})).unwrap();
    let mut tracker = video.tracker(3).unwrap();
    tracker.mark(20 * 320 + 20, 0);
    tracker.mark(20 * 320 + 30, 1);
    let result = tracker.finish();
    assert_eq!(result.report[0]["status"], "covered");
    assert_eq!(result.report[1]["target"], json!([30, 20]));
    // Both parts now lie directly under the other card. Plan order breaks the tie.
    let mut tracker = video.tracker(3).unwrap();
    tracker.mark(20 * 320 + 299, 0);
    tracker.mark(20 * 320 + 30, 1);
    let result = tracker.finish();
    assert_eq!(result.report[0]["target"], json!([299, 20]));
    assert_eq!(result.report[1]["status"], "covered");
}
