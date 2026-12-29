//! Puts frames and sound into an MP4 with Windows' own Media Foundation.
//! Some editions of Windows come without it, so it's looked for when it's needed: Snap has to start there too.

use super::*;
use crate::film::{
    Sink,
    dots::{Spend, bits, nv12},
    tones::{RATE, lasts},
};
use std::{sync::OnceLock, time::Instant};
use windows::{
    Win32::{
        Media::MediaFoundation::*,
        System::Variant::{VT_UI4, VT_UI8},
    },
    core::{Error, GUID, HRESULT, HSTRING, Interface, PCWSTR, Result as Done},
};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};

type Raw = *mut std::ffi::c_void;
type Make = unsafe extern "system" fn(*mut Raw) -> HRESULT;

/// What's used of `mfplat.dll` and `mfreadwrite.dll`.
struct Parts {
    start: unsafe extern "system" fn(u32, u32) -> HRESULT,
    stop: unsafe extern "system" fn() -> HRESULT,
    attributes: unsafe extern "system" fn(*mut Raw, u32) -> HRESULT,
    kind: Make,
    sample: Make,
    memory: unsafe extern "system" fn(u32, *mut Raw) -> HRESULT,
    file: unsafe extern "system" fn(MF_FILE_ACCESSMODE, MF_FILE_OPENMODE, MF_FILE_FLAGS, PCWSTR, *mut Raw) -> HRESULT,
    writer: unsafe extern "system" fn(PCWSTR, Raw, Raw, *mut Raw) -> HRESULT,
    reader: unsafe extern "system" fn(PCWSTR, Raw, *mut Raw) -> HRESULT,
}

fn parts() -> Option<&'static Parts> {
    static PARTS: OnceLock<Option<Parts>> = OnceLock::new();
    let find = || unsafe {
        let load = |name: &str| Some(LoadLibraryExW(super::wide(name).as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32)).filter(|library| !library.is_null());
        let (platform, files) = (load("mfplat.dll")?, load("mfreadwrite.dll")?);
        // Each has the shape that Microsoft's headers give it.
        macro_rules! part {
            ($library:expr, $name:literal) => {
                std::mem::transmute::<unsafe extern "system" fn() -> isize, _>(GetProcAddress($library, $name.as_ptr().cast())?)
            };
        }
        Some(Parts {
            start: part!(platform, c"MFStartup"),
            stop: part!(platform, c"MFShutdown"),
            attributes: part!(platform, c"MFCreateAttributes"),
            kind: part!(platform, c"MFCreateMediaType"),
            sample: part!(platform, c"MFCreateSample"),
            memory: part!(platform, c"MFCreateMemoryBuffer"),
            file: part!(platform, c"MFCreateFile"),
            writer: part!(files, c"MFCreateSinkWriterFromURL"),
            reader: part!(files, c"MFCreateSourceReaderFromURL"),
        })
    };
    PARTS.get_or_init(find).as_ref()
}

fn made<T: Interface>(make: impl FnOnce(*mut Raw) -> HRESULT) -> Done<T> {
    let mut raw = null_mut();
    make(&mut raw).ok()?;
    if raw.is_null() { Err(Error::empty()) } else { Ok(unsafe { T::from_raw(raw) }) }
}

