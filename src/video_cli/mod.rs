//! Generate an editable camera plan, proof a single shot, or stream a complete film.
mod encode;

use feta::{
    inspect::{
        photo::UHD_4K,
        video::{preset as make_plan, Storyboard, Video},
    },
    operations::{write_new, Fault},
};
use serde_json::{json, Value};
use std::{collections::HashSet, fs::File, io::Read, path::Path};

const USAGE: &str = "feta video SCENE.json|MODEL.glb [--preset showcase|orbit|push --seconds N --fps N | --storyboard PLAN.json] [--focus PART] [--background studio|#RRGGBB] [--size WxH | --4k] [--plan [-o NEW.json] | --frame INDEX -o NEW.png | -o NEW.mp4]";

fn number<T: std::str::FromStr>(value: &str) -> Result<T, Fault> {
    value
        .parse()
        .map_err(|_| format!("expected a number, got {value:?}").into())
}

fn read(path: &str) -> Result<Storyboard, Fault> {
    const LIMIT: u64 = 256 * 1024;
    let mut data = Vec::new();
    File::open(path)?.take(LIMIT + 1).read_to_end(&mut data)?;
    if data.len() as u64 > LIMIT {
        return Err("storyboard exceeds 256 KiB".into());
    }
    Ok(serde_json::from_slice(&data)?)
}

pub fn run(args: &[String]) -> Result<Value, Fault> {
    let [input, rest @ ..] = args else {
        return Err(USAGE.into());
    };
    if matches!(input.as_str(), "-h" | "--help") {
        return Ok(json!({"usage":USAGE,"guide":"docs/video.md",
            "defaults":{"preset":"showcase","seconds":6,"fps":24,"size":[1280,720]},
            "encoding":"MP4 requires FFmpeg with libx264. Plans and PNGs work without it."}));
    }
    let mut seen = HashSet::new();
    let mut args = rest.iter().map(String::as_str);
    let (mut preset, mut seconds, mut fps) = ("showcase", 6., 24);
    let (mut path, mut frame, mut output) = (None, None, None);
    let (mut size, mut focus, mut background) = (None, None, None);
    while let Some(flag) = args.next() {
        if !seen.insert(flag) {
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
            "--plan" => (),
            "--frame" => frame = Some(number::<usize>(value()?)?),
            "--4k" => size = Some(UHD_4K),
            "--size" => {
                let (w, h) = value()?.split_once('x').ok_or("expected WIDTHxHEIGHT")?;
                size = Some([number(w)?, number(h)?]);
            }
            "-o" => output = Some(value()?),
            _ => {
                return Err(format!("unknown video option {flag:?}. Try feta video --help").into())
            }
        }
    }
    if seen.contains("--size") && seen.contains("--4k") {
        return Err("choose --size or --4k".into());
    }
    let plan = seen.contains("--plan");
    if plan && frame.is_some() {
        return Err("choose --frame or --plan".into());
    }
    let mut board = if let Some(file) = path {
        if ["--seconds", "--fps", "--preset"]
            .iter()
            .any(|k| seen.contains(k))
        {
            return Err("edit shot lengths and fps in the storyboard".into());
        }
        read(file)?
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
    let video = Video::open(Path::new(input), &board)?;
    if plan {
        // Keep the same short f32 decimals on stdout and in the editable file.
        let bytes = serde_json::to_vec_pretty(&board)?;
        if let Some(dest) = output {
            if !dest.ends_with(".json") {
                return Err("a storyboard must end in .json".into());
            }
            write_new(Path::new(dest), &bytes, |_| Ok(()))?;
        }
        return Ok(serde_json::from_slice(&bytes)?);
    }
    let dest = output.ok_or(USAGE)?;
    let file = Path::new(dest);
    let frames = video.frame_count();
    if let Some(i) = frame {
        if !dest.ends_with(".png") {
            return Err("--frame requires a .png output".into());
        }
        let png = video.png(i)?;
        write_new(file, &png, |_| Ok(()))?;
        return Ok(
            json!({"path":dest,"frame":i,"frames":frames,"size":board.size,"bytes":png.len()}),
        );
    }
    if !dest.ends_with(".mp4") {
        return Err("video requires a .mp4 output".into());
    }
    let bytes = encode::mp4(file, board.size, board.fps, frames, |i| video.pixels(i))?;
    Ok(
        json!({"path":dest,"bytes":bytes,"size":board.size,"fps":board.fps,
        "frames":frames,"seconds":frames as f64/board.fps as f64,"shots":board.shots.len()}),
    )
}
