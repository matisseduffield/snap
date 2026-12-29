//! Takes an MP4 apart again with Windows' own Media Foundation, for cutting it.

use super::{mp4::On, *};
use crate::cut::{About, Dots, Piece, Source, rate};
use windows::{
    Win32::{
        Media::MediaFoundation::*,
        System::{Com::StructuredStorage::PROPVARIANT, Variant::VT_UI8},
    },
    core::{Error, GUID, Result as Done},
};

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const SOUND: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;

/// Where the dots are in what the decoder gives: whole blocks of 16, of which not all are meant to be seen.
#[derive(Clone, Copy, Default)]
struct Shape { row: usize, rows: usize, left: usize, top: usize }

pub struct Back {
    reader: IMFSourceReader,
    about: About,
    shape: Shape,
    /// Which stream is which, and which of them are over.
    video: u32,
    over: [bool; 2],
    _on: On,
    _com: Mta,
}

fn say(e: &Error) -> String {
    format!("That recording can’t be read ({:08X})", e.code().0)
}

impl Back {
    pub fn open(file: &Path) -> Result<Self, String> {
        if !file.is_file() {
            return Err("That recording isn’t there any more".into());
        }
        let com = Mta::new();
        let on = On::new()?;
        Self::begin(on, com, file).map_err(|e| say(&e))
    }

    fn begin(on: On, com: Mta, file: &Path) -> Done<Self> {
        unsafe {
            let reader = on.reader(file)?;
            let is = reader.GetNativeMediaType(VIDEO, 0)?;
            let two = |both: u64| ((both >> 32) as u32, both as u32);
            let (wide, high) = two(is.GetUINT64(&MF_MT_FRAME_SIZE)?);
            let (many, each) = is.GetUINT64(&MF_MT_FRAME_RATE).map_or((30, 1), two);
            reader.SetCurrentMediaType(VIDEO, None, &on.kind(&MFMediaType_Video, &MFVideoFormat_NV12)?)?;
            let sound = reader.GetNativeMediaType(SOUND, 0).is_ok();
            if sound {
                let kind = on.kind(&MFMediaType_Audio, &MFAudioFormat_PCM)?;
                kind.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                kind.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE)?;
                kind.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
                kind.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
                kind.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, RATE * 4)?;
                reader.SetCurrentMediaType(SOUND, None, &kind)?;
            }
            let long = reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)?;
            let inner = &long.Anonymous.Anonymous;
            let long = if inner.vt == VT_UI8 { Duration::from_nanos(inner.Anonymous.uhVal * 100) } else { return Err(Error::empty()) };
            // They're numbered in the order they're in the file.
            let kind = |at: u32| reader.GetCurrentMediaType(at).and_then(|kind| kind.GetGUID(&MF_MT_MAJOR_TYPE)).ok();
            let video = (0..4).find(|at| kind(*at) == Some(MFMediaType_Video)).ok_or_else(Error::empty)?;
            let about = About { wide: wide & !1, high: high & !1, long, rate: rate(f64::from(many) / f64::from(each.max(1))), sound };
            let mut back = Self { reader, about, shape: Shape::default(), video, over: [false, !sound], _on: on, _com: com };
            back.measure()?;
            Ok(back)
        }
    }

    /// The decoder may only know once it has seen the first frame.
    fn measure(&mut self) -> Done<()> {
        let kind = unsafe { self.reader.GetCurrentMediaType(VIDEO)? };
        let size = unsafe { kind.GetUINT64(&MF_MT_FRAME_SIZE)? };
        let (wide, high) = ((size >> 32) as usize, size as u32 as usize);
        let row = unsafe { kind.GetUINT32(&MF_MT_DEFAULT_STRIDE) }.map_or(wide, |row| (row as i32).unsigned_abs() as usize).max(wide);
        let mut part = MFVideoArea::default();
        let bytes = unsafe { std::slice::from_raw_parts_mut((&raw mut part).cast::<u8>(), size_of::<MFVideoArea>()) };
        let (mut left, mut top) = (0, 0);
        if unsafe { kind.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, bytes, None) }.is_ok() {
            (left, top) = (part.OffsetX.value.max(0) as usize & !1, part.OffsetY.value.max(0) as usize & !1);
        }
        self.shape = Shape { row, rows: high, left, top };
        Ok(())
    }

    /// Only what's meant to be seen, row by row without gaps.
    fn frame(&self, sample: &IMFSample) -> Done<Vec<u8>> {
        let (wide, high) = (self.about.wide as usize, self.about.high as usize);
        let Shape { mut row, mut rows, left, top } = self.shape;
        let mut out = Vec::with_capacity(wide * high * 3 / 2);
        lent(sample, |all| {
            if all.len() < row * rows * 3 / 2 {
                // It gave them without the gaps after all.
                (row, rows) = (wide, all.len() * 2 / 3 / wide.max(1));
            }
            if left + wide > row || top + high > rows || all.len() < row * (rows + (top + high).div_ceil(2)) {
                return false;
            }
            for y in top..top + high {
                out.extend_from_slice(&all[y * row + left..][..wide]);
            }
            for y in top / 2..(top + high) / 2 {
                out.extend_from_slice(&all[(rows + y) * row + left..][..wide]);
            }
            true
        })?
        .then_some(out)
        .ok_or_else(Error::empty)
    }
}