/// For as long as it's there, Media Foundation is on.
pub(super) struct On(&'static Parts);

impl On {
    pub(super) fn new() -> Result<Self, String> {
        let parts = parts().ok_or("This Windows comes without its video parts. Add the Media Feature Pack in Windows’ settings, under Optional features.")?;
        unsafe { (parts.start)(MF_VERSION, MFSTARTUP_LITE) }.ok().map_err(|e| say(&e))?;
        Ok(Self(parts))
    }

    fn attributes(&self) -> Done<IMFAttributes> {
        made(|to| unsafe { (self.0.attributes)(to, 8) })
    }

    /// What takes a video apart again.
    pub(super) fn reader(&self, file: &Path) -> Done<IMFSourceReader> {
        let name = HSTRING::from(file.as_os_str());
        made(|to| unsafe { (self.0.reader)(PCWSTR(name.as_ptr()), null_mut(), to) })
    }

    pub(super) fn kind(&self, major: &GUID, sub: &GUID) -> Done<IMFMediaType> {
        let kind: IMFMediaType = made(|to| unsafe { (self.0.kind)(to) })?;
        unsafe {
            kind.SetGUID(&MF_MT_MAJOR_TYPE, major)?;
            kind.SetGUID(&MF_MT_SUBTYPE, sub)?;
        }
        Ok(kind)
    }

    /// Memory that `fill` writes into.
    fn memory(&self, long: usize, fill: impl FnOnce(&mut [u8])) -> Done<IMFMediaBuffer> {
        let memory: IMFMediaBuffer = made(|to| unsafe { (self.0.memory)(long as u32, to) })?;
        unsafe {
            let mut at = null_mut();
            memory.Lock(&mut at, None, None)?;
            fill(std::slice::from_raw_parts_mut(at, long));
            memory.Unlock()?;
            memory.SetCurrentLength(long as u32)?;
        }
        Ok(memory)
    }
}

impl Drop for On {
    fn drop(&mut self) {
        let _ = unsafe { (self.0.stop)() };
    }
}

/// What went wrong, in words.
fn say(e: &Error) -> String {
    match e.code().0 as u32 {
        0x8007_0070 | 0x8007_0027 => "The disk is full".into(),
        0x8007_0005 => "Windows doesn’t let Snap write in that folder".into(),
        code => format!("Windows couldn’t make the video ({code:08X})"),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct How { pub wide: u32, pub high: u32, pub rate: u32, pub quality: u32, pub sound: bool, pub spend: Spend }

/// Whether the graphics card made a proper video of this size and rate, once it's been tried.
static TRIED: Mutex<Vec<(How, bool)>> = Mutex::new(Vec::new());

fn hard(how: How) -> Option<bool> {
    TRIED.lock().ok()?.iter().find(|(tried, _)| *tried == how).map(|(_, went)| *went)
}

fn remember(how: How, went: bool) {
    if let Ok(mut tried) = TRIED.lock() {
        tried.retain(|(other, _)| *other != how);
        tried.push((how, went));
    }
}

/// Everything in it goes in this order: the writer first, and Media Foundation itself last.
pub(super) struct Mp4 {
    writer: IMFSinkWriter,
    stream: IMFByteStream,
    video: u32,
    sound: u32,
    how: How,
    /// The graphics card does the work.
    pub hard: bool,
    /// It spends its bits as it was asked to.
    pub heeds: bool,
    /// The newest frame. It's written when it's known how long it's there.
    last: Option<(IMFMediaBuffer, i64)>,
    on: On,
}

// Media Foundation's parts may be used from any thread, and this is only ever used by one at a time.
unsafe impl Send for Mp4 {}

/// What the encoder itself says one of its settings is.
fn told(writer: &IMFSinkWriter, stream: u32, what: &GUID) -> Option<u64> {
    let codec: ICodecAPI = made(|to| unsafe { writer.GetServiceForStream(stream, &GUID::zeroed(), &ICodecAPI::IID, to).into() }).ok()?;
    let value = unsafe { codec.GetValue(what) }.ok()?;
    unsafe {
        let inner = &value.Anonymous.Anonymous;
        match inner.vt {
            VT_UI4 => Some(inner.Anonymous.ulVal.into()),
            VT_UI8 => Some(inner.Anonymous.ullVal),
            _ => None,
        }
    }
}

fn ticks(at: Duration) -> i64 {
    (at.as_nanos() / 100) as i64
}

fn two(high: u32, low: u32) -> u64 {
    u64::from(high) << 32 | u64::from(low)
}

impl Mp4 {
    pub fn new(file: &Path, how: How) -> Result<Self, String> {
        let card = hard(how).unwrap_or_else(|| {
            let went = Self::open(file, how, true).and_then(Self::try_out).is_ok();
            let _ = crate::disk::patiently(|| std::fs::remove_file(file));
            remember(how, went);
            went
        });
        if card && let Ok(ready) = Self::open(file, how, true) {
            return Ok(ready);
        }
        Self::open(file, how, false)
    }

    fn open(file: &Path, how: How, hard: bool) -> Result<Self, String> {
        let on = On::new()?;
        Self::begin(on, file, how, hard).map_err(|e| say(&e))
    }

    fn begin(on: On, file: &Path, how: How, hard: bool) -> Done<Self> {
        unsafe {
            // Given as a stream and with its kind, as the name ends in something that Windows doesn't know.
            let name = HSTRING::from(file.as_os_str());
            let stream: IMFByteStream = made(|to| (on.0.file)(MF_ACCESSMODE_READWRITE, MF_OPENMODE_DELETE_IF_EXIST, MF_FILEFLAGS_NONE, PCWSTR(name.as_ptr()), to))?;
            let about = on.attributes()?;
            about.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
            about.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, u32::from(hard))?;
            // It would hold up the frames until there's sound to go with them. What's waiting is counted here instead.
            about.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
            let writer: IMFSinkWriter = made(|to| (on.0.writer)(PCWSTR::null(), stream.as_raw(), about.as_raw(), to))?;

            let picture = |sub: &GUID| -> Done<IMFMediaType> {
                let kind = on.kind(&MFMediaType_Video, sub)?;
                kind.SetUINT64(&MF_MT_FRAME_SIZE, two(how.wide, how.high))?;
                kind.SetUINT64(&MF_MT_FRAME_RATE, two(how.rate, 1))?;
                kind.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, two(1, 1))?;
                kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                kind.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
                kind.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
                kind.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
                kind.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
                Ok(kind)
            };
            let out = picture(&MFVideoFormat_H264)?;
            out.SetUINT32(&MF_MT_AVG_BITRATE, bits(how.wide, how.high, how.rate, how.quality))?;
            out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
            let video = writer.AddStream(&out)?;
            let into = picture(&MFVideoFormat_NV12)?;
            into.SetUINT32(&MF_MT_DEFAULT_STRIDE, how.wide)?;
            into.SetUINT32(&MF_MT_SAMPLE_SIZE, how.wide * how.high * 3 / 2)?;
            into.SetUINT32(&MF_MT_FIXED_SIZE_SAMPLES, 1)?;
            into.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
            let wish = on.attributes()?;
            let mode = if matches!(how.spend, Spend::Even(_)) { eAVEncCommonRateControlMode_Quality } else { eAVEncCommonRateControlMode_UnconstrainedVBR };
            wish.SetUINT32(&CODECAPI_AVEncCommonRateControlMode, mode.0 as u32)?;
            // A whole picture every five seconds, so that a player can jump about in it. On a still screen those are nearly all there is
            // in the file: with one every two seconds it was almost three times as big.
            wish.SetUINT32(&CODECAPI_AVEncMPVGOPSize, how.rate * 5)?;
            // How fine it gets comes last, so that an encoder that won't have it can still be asked for the rest.
            let fine = match how.spend {
                Spend::All => None,
                Spend::Floor(step) => {
                    wish.SetUINT32(&CODECAPI_AVEncVideoMinQP, step)?;
                    Some(&CODECAPI_AVEncVideoMinQP)
                }
                Spend::Even(step) => {
                    wish.SetUINT64(&CODECAPI_AVEncVideoEncodeQP, step.into())?;
                    Some(&CODECAPI_AVEncVideoEncodeQP)
                }
            };
            if writer.SetInputMediaType(video, &into, &wish).is_err() {
                if let Some(fine) = fine {
                    wish.DeleteItem(fine)?;
                }
                if writer.SetInputMediaType(video, &into, &wish).is_err() {
                    writer.SetInputMediaType(video, &into, None)?;
                }
            }

            let heeds = match how.spend {
                Spend::All => true,
                Spend::Floor(step) => told(&writer, video, &CODECAPI_AVEncVideoMinQP) == Some(step.into()),
                Spend::Even(_) => told(&writer, video, &CODECAPI_AVEncCommonRateControlMode) == Some(eAVEncCommonRateControlMode_Quality.0 as u64),
            };

            let mut sound = 0;
            if how.sound {
                let tone = |sub: &GUID, block: u32, each: u32| -> Done<IMFMediaType> {
                    let kind = on.kind(&MFMediaType_Audio, sub)?;
                    kind.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                    kind.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE)?;
                    kind.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
                    kind.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, block)?;
                    kind.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, each)?;
                    Ok(kind)
                };
                let out = tone(&MFAudioFormat_AAC, 1, 24_000)?;
                out.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0)?;
                sound = writer.AddStream(&out)?;
                let into = tone(&MFAudioFormat_PCM, 4, RATE * 4)?;
                into.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
                writer.SetInputMediaType(sound, &into, None)?;
            }
            writer.BeginWriting()?;
            Ok(Self { writer, stream, video, sound, how, hard, heeds, last: None, on })
        }
    }

    /// A few grey frames, to see if the graphics card is up to it. Nothing's lost yet if it isn't.
    fn try_out(mut self) -> Result<(), String> {
        let grey = vec![0x80; self.how.wide as usize * self.how.high as usize * 4];
        let rate = self.how.rate;
        let each = |at| crate::film::clock::place(at, rate);
        for at in 0..8 {
            self.frame(&grey, each(at))?;
        }
        let long = each(8);
        if self.how.sound {
            self.sound(&vec![0; crate::film::tones::pairs(long) as usize * 2], Duration::ZERO)?;
        }
        Box::new(self).finish(long)
    }

    /// Waits until one more frame may go to Windows, which takes more than it can get done. False if nothing moves.
    ///
    /// The writer itself is asked how far it is. Samples that say so themselves (MFCreateTrackedSample) would be the usual way,
    /// but with them now and then a video ended the whole program in Windows' own parts, while the file was written.
    fn one_more(&self) -> bool {
        // Enough for any card, and never more than about a quarter of a gigabyte.
        let most = ((256 << 20) / (self.how.wide as usize * self.how.high as usize * 3 / 2).max(1)).clamp(12, 32) as u64;
        let (mut seen, mut since) = (None, Instant::now());
        loop {
            let mut is = MF_SINK_WRITER_STATISTICS { cb: size_of::<MF_SINK_WRITER_STATISTICS>() as u32, ..Default::default() };
            if unsafe { self.writer.GetStatistics(self.video, &mut is) }.is_err() {
                return false;
            }
            if is.qwNumSamplesReceived.saturating_sub(is.qwNumSamplesEncoded) < most {
                return true;
            }
            if seen != Some(is.qwNumSamplesEncoded) {
                (seen, since) = (Some(is.qwNumSamplesEncoded), Instant::now());
            } else if since.elapsed() > Duration::from_secs(10) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Writes the newest frame, now that it's known until when it's there.
    fn pass(&mut self, until: i64) -> Result<(), String> {
        let Some((memory, at)) = self.last.take() else { return Ok(()) };
        if !self.one_more() {
            remember(self.how, false);
            return Err("Windows got stuck making the video".into());
        }
        let write = || -> Done<()> {
            unsafe {
                let sample: IMFSample = made(|to| (self.on.0.sample)(to))?;
                sample.AddBuffer(&memory)?;
                sample.SetSampleTime(at)?;
                sample.SetSampleDuration((until - at).max(1))?;
                self.writer.WriteSample(self.video, &sample)
            }
        };
        write().map_err(|e| self.failed(&e))
    }

    fn failed(&self, e: &Error) -> String {
        // The next recording is made without the graphics card, unless it was the disk.
        let said = say(e);
        if self.hard && !said.contains("disk") {
            remember(self.how, false);
        }
        said
    }
}

impl Sink for Mp4 {
    fn ready(&mut self, dots: &[u8], at: Duration) -> Result<bool, String> {
        let long = self.how.wide as usize * self.how.high as usize * 3 / 2;
        if dots.len() != long {
            return Err("That frame has the wrong size".into());
        }
        self.pass(ticks(at))?;
        let memory = self.on.memory(long, |out| out.copy_from_slice(dots)).map_err(|e| self.failed(&e))?;
        self.last = Some((memory, ticks(at)));
        Ok(true)
    }

    fn frame(&mut self, dots: &[u8], at: Duration) -> Result<(), String> {
        let (wide, high) = (self.how.wide as usize, self.how.high as usize);
        if dots.len() < wide * high * 4 {
            return Err("That frame is too small".into());
        }
        self.pass(ticks(at))?;
        let memory = self.on.memory(wide * high * 3 / 2, |out| nv12(&dots[..wide * high * 4], wide, high, out)).map_err(|e| self.failed(&e))?;
        self.last = Some((memory, ticks(at)));
        Ok(())
    }

    fn again(&mut self, at: Duration) -> Result<bool, String> {
        let Some((memory, _)) = self.last.clone() else { return Ok(false) };
        self.pass(ticks(at))?;
        // Nobody writes into it any more, so it can be in the file twice.
        self.last = Some((memory, ticks(at)));
        Ok(true)
    }

    fn sound(&mut self, samples: &[i16], at: Duration) -> Result<(), String> {
        if !self.how.sound || samples.len() < 2 {
            return Ok(());
        }
        let write = || -> Done<()> {
            let memory = self.on.memory(samples.len() * 2, |out| out.as_chunks_mut::<2>().0.iter_mut().zip(samples).for_each(|(out, one)| *out = one.to_le_bytes()))?;
            unsafe {
                let sample: IMFSample = made(|to| (self.on.0.sample)(to))?;
                sample.AddBuffer(&memory)?;
                sample.SetSampleTime(ticks(at))?;
                sample.SetSampleDuration(ticks(at + lasts(samples.len() as u64 / 2)) - ticks(at))?;
                self.writer.WriteSample(self.sound, &sample)
            }
        };
        write().map_err(|e| self.failed(&e))
    }

    fn finish(mut self: Box<Self>, long: Duration) -> Result<(), String> {
        // If the last frame can't be written any more, what came before still makes a whole file.
        let _ = self.pass(ticks(long));
        unsafe { self.writer.Finalize() }.map_err(|e| self.failed(&e))?;
        let _ = unsafe { self.stream.Close() };
        Ok(())
    }
}
