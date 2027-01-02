//! Videos are made by FFmpeg, which nearly every desktop has or can install. Frames go to it as they come, the sound is kept beside them
//! and joined at the end.

use super::*;
use crate::film::{
    dots::{finest, nv12},
    tones::pairs,
};
use std::{
    fs::File,
    io::{BufWriter, Seek, SeekFrom},
    process::{Child, ChildStdin, Command},
};

pub const MISSING: &str = "Install “ffmpeg” to record videos";

fn with_end(file: &Path, end: &str) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(end);
    name.into()
}

/// The best of what this FFmpeg can do, and how it's told how fine it should be.
fn encoder(quality: u32) -> Option<&'static [String]> {
    static FOUND: std::sync::OnceLock<Option<&'static str>> = std::sync::OnceLock::new();
    static HOW: Mutex<Vec<(u32, &'static [String])>> = Mutex::new(Vec::new());
    let found = (*FOUND.get_or_init(|| {
        let said = Command::new("ffmpeg").args(["-hide_banner", "-encoders"]).stderr(Stdio::null()).output().ok()?;
        let all = String::from_utf8_lossy(&said.stdout).into_owned();
        ["libx264", "libopenh264", "mpeg4"].into_iter().find(|name| all.split_whitespace().any(|word| word == *name))
    }))?;
    let mut how = lock(&HOW);
    if let Some((_, had)) = how.iter().find(|(had, _)| *had == quality) {
        return Some(had);
    }
    let fine = finest(quality).to_string();
    let all: Vec<&str> = match found {
        "libx264" => vec!["-c:v", found, "-preset", "veryfast", "-crf", &fine],
        "libopenh264" => vec!["-c:v", found, "-rc_mode", "quality", "-qmin", "10", "-qmax", &fine],
        _ => vec!["-c:v", found, "-q:v", "3"],
    };
    let all: &'static [String] = Vec::leak(all.into_iter().map(str::to_owned).collect());
    how.push((quality, all));
    Some(all)
}

pub struct Mp4 {
    file: PathBuf,
    /// The frames alone, and the sound as it came, until both are one.
    seen: PathBuf,
    heard: Option<(BufWriter<File>, PathBuf, u64)>,
    child: Child,
    to: Option<BufWriter<ChildStdin>>,
    size: (usize, usize),
    rate: u32,
    /// The last frame, and how many were written.
    last: Vec<u8>,
    many: u64,
}

