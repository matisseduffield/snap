//! What the PC plays and what the microphone hears, in time with the frames.

use super::*;
use crate::film::tones::{Kind, Mixer, Shape, Track, lasts, pairs};
use windows::{
    Win32::{Media::Audio::*, System::Com::{CLSCTX_ALL, CoCreateInstance}},
    core::Error,
};

/// The sound comes this much later than the frames, as devices give it in pieces.
const LATE: Duration = Duration::from_millis(200);
/// How often it's looked whether another device is the usual one now.
const LOOK: Duration = Duration::from_secs(1);

/// One device that's being listened to.
struct Ear { client: IAudioClient, capture: IAudioCaptureClient, shape: Shape, name: String }

impl Drop for Ear {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

/// The device that's the usual one right now, and its name.
fn usual(all: &IMMDeviceEnumerator, mic: bool) -> windows::core::Result<(IMMDevice, String)> {
    unsafe {
        let device = all.GetDefaultAudioEndpoint(if mic { eCapture } else { eRender }, eConsole)?;
        let id = device.GetId()?;
        let name = id.to_string().unwrap_or_default();
        CoTaskMemFree(id.0.cast());
        Ok((device, name))
    }
}

/// How it gives its sound.
unsafe fn shape(about: *const WAVEFORMATEX) -> Option<Shape> {
    const PLAIN: u32 = 1;
    const FLOAT: u32 = 3;
    const MORE: u32 = 0xFFFE;
    let form = unsafe { about.read_unaligned() };
    let (mut tag, mut mask) = (u32::from(form.wFormatTag), 0);
    if tag == MORE && usize::from(form.cbSize) >= size_of::<WAVEFORMATEXTENSIBLE>() - size_of::<WAVEFORMATEX>() {
        let more = unsafe { about.cast::<WAVEFORMATEXTENSIBLE>().read_unaligned() };
        let kind = more.SubFormat;
        (tag, mask) = (kind.data1, more.dwChannelMask);
    }
    let kind = match (tag, form.wBitsPerSample) {
        (FLOAT, 32) => Kind::Float,
        (PLAIN, 16) => Kind::Whole16,
        (PLAIN, 24) => Kind::Whole24,
        (PLAIN, 32) => Kind::Whole32,
        _ => return None,
    };
    let shape = Shape::new(kind, form.nSamplesPerSec, form.nChannels.into(), mask)?;
    (shape.block() == usize::from(form.nBlockAlign)).then_some(shape)
}

impl Ear {
    fn open(all: &IMMDeviceEnumerator, mic: bool) -> windows::core::Result<Self> {
        unsafe {
            let (device, name) = usual(all, mic)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let about = client.GetMixFormat()?;
            let shape = shape(about);
            // Two seconds of room, so that nothing's lost when the PC is busy.
            let how = if mic { 0 } else { AUDCLNT_STREAMFLAGS_LOOPBACK };
            let ready = client.Initialize(AUDCLNT_SHAREMODE_SHARED, how, 20_000_000, 0, about, None);
            CoTaskMemFree(about.cast());
            ready?;
            let shape = shape.ok_or_else(Error::empty)?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Self { client, capture, shape, name })
        }
    }

    /// Everything it has by now goes on the track, each piece where the clock says it belongs.
    fn hear(&self, clock: &Mutex<Clock>, track: &mut Track, mute: bool) -> windows::core::Result<()> {
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut many, mut flags, mut when) = (null_mut(), 0, 0, 0);
                self.capture.GetBuffer(&mut data, &mut many, &mut flags, None, Some(&mut when))?;
                let is = |flag: _AUDCLNT_BUFFERFLAGS| flags & flag.0 as u32 != 0;
                let new = if mute || is(AUDCLNT_BUFFERFLAGS_SILENT) || data.is_null() { vec![[0.0; 2]; many as usize] } else { self.shape.read(std::slice::from_raw_parts(data, many as usize * self.shape.block())) };
                self.capture.ReleaseBuffer(many)?;
                let now = now();
                let long = Duration::from_secs_f64(f64::from(many) / f64::from(self.shape.rate));
                let then = Duration::from_nanos(when.saturating_mul(100));
                let sure = !is(AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR) && then <= now + Duration::from_millis(100) && now.saturating_sub(then) < Duration::from_secs(5);
                let mut clock = lock(clock);
                clock.look(now);
                // What's from before the start or from a pause is left out.
                if let Some(at) = clock.at(if sure { then } else { now.saturating_sub(long) }) {
                    track.put(sure.then(|| at.as_secs_f64() * f64::from(RATE)), &new);
                }
            }
            Ok(())
        }
    }
}

