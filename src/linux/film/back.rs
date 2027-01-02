//! Reading a video back, to cut it: FFmpeg takes it apart, one line for the frames and one for the sound.

use super::*;
use crate::{
    cut::{Dots, Piece, rate},
    film::tones::{RATE, lasts},
};
use std::process::{Child, ChildStdout, Command};

/// Gone with whoever asked for it.
struct Line { child: Child, from: ChildStdout }

impl Line {
    fn open(what: &mut Command) -> Result<Self, String> {
        let mut child = what.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| mp4::MISSING)?;
        let from = child.stdout.take().ok_or(mp4::MISSING)?;
        Ok(Self { child, from })
    }

    /// As much as there is, up to all of `into`.
    fn read(&mut self, into: &mut [u8]) -> usize {
        let mut many = 0;
        while many < into.len() {
            match self.from.read(&mut into[many..]) {
                Ok(0) | Err(_) => break,
                Ok(more) => many += more,
            }
        }
        many
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub struct Back {
    file: PathBuf,
    about: About,
    frames: Option<Line>,
    sound: Option<Line>,
    /// How many of each came since `from`.
    from: Duration,
    seen: u64,
    heard: u64,
}

impl Back {
    pub fn open(file: &Path) -> Result<Self, String> {
        const ODD: &str = "That isn’t a video Snap can read";
        let said = Command::new("ffprobe").args(["-v", "error", "-show_entries", "stream=codec_type,width,height,avg_frame_rate:format=duration", "-of", "json"]).arg(file).stderr(Stdio::null()).output().map_err(|_| mp4::MISSING)?;
        let all: serde_json::Value = serde_json::from_slice(&said.stdout).map_err(|_| ODD)?;
        let streams = all["streams"].as_array().ok_or(ODD)?;
        let of = |kind: &str| streams.iter().find(|one| one["codec_type"] == kind);
        let seen = of("video").ok_or(ODD)?;
        let size = |name: &str| seen[name].as_u64().filter(|many| (2..=16384).contains(many)).map(|many| many as u32 & !1).ok_or(ODD);
        let measured = seen["avg_frame_rate"].as_str().and_then(|rate| rate.split_once('/')).and_then(|(many, by)| Some(many.parse::<f64>().ok()? / by.parse::<f64>().ok()?)).filter(|rate| rate.is_finite() && *rate > 0.0).unwrap_or(30.0);
        let long = all["format"]["duration"].as_str().and_then(|long| long.parse().ok()).filter(|long: &f64| long.is_finite() && *long > 0.0).ok_or(ODD)?;
        let about = About { wide: size("width")?, high: size("height")?, long: Duration::from_secs_f64(long), rate: rate(measured), sound: of("audio").is_some() };
        let mut one = Self { file: file.to_owned(), about, frames: None, sound: None, from: Duration::ZERO, seen: 0, heard: 0 };
        one.seek(Duration::ZERO)?;
        Ok(one)
    }
}

impl Source for Back {
    fn about(&self) -> About {
        self.about
    }

    fn seek(&mut self, to: Duration) -> Result<(), String> {
        let About { wide, high, rate, sound, long, .. } = self.about;
        // At the start of a frame, or the one that's seen at this moment would be left out.
        let at = number(to.min(long), rate);
        self.from = place(at, rate);
        (self.seen, self.heard) = (0, 0);
        let from = |early: Duration| format!("{:.6}", self.from.saturating_sub(early).as_secs_f64());
        let base = || {
            let mut line = Command::new("ffmpeg");
            line.args(["-hide_banner", "-loglevel", "error", "-nostdin"]);
            line
        };
        let half = Duration::from_secs(1) / (2 * rate.max(1));
        let shape = format!("fps={rate}:start_time=0,scale={wide}:{high}:out_color_matrix=bt709:out_range=tv,format=nv12");
        self.frames = Some(Line::open(base().args(["-ss", &from(half), "-i"]).arg(&self.file).args(["-an", "-vf", &shape, "-f", "rawvideo", "pipe:1"]))?);
        self.sound = if sound { Some(Line::open(base().args(["-ss", &from(Duration::ZERO), "-i"]).arg(&self.file).args(["-vn", "-ac", "2", "-ar", "48000", "-f", "s16le", "pipe:1"]))?) } else { None };
        Ok(())
    }

    fn next(&mut self) -> Result<Option<Piece>, String> {
        let at = |many: u64| self.from + place(many, self.about.rate);
        // Whichever comes first. The sound goes ahead a little, as in a file.
        let sound = self.from + lasts(self.heard);
        if let Some(line) = self.sound.as_mut().filter(|_| self.frames.is_none() || sound <= at(self.seen)) {
            let mut bytes = vec![0; RATE as usize / 25 * 4];
            let many = line.read(&mut bytes) / 4;
            if many > 0 {
                self.heard += many as u64;
                let samples = bytes[..many * 4].chunks_exact(2).map(|two| i16::from_le_bytes([two[0], two[1]])).collect();
                return Ok(Some(Piece::Sound(samples, sound)));
            }
            self.sound = None;
        }
        if let Some(line) = &mut self.frames {
            let mut dots = vec![0; self.about.wide as usize * self.about.high as usize * 3 / 2];
            if line.read(&mut dots) == dots.len() {
                let at = at(self.seen);
                self.seen += 1;
                return Ok(Some(Piece::Frame(Dots::Video(dots), at)));
            }
            self.frames = None;
        }
        if self.sound.is_some() { self.next() } else { Ok(None) }
    }
}