fn lent<T>(sample: &IMFSample, work: impl FnOnce(&[u8]) -> T) -> Done<T> {
    unsafe {
        let memory = sample.ConvertToContiguousBuffer()?;
        let (mut at, mut long) = (null_mut(), 0);
        memory.Lock(&mut at, None, Some(&mut long))?;
        let came = work(if at.is_null() { &[] } else { std::slice::from_raw_parts(at, long as usize) });
        memory.Unlock()?;
        Ok(came)
    }
}

impl Source for Back {
    fn about(&self) -> About {
        self.about
    }

    fn seek(&mut self, to: Duration) -> Result<(), String> {
        let to = PROPVARIANT::from((to.min(self.about.long).as_nanos() / 100) as i64);
        unsafe { self.reader.SetCurrentPosition(&GUID::zeroed(), &to) }.map_err(|e| say(&e))?;
        self.over = [false, !self.about.sound];
        Ok(())
    }

    fn next(&mut self) -> Result<Option<Piece>, String> {
        let mut nothing = 0;
        while self.over != [true, true] {
            let (mut stream, mut flags, mut at, mut sample) = (0, 0, 0, None);
            unsafe { self.reader.ReadSample(MF_SOURCE_READER_ANY_STREAM.0 as u32, 0, Some(&mut stream), Some(&mut flags), Some(&mut at), Some(&mut sample)) }.map_err(|e| say(&e))?;
            let is_video = stream == self.video;
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 && is_video {
                self.measure().map_err(|e| say(&e))?;
            }
            if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 {
                return Err("That recording can’t be read".into());
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                self.over[usize::from(!is_video)] = true;
            }
            let Some(sample) = sample else {
                nothing += 1;
                if nothing > 1000 {
                    return Err("That recording can’t be read".into());
                }
                continue;
            };
            let at = Duration::from_nanos(at.max(0) as u64 * 100);
            return if is_video {
                Ok(Some(Piece::Frame(Dots::Video(self.frame(&sample).map_err(|e| say(&e))?), at)))
            } else {
                let samples = lent(&sample, |all| all.as_chunks::<2>().0.iter().map(|two| i16::from_le_bytes(*two)).collect()).map_err(|e| say(&e))?;
                Ok(Some(Piece::Sound(samples, at)))
            };
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{cut::keep, film::tones::pairs};

    /// A video from elsewhere: `SNAP_FILM` is 6 seconds at 30 a second, 642 x 362, whose grey grows by 1 a frame from 40 on, with a tone.
    #[test]
    #[ignore = "needs a video"]
    fn a_video_is_read_back_from_anywhere_in_it() {
        struct Kept(Arc<Mutex<(Vec<(u8, Duration)>, usize, Duration)>>);
        impl Sink for Kept {
            fn frame(&mut self, _: &[u8], _: Duration) -> Result<(), String> {
                Err("it should come as it is".into())
            }
            fn ready(&mut self, dots: &[u8], at: Duration) -> Result<bool, String> {
                assert_eq!(dots.len(), 642 * 362 * 3 / 2);
                // The same everywhere, down to the last row, and without a colour.
                let is = dots[0];
                assert!(dots[..642 * 362].iter().all(|dot| dot.abs_diff(is) <= 2) && dots[642 * 362..].iter().all(|dot| dot.abs_diff(128) <= 2));
                lock(&self.0).0.push((is, at));
                Ok(true)
            }
            fn sound(&mut self, samples: &[i16], at: Duration) -> Result<(), String> {
                let mut all = lock(&self.0);
                assert!((pairs(at) as usize).abs_diff(all.1) <= 2100, "{at:?} after {}", all.1);
                all.1 = pairs(at) as usize + samples.len() / 2;
                Ok(())
            }
            fn finish(self: Box<Self>, long: Duration) -> Result<(), String> {
                lock(&self.0).2 = long;
                Ok(())
            }
        }
        let file = PathBuf::from(std::env::var_os("SNAP_FILM").unwrap());
        let mut back = Back::open(&file).unwrap();
        let about = back.about();
        println!("{about:?}, {} x {} at {}, {}", back.shape.row, back.shape.rows, back.shape.left, back.shape.top);
        assert_eq!((about.wide, about.high, about.rate, about.sound), (642, 362, 30, true));
        assert!((about.long.as_secs_f64() - 6.0).abs() < 0.1);
        for (from, to) in [(0, 6000), (2000, 4000), (1000, 1500), (5200, 6000)] {
            let kept = Arc::new(Mutex::new((Vec::new(), 0, Duration::ZERO)));
            let (from, to) = (Duration::from_millis(from), Duration::from_millis(to));
            let begun = std::time::Instant::now();
            keep(&mut back, Box::new(Kept(kept.clone())), from, to, &mut |_| true).unwrap();
            let kept = lock(&kept);
            println!("{from:?} to {to:?}: {} frames, {:?} to {:?}, sound {}, in {:?}", kept.0.len(), kept.0[0], kept.0.last().unwrap(), kept.1, begun.elapsed());
            let frame = |at: Duration| 40.0 + at.as_secs_f64() * 30.0;
            assert!((f64::from(kept.0[0].0) - frame(from)).abs() <= 2.0);
            assert!((f64::from(kept.0.last().unwrap().0) - frame(to) + 1.0).abs() <= 2.0);
            assert_eq!((kept.0.len() as i64 - ((to - from).as_secs_f64() * 30.0).round() as i64).abs().max(1), 1);
            assert!((kept.1 as i64 - pairs(to - from) as i64).abs() < 2100);
        }
    }
}