impl Mp4 {
    pub fn new(file: &Path, (wide, high): (u32, u32), rate: u32, quality: u32, sound: bool) -> Result<Self, String> {
        let how = encoder(quality).ok_or(MISSING)?;
        let seen = with_end(file, ".video");
        let heard = if sound {
            let path = with_end(file, ".sound");
            Some((BufWriter::new(File::create(&path).map_err(|e| format!("The file couldn’t be made: {e}"))?), path, 0))
        } else {
            None
        };
        let mut child = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-f", "rawvideo", "-pix_fmt", "nv12", "-color_range", "tv", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709"])
            .args(["-s", &format!("{wide}x{high}"), "-r", &rate.to_string(), "-i", "pipe:0", "-an"])
            .args(how)
            .args(["-g", &(rate * 2).to_string(), "-pix_fmt", "yuv420p", "-color_range", "tv", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-movflags", "+faststart", "-f", "mp4"])
            .arg(&seen)
            .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped())
            .spawn().map_err(|_| MISSING)?;
        let to = child.stdin.take().map(|to| BufWriter::with_capacity(1 << 20, to));
        Ok(Self { file: file.to_owned(), seen, heard, child, to, size: (wide as usize, high as usize), rate, last: Vec::new(), many: 0 })
    }

    /// What FFmpeg said went wrong.
    fn why(&mut self) -> String {
        drop(self.to.take());
        let mut said = String::new();
        let _ = self.child.stderr.take().map(|mut from| from.read_to_string(&mut said));
        let _ = self.child.wait();
        format!("The video couldn’t be written. {}", said.lines().last().unwrap_or_default()).trim().into()
    }

    /// The last frame, until this is the next one's place.
    fn fill(&mut self, upto: u64) -> Result<(), String> {
        while self.many < upto && !self.last.is_empty() {
            if self.to.as_mut().is_none_or(|to| to.write_all(&self.last).is_err()) {
                return Err(self.why());
            }
            self.many += 1;
        }
        Ok(())
    }

    fn put(&mut self, at: Duration, make: impl FnOnce(&mut Vec<u8>)) -> Result<(), String> {
        self.fill(number(at, self.rate))?;
        make(&mut self.last);
        let next = self.many + 1;
        self.fill(next)
    }

    fn join(&mut self, heard: Option<&Path>) -> Result<(), String> {
        let Some(heard) = heard else { return std::fs::rename(&self.seen, &self.file).map_err(|e| format!("The video couldn’t be kept: {e}")) };
        let said = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-i"]).arg(&self.seen)
            .args(["-f", "s16le", "-ar", "48000", "-ac", "2", "-i"]).arg(heard)
            .args(["-map", "0:v", "-map", "1:a", "-c:v", "copy", "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart", "-f", "mp4"]).arg(&self.file)
            .stdout(Stdio::null()).output().map_err(|_| MISSING)?;
        if said.status.success() { Ok(()) } else { Err(format!("The sound couldn’t be joined with the video. {}", String::from_utf8_lossy(&said.stderr).lines().last().unwrap_or_default())) }
    }
}

impl Sink for Mp4 {
    fn frame(&mut self, dots: &[u8], at: Duration) -> Result<(), String> {
        let (wide, high) = self.size;
        self.put(at, |last| {
            last.resize(wide * high * 3 / 2, 0);
            nv12(dots, wide, high, last);
        })
    }

    fn ready(&mut self, dots: &[u8], at: Duration) -> Result<bool, String> {
        if dots.len() != self.size.0 * self.size.1 * 3 / 2 {
            return Ok(false);
        }
        self.put(at, |last| {
            last.clear();
            last.extend_from_slice(dots);
        }).map(|()| true)
    }

    fn again(&mut self, at: Duration) -> Result<bool, String> {
        self.put(at, |_| {}).map(|()| true)
    }

    fn sound(&mut self, samples: &[i16], at: Duration) -> Result<(), String> {
        let Some((to, _, wrote)) = &mut self.heard else { return Ok(()) };
        let place = pairs(at);
        let mut go = || {
            // One more or less comes from rounding.
            if place.abs_diff(*wrote) > 1 {
                to.seek(SeekFrom::Start(place * 4))?;
                *wrote = place;
            }
            *wrote += samples.len() as u64 / 2;
            samples.iter().try_for_each(|one| to.write_all(&one.to_le_bytes()))
        };
        go().map_err(|e: std::io::Error| format!("The sound couldn’t be written: {e}"))
    }

    fn finish(mut self: Box<Self>, long: Duration) -> Result<(), String> {
        self.fill(number(long, self.rate))?;
        if self.to.take().is_some_and(|mut to| to.flush().is_err()) || !self.child.wait().is_ok_and(|how| how.success()) {
            return Err(self.why());
        }
        let heard = match &mut self.heard {
            Some((to, path, _)) => {
                to.flush().and_then(|()| to.get_ref().set_len(pairs(long) * 4)).map_err(|e| format!("The sound couldn’t be written: {e}"))?;
                Some(path.clone())
            }
            None => None,
        };
        self.join(heard.as_deref())
    }
}

impl Drop for Mp4 {
    fn drop(&mut self) {
        drop(self.to.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.seen);
        if let Some((_, path, _)) = &self.heard {
            let _ = std::fs::remove_file(path);
        }
    }
}
