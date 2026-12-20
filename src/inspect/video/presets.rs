use super::{Easing, Shot, Storyboard};

pub fn preset(name: &str, seconds: f64, fps: u32) -> Result<Storyboard, String> {
    if !(0.0..=600.).contains(&seconds) || !(1..=60).contains(&fps) {
        return Err("expected up to 600 seconds at 1..60 fps".into());
    }
    let n = (seconds * f64::from(fps)).round() as usize;
    if n == 0 {
        return Err("duration must round to at least one frame".into());
    }
    let shot = |frames, from, to| Shot {
        frames,
        from,
        to,
        easing: Easing::Smooth,
        focus: None,
        anchor: [0.5, 0.5],
        background: "studio".into(),
    };
    let shots = match name {
        "showcase" if n < 3 => return Err("showcase requires at least three frames".into()),
        "showcase" => vec![
            shot(n / 3, [-54., 11., 1.2], [-13., 17., 1.]),
            shot(n / 3, [12., 49., 1.85], [48., 24., 1.48]),
            shot(n - 2 * (n / 3), [45., 6., 1.3], [16., 12., 0.98]),
        ],
        "orbit" => vec![Shot {
            easing: Easing::Linear,
            ..shot(n, [0., 14., 1.], [360., 14., 1.])
        }],
        "push" => vec![shot(n, [-18., 16., 0.92], [8., 5., 1.62])],
        _ => return Err("expected --preset showcase, orbit or push".into()),
    };
    Ok(Storyboard {
        size: [1280, 720],
        fps,
        shots,
    })
}
