//! Generate an editable camera plan, proof a single shot, or stream a complete film.
mod encode;
mod passes;
mod source;
use crate::realism_cli::{self, Audit, Options};

use feta::{
    inspect::{photo::UHD_4K, video::preset as make_plan},
    operations::{write_new, Fault},
};
use serde_json::{json, Value};
use std::{collections::HashSet, path::Path};

const USAGE: &str = "feta video SCENE.json|MODEL.glb [--motion JOINTS.json | --play] [--preset showcase|orbit|push --seconds N --fps N | --storyboard PLAN.json] [--focus PART] [--background studio|#RRGGBB] [--size WxH | --4k] [--plan [-o NEW.json] | --frame INDEX -o NEW.png | --passes NEW_DIR [--frame INDEX | --range START:END] [--mask PART]... [--depth-range METRES] | -o NEW.mp4]";

fn number<T: std::str::FromStr>(value: &str) -> Result<T, Fault> {
    value
        .parse()
        .map_err(|_| format!("expected a number, got {value:?}").into())
}

pub fn run(args: &[String]) -> Result<Value, Fault> {
    process(args, false)
}

pub fn still(args: &[String]) -> Result<Value, Fault> {
    process(args, true)
}

fn process(args: &[String], still: bool) -> Result<Value, Fault> {
    let [input, rest @ ..] = args else {
        return Err(USAGE.into());
    };
    if matches!(input.as_str(), "-h" | "--help") {
        return Ok(
            json!({"usage":USAGE,"guide":"docs/video.md","motionGuide":"docs/animated-films.md",
            "passGuide":"docs/render-passes.md","realism":realism_cli::HELP,"realismGuide":"docs/realism.md",
            "defaults":{"preset":"showcase","seconds":6,"fps":24,"size":[1280,720]},
            "encoding":"MP4 requires FFmpeg with libx264. Plans and PNGs work without it."}),
        );
    }
    let mut look = Options::default();
    let mut motion = None;
    let mut layers = passes::Options::default();
    let mut seen = HashSet::new();
    let mut args = rest.iter().map(String::as_str);
    let (mut preset, mut seconds, mut fps) = ("showcase", 6., 24);
    let (mut path, mut frame, mut output) = (None, None, None);
    let (mut size, mut focus, mut background) = (None, None, None);
    while let Some(flag) = args.next() {
        if !seen.insert(flag)
            && !matches!(flag, "--finish" | "--protect" | "--reference" | "--mask")
        {
            return Err(format!("repeated video option {flag}").into());
        }
        let mut value = || {
            args.next()
                .ok_or_else(|| format!("expected a value for {flag}"))
        };
        match flag {
            "--preset" => preset = value()?,
            "--seconds" => seconds = number(value()?)?,
            "--fps" => fps = number(value()?)?,
            "--storyboard" => path = Some(value()?),
            "--focus" => focus = Some(value()?),
            "--background" => background = Some(value()?),
            "--plan" | "--play" => (),
            "--motion" => motion = Some(value()?),
            "--frame" => frame = Some(number::<usize>(value()?)?),
            "--passes" => layers.dir = Some(value()?),
            "--mask" => layers.mask.push(value()?.to_owned()),
            "--range" => layers.range = Some(value()?),
            "--depth-range" => layers.depth = Some(number(value()?)?),
            "--4k" => size = Some(UHD_4K),
            "--size" => {
                let (w, h) = value()?.split_once('x').ok_or("expected WIDTHxHEIGHT")?;
                size = Some([number(w)?, number(h)?]);
            }
            "-o" => output = Some(value()?),
            _ => look.parse(flag, value)?,
        }
    }
    if seen.contains("--size") && seen.contains("--4k") {
        return Err("choose --size or --4k".into());
    }
    let plan = seen.contains("--plan");
    if layers.dir.is_none() && layers.has_settings() {
        return Err("use --range, --mask or --depth-range with --passes NEW_DIR".into());
    }
    if layers.dir.is_some()
        && (plan || still || look.keys.is_some() || output.is_some() || seen.contains("--enhance"))
    {
        return Err("use video --passes without --plan, --keyframes, --enhance or -o".into());
    }
    if plan && frame.is_some() {
        return Err("choose --frame or --plan".into());
    }
    let mut board = if still {
        if plan
            || seen.contains("--play")
            || motion.is_some()
            || frame.is_some()
            || path.is_some()
            || look.keys.is_some()
            || ["--seconds", "--fps", "--preset"]
                .iter()
                .any(|k| seen.contains(k))
        {
            return Err("use feta video for storyboards and frame options".into());
        }
        frame = Some(0);
        let mut single = make_plan("push", 1., 1)?;
        single.shots[0].from = [19., 12., 1.06];
        single.shots[0].to = single.shots[0].from;
        single
    } else if let Some(file) = path {
        if ["--seconds", "--fps", "--preset"]
            .iter()
            .any(|k| seen.contains(k))
        {
            return Err("edit shot lengths and fps in the storyboard".into());
        }
        source::read(file)?
    } else {
        make_plan(preset, seconds, fps)?
    };
    if let Some(dimensions) = size {
        board.size = dimensions;
    }
    for shot in &mut board.shots {
        if let Some(name) = focus {
            shot.focus = Some(name.to_owned());
        }
        if let Some(color) = background {
            shot.background = color.to_owned();
        }
    }
    let mut video = source::open(input, &board, motion, seen.contains("--play"))?;
    look.configure(&mut video)?;
    if let Some(dir) = layers.dir {
        return layers.export(dir, frame, &board, &look, &mut video);
    }
    if let Some(dir) = &look.keys {
        if plan || frame.is_some() || output.is_some() {
            return Err("use --keyframes NEW_DIR on its own".into());
        }
        return look.export(dir, &video, &board);
    }
    if plan {
        look.offline_only()?;
        return source::save(&board, output);
    }
    let dest = output.ok_or(USAGE)?;
    let file = Path::new(dest);
    let frames = video.frame_count();
    if frame.is_some_and(|i| i >= frames) {
        return Err(format!("expected frame 0..{}", frames - 1).into());
    }
    match frame {
        Some(_) if !dest.ends_with(".png") => return Err("--frame requires a .png output".into()),
        None if !dest.ends_with(".mp4") => return Err("video requires a .mp4 output".into()),
        _ => (),
    }
    if frame.is_none() && seen.contains("--enhance") {
        encode::preflight()?;
    }
    let mut metadata = look.prepare(&mut video, &board, file, frame)?;
    let mut result = if let Some(i) = frame {
        let png = video.png(i)?;
        write_new(file, &png, |_| Ok(()))?;
        json!({"path":dest,"frame":i,"frames":frames,"size":board.size,"bytes":png.len()})
    } else {
        let mut audit = look.enabled().then(|| Audit::new(&board));
        let bytes = encode::mp4(
            file,
            board.size,
            board.fps,
            frames,
            video.pose_bytes(),
            |i| video.pixels(i),
            |index, pixels| {
                if let Some(a) = &mut audit {
                    a.observe(index, pixels);
                }
            },
        )?;
        if let Some(a) = audit {
            metadata["audit"] = a.report();
        }
        json!({"path":dest,"bytes":bytes,"size":board.size,"fps":board.fps,
        "frames":frames,"seconds":frames as f64/board.fps as f64,"shots":board.shots.len()})
    };
    if look.enabled() {
        result["realism"] = metadata;
    }
    if let Some(t) = video.playback_time(frame.unwrap_or(frames - 1)) {
        result["motion"] = json!({"source":motion.unwrap_or(input),"timeSeconds":t});
    }
    Ok(result)
}
