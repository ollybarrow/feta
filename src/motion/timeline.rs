//! Authored extrema must survive the f64 to glTF FLOAT time conversion.
use std::collections::BTreeMap;

pub fn samples(keys: Vec<f64>, fps: u32, duration: f64) -> Result<Vec<f64>, String> {
    // Nonnegative IEEE-754 times sort lexicographically by bit pattern.
    let id = |t: f64| (t.abs() as f32).to_bits();
    let mut timeline = BTreeMap::new();
    for t in keys {
        if let Some(prev) = timeline.insert(id(t), t) {
            if (prev - t).abs() > 1e-12 {
                return Err(format!(
                    "distinct times {prev} and {t} coincide at glTF precision"
                ));
            }
        }
    }
    for i in 0..(duration * fps as f64).ceil() as usize {
        let t = i as f64 / fps as f64;
        timeline.entry(id(t)).or_insert(t);
    }
    Ok(timeline.into_values().collect())
}
#[test]
fn key_wins_over_coincident_frame_and_collapsed_keys_are_rejected() {
    let key = 0.33333334;
    let times = samples(vec![0., key, 1.], 3, 1.).unwrap();
    assert_eq!(times[1], key);
    assert_eq!(times.len(), 4);
    assert!(samples(vec![0., 0.999999999, 1.], 30, 1.).is_err());
}