/// One of the two things that can be heard.
struct Source { mic: bool, ear: Option<Ear>, looked: Option<Duration>, ever: bool, why: Option<Error> }

impl Source {
    /// Opens the usual device, or changes to it if it's another one by now.
    fn look(&mut self, all: &IMMDeviceEnumerator, track: &mut Track) {
        self.looked = Some(now());
        if let Some(ear) = &self.ear {
            match usual(all, self.mic) {
                Ok((_, name)) if name != ear.name => self.ear = None,
                _ => return,
            }
        }
        match Ear::open(all, self.mic) {
            Ok(ear) => {
                track.device(ear.shape.rate);
                (self.ear, self.ever) = (Some(ear), true);
            }
            Err(e) => self.why = Some(e),
        }
    }

    fn but(&self) -> Option<&'static str> {
        const DENIED: i32 = 0x8007_0005_u32 as i32;
        match (self.mic, &self.why) {
            _ if self.ever => None,
            (true, Some(why)) if why.code().0 == DENIED => Some("Windows doesn’t let Snap use the microphone, so it isn’t on it. You can allow it in Windows’ settings, under Privacy."),
            (true, _) => Some("There was no microphone, so it isn’t on it."),
            (false, _) => Some("What the PC plays couldn’t be heard, so it isn’t on it."),
        }
    }
}

/// Listens until the recording is over. Whatever goes wrong here is silence, never the end of it.
pub(super) fn listen(shared: &Shared, sound: bool, mic: bool, send: &mpsc::Sender<Say>) {
    let _com = Mta::new();
    let all: Option<IMMDeviceEnumerator> = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok();
    let mut sources: Vec<Source> = [(sound, false), (mic, true)].into_iter().filter(|(on, _)| *on).map(|(_, mic)| Source { mic, ear: None, looked: None, ever: false, why: None }).collect();
    let mut mixer = Mixer { tracks: sources.iter().map(|_| Track::new(RATE, 0)).collect(), at: 0 };
    let pass = |mixer: &mut Mixer, to: u64| {
        // In pieces of a second at most.
        while mixer.at < to {
            let at = mixer.at;
            if send.send(Say::Sound(mixer.take(to.min(at + u64::from(RATE))), lasts(at))).is_err() {
                return;
            }
        }
    };
    loop {
        for (source, track) in sources.iter_mut().zip(&mut mixer.tracks) {
            if let Some(all) = &all && source.looked.is_none_or(|then| now().saturating_sub(then) > LOOK) {
                source.look(all, track);
            }
            if source.ear.as_ref().is_some_and(|ear| ear.hear(&shared.clock, track, shared.mute[usize::from(source.mic)].load(Relaxed)).is_err()) {
                // Pulled out, or taken away by something else. Looked for again very soon.
                (source.ear, source.looked) = (None, Some(now().saturating_sub(LOOK - Duration::from_millis(100))));
            }
        }
        if shared.thrown.load(Relaxed) {
            return;
        }
        if let Some((long, when)) = *lock(&shared.ended) {
            if now().saturating_sub(when) >= LATE {
                pass(&mut mixer, pairs(long));
                lock(&shared.but).extend(sources.iter().filter_map(Source::but));
                return;
            }
        } else {
            let long = lock(&shared.clock).so_far(now());
            pass(&mut mixer, pairs(long.saturating_sub(LATE)));
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}
