//! Stream opaque sRGB frames to a seekable MP4. Only the final file is published.
use feta::operations::output_directory;
use std::{
    fs::File,
    io::{self, Read, Seek, Write},
    path::Path,
    process::{Child, Command, Stdio},
    thread,
};
use tempfile::NamedTempFile;

type Pixels = Vec<[u8; 4]>;

// Each worker also needs its own depth and hit buffers. Keep large renders
// sequential and bound the number of live frames independently of film length.
fn workers([w, h]: [usize; 2], pose_bytes: usize) -> usize {
    let limit = match w * h {
        0..=921_600 => 4,
        921_601..=2_073_600 => 2,
        _ => 1,
    };
    // A small preview may still animate a large textured assembly. Budget
    // concurrent copies independently of the output pixel count.
    let poses = ((256 << 20) / pose_bytes.max(1)).max(1);
    thread::available_parallelism()
        .map_or(1, usize::from)
        .min(limit)
        .min(poses)
}

fn batch(
    range: std::ops::Range<usize>,
    render: &(impl Fn(usize) -> Result<Pixels, String> + Sync),
) -> Result<Vec<Pixels>, String> {
    if range.len() == 1 {
        return render(range.start).map(|p| vec![p]);
    }
    thread::scope(|scope| {
        let jobs: Vec<_> = range.map(|i| scope.spawn(move || render(i))).collect();
        jobs.into_iter()
            .map(|job| job.join().map_err(|_| "video render worker failed")?)
            .collect()
    })
}

struct Encoder(Child);

// Avoid a billable image edit if the requested encoder is unavailable.
pub(super) fn preflight() -> Result<(), String> {
    let output = Command::new("ffmpeg")
        .env_remove("GEMINI_API_KEY")
        .args(["-nostdin", "-hide_banner", "-encoders"])
        .output()
        .map_err(|_| "FFmpeg required for MP4 output")?;
    if !output.status.success()
        || !String::from_utf8_lossy(&output.stdout)
            .lines()
            .any(|line| line.split_whitespace().nth(1) == Some("libx264"))
    {
        return Err("FFmpeg with libx264 required for MP4 output".into());
    }
    Ok(())
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // Also reap the child if rendering fails halfway through a shot.
        self.0.stdin.take();
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(
    output: &Path,
    errors: &File,
    [width, height]: [usize; 2],
    fps: u32,
) -> io::Result<Encoder> {
    Command::new("ffmpeg")
        .env_remove("GEMINI_API_KEY")
        .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-xerror"])
        .args(["-f", "rawvideo", "-pixel_format", "rgba", "-video_size"])
        .arg(format!("{width}x{height}"))
        .args(["-framerate", &fps.to_string(), "-i", "pipe:0", "-an"])
        // Keep the sRGB transfer curve when converting RGB to limited-range BT.709.
        .arg("-vf")
        .arg(concat!(
            "scale=out_color_matrix=bt709:out_range=tv,setsar=1,",
            "setparams=colorspace=bt709:color_primaries=bt709:color_trc=iec61966-2-1"
        ))
        .args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "16"])
        .args(["-pix_fmt", "yuv420p"])
        .args(["-movflags", "+faststart", "-f", "mp4", "-y"])
        .arg(output.canonicalize()?)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        // A file keeps a verbose encoder from blocking on a full stderr pipe.
        .stderr(errors.try_clone()?)
        .spawn()
        .map(Encoder)
}

pub(super) fn mp4(
    path: &Path,
    size: [usize; 2],
    fps: u32,
    frames: usize,
    pose_bytes: usize,
    render: impl Fn(usize) -> Result<Pixels, String> + Sync,
    mut observe: impl FnMut(usize, &[[u8; 4]]),
) -> Result<u64, String> {
    let dir = output_directory(path).map_err(|e| e.message)?;
    match path.symlink_metadata() {
        Ok(_) => return Err("choose a new MP4 output file".into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.to_string()),
    }
    let output = NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    let mut errors = tempfile::tempfile().map_err(|e| e.to_string())?;
    let mut encoder = start(output.path(), &errors, size, fps)
        .map_err(|e| format!("cannot start FFmpeg with libx264 on PATH: {e}"))?;
    let mut input = encoder.0.stdin.take().ok_or("no FFmpeg input pipe")?;
    let mut write_error = None;
    let checked = |i| {
        let pixels = render(i).map_err(|e| format!("frame {i}: {e}"))?;
        if pixels.len() != size[0] * size[1] {
            return Err(format!("frame {i} has the wrong dimensions"));
        }
        Ok(pixels)
    };
    let n = workers(size, pose_bytes);
    'film: for start in (0..frames).step_by(n) {
        let batch = batch(start..frames.min(start + n), &checked)?;
        for (offset, pixels) in batch.into_iter().enumerate() {
            observe(start + offset, &pixels);
            if let Err(e) = input.write_all(pixels.as_flattened()) {
                write_error = Some(e);
                break 'film;
            }
        }
    }
    drop(input);
    let status = encoder.0.wait().map_err(|e| e.to_string())?;
    if !status.success() {
        let mut log = Vec::new();
        let _ = errors.rewind();
        let _ = errors.take(4096).read_to_end(&mut log);
        return Err(format!(
            "FFmpeg failed ({status}): {}",
            String::from_utf8_lossy(&log).trim()
        ));
    }
    if let Some(e) = write_error {
        return Err(format!("failed to send all frames to FFmpeg: {e}"));
    }
    let bytes = output
        .as_file()
        .metadata()
        .map_err(|e| e.to_string())?
        .len();
    if bytes == 0 {
        return Err("FFmpeg produced an empty MP4".into());
    }
    output
        .persist_noclobber(path)
        .map_err(|e| format!("cannot publish MP4: {}", e.error))?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batches_preserve_timeline_order_and_report_earliest_error() {
        let render = |i| Ok(vec![[i as u8; 4]]);
        let frames = batch(4..8, &render).unwrap();
        assert_eq!(frames, [4, 5, 6, 7].map(|n| vec![[n; 4]]));
        assert_eq!(batch(8..9, &render).unwrap(), [vec![[8; 4]]]);
        let failed = batch(9..12, &|i| Err(format!("failed at {i}")));
        assert_eq!(failed.unwrap_err(), "failed at 9");
        assert_eq!(workers([3840, 2160], 0), 1);
        assert_eq!(workers([160, 90], 512 << 20), 1);
        assert!(workers([160, 90], 128 << 20) <= 2);
    }
}
