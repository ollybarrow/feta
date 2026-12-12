use super::ColorImage;
use std::{
    fs::File,
    io::{self, Read, Seek, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{mpsc, Arc},
    thread::{self, JoinHandle},
};
use tempfile::NamedTempFile;

pub(super) const FPS: usize = 30;
pub(super) const FRAMES: usize = FPS * 10;

pub(super) struct Encoder {
    child: Child,
    stderr: File,
    file: Option<NamedTempFile>,
    tx: Option<mpsc::SyncSender<Arc<ColorImage>>>,
    writer: Option<JoinHandle<io::Result<usize>>>,
    pub input: [usize; 2],
    pub output: [usize; 2],
}

fn dimensions([w, h]: [usize; 2]) -> [usize; 2] {
    let width = (w.min(1920) & !1).max(2);
    let height = (h as f64 * width as f64 / w.max(1) as f64 / 2.).round() as usize;
    [width, height.max(1) * 2]
}

impl Encoder {
    pub fn start(dir: &Path, input: [usize; 2]) -> io::Result<Self> {
        let [w, h] = input;
        let [width, height] = dimensions(input);
        let file = NamedTempFile::new_in(dir)?;
        let stderr = tempfile::tempfile()?;
        let child = Command::new("ffmpeg")
            .args(["-nostdin", "-hide_banner", "-loglevel", "error"])
            .args(["-f", "rawvideo", "-pixel_format", "rgba", "-video_size"])
            .arg(format!("{w}x{h}"))
            .args(["-framerate", &FPS.to_string(), "-i", "pipe:0", "-an", "-vf"])
            .arg(format!(
                "scale={width}:{height}:flags=lanczos:out_color_matrix=bt709,setsar=1"
            ))
            .args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "16"])
            .args([
                "-pix_fmt",
                "yuv420p",
                "-colorspace",
                "bt709",
                "-color_primaries",
                "bt709",
                "-color_trc",
                "bt709",
            ])
            .args(["-movflags", "+faststart", "-f", "mp4", "-y"])
            .arg(file.path().canonicalize()?)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(stderr.try_clone()?)
            .spawn()
            .map_err(|err| io::Error::new(err.kind(), format!("Cannot start ffmpeg: {err}")))?;
        let (tx, rx) = mpsc::sync_channel::<Arc<ColorImage>>(1);
        let mut encoder = Self {
            child,
            stderr,
            file: Some(file),
            tx: Some(tx),
            writer: None,
            input,
            output: [width, height],
        };
        let mut stdin = encoder.child.stdin.take().unwrap();
        encoder.writer = Some(thread::Builder::new().spawn(move || {
            let mut written = 0;
            for frame in rx {
                stdin.write_all(bytemuck::cast_slice(&frame.pixels))?;
                written += 1;
            }
            Ok(written)
        })?);
        Ok(encoder)
    }

    // Keep backpressure out of the UI thread. A blocked pipe must still let
    // the viewport process a close event or a capture timeout.
    pub fn push(&mut self, frame: &mut Option<Arc<ColorImage>>) -> Result<bool, String> {
        match self.tx.as_ref().unwrap().try_send(frame.take().unwrap()) {
            Ok(()) => Ok(true),
            Err(mpsc::TrySendError::Full(image)) => {
                *frame = Some(image);
                Ok(false)
            }
            Err(mpsc::TrySendError::Disconnected(_)) => Err(self.error()),
        }
    }

    fn error(&mut self) -> String {
        let mut details = String::new();
        let _ = self.stderr.rewind();
        let _ = Read::by_ref(&mut self.stderr)
            .take(2048)
            .read_to_string(&mut details);
        format!(
            "FFmpeg MP4 encoding failed. Check libx264 support. {}",
            details.trim()
        )
    }

    pub fn finish(&mut self, path: &Path) -> io::Result<bool> {
        self.tx.take();
        let Some(status) = self.child.try_wait()? else {
            return Ok(false);
        };
        if !status.success() {
            return Err(io::Error::other(self.error()));
        }
        if !self.writer.as_ref().unwrap().is_finished() {
            return Ok(false);
        }
        let written = self
            .writer
            .take()
            .unwrap()
            .join()
            .map_err(|_| io::Error::other("MP4 writer stopped"))??;
        let file = self.file.take().unwrap();
        if written != FRAMES || file.as_file().metadata()?.len() == 0 {
            return Err(io::Error::other("Incomplete MP4 export"));
        }
        file.persist_noclobber(path).map_err(|e| e.error)?;
        Ok(true)
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        self.tx.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
