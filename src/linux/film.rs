//! Recording a part of the screen. One thread looks at the screen, one listens, and one puts what they give into the file.

use super::*;
use crate::film::{
    Made, Reel, Sink,
    clock::{Clock, number, place},
    dots::{RING, Shrink, Size, cover, picture, ring, size},
    hide::{Cover, Found, Hiding},
};
use std::sync::{
    MutexGuard, PoisonError,
    atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
};
use x11rb::protocol::xproto::KeyButMask;

pub(super) mod back;
pub(super) mod mp4;
mod sound;

/// A recording doesn't begin with less room than this, and ends by itself when there's only so much left. The rest is for the end of the file.
const ROOM: u64 = 500 << 20;
const LEFT: u64 = 150 << 20;
/// Frames that wait for the file at once. When all are taken the next is left out, and the time stays right.
const FRAMES: usize = 4;

/// Time by a clock that goes on while the computer sleeps, so that a recording can leave that out.
fn now() -> Duration {
    let mut now = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut now) };
    Duration::new(now.tv_sec as u64, now.tv_nsec as u32)
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Free bytes where this file goes.
fn free(file: &Path) -> Option<u64> {
    popup::around::space(file.parent()?).map(|(free, _)| free)
}

/// What the threads tell the one that writes.
enum Say {
    Frame(Vec<u8>, Duration),
    /// Nothing changed since the last one.
    Again(Duration),
    Sound(Vec<i16>, Duration),
}

/// What all threads know.
#[derive(Default)]
struct Shared {
    clock: Mutex<Clock>,
    /// It's over, or is to be thrown away on top of that.
    halt: AtomicBool,
    thrown: AtomicBool,
    /// How long it became, and when that was known.
    ended: Mutex<Option<(Duration, Duration)>>,
    wrong: Mutex<Option<String>>,
    but: Mutex<Vec<&'static str>>,
    /// Left out for now: what the PC plays, and the microphone.
    mute: [AtomicBool; 2],
    /// Frames that aren't in the file yet.
    waiting: AtomicUsize,
}

impl Shared {
    fn halt(&self) {
        lock(&self.clock).end(now());
        self.halt.store(true, Relaxed);
    }

    /// Ends it, and what there is can be kept.
    fn fail(&self, why: String) {
        lock(&self.wrong).get_or_insert(why);
        self.halt();
    }
}

struct Running {
    shared: Arc<Shared>,
    wanted: Wanted,
    size: Size,
    part: PathBuf,
    over: mpsc::Receiver<Result<RgbaImage, String>>,
    kept: bool,
}

pub(super) fn start(wanted: Wanted) -> Result<Box<dyn Rolling>, String> {
    let (area, asked) = (wanted.area, now());
    if area.wide() < 2 || area.high() < 2 {
        return Err("That’s too small to record".into());
    }
    if is_wayland() {
        return Err("Recording needs an X11 session for now, this is Wayland".into());
    }
    let x = X::new()?;
    if !x.screens().iter().any(|screen| !screen.meet(area).is_empty()) {
        return Err("That part isn’t on a screen".into());
    }
    let mut name = wanted.to.file_name().ok_or("That isn’t a file name")?.to_owned();
    name.push(".part");
    let part = wanted.to.with_file_name(name);
    if let Some(folder) = wanted.to.parent() {
        std::fs::create_dir_all(folder).map_err(|e| format!("The folder couldn’t be made: {e}"))?;
    }
    if free(&wanted.to).is_some_and(|free| free < ROOM) {
        return Err("There’s too little room on the disk to record: it takes at least 500 MB".into());
    }
    let size = size(wanted.reel, area.wide() as u32, area.high() as u32, wanted.scale);
    let wanted = Wanted { rate: wanted.rate.clamp(1, 240), area: Box2::new(area.left, area.top, area.left + size.from.0 as i32, area.top + size.from.1 as i32), ..wanted };

    let shared = Arc::new(Shared::default());
    if size.less {
        lock(&shared.but).push("It was too big for a video, so it was made smaller.");
    }
    let (send, heard) = mpsc::channel();
    let (give, empty) = mpsc::channel();
    let (last, over) = mpsc::channel();
    // From here on, giving up also stops the threads and removes the file.
    let running = Running { shared: shared.clone(), wanted: wanted.clone(), size, part: part.clone(), over, kept: false };
    // Waits until the thread says that it's ready, or why it isn't.
    let begin = |run: Box<dyn FnOnce(mpsc::Sender<Result<(), String>>) + Send>| {
        let (tell, ready) = mpsc::channel();
        std::thread::spawn(move || run(tell));
        ready.recv().unwrap_or_else(|_| Err("The recording couldn’t be started".into()))
    };
    let (common, about) = (shared.clone(), wanted.clone());
    begin(Box::new(move |tell| {
        let _ = last.send(write(&common, &about, size, &part, &tell, &heard, &give));
    }))?;
    // It listens a little before the first frame, as devices take a moment to open.
    let (common, about, frames) = (shared.clone(), wanted.clone(), send.clone());
    if wanted.reel == Reel::Video && (wanted.sound || wanted.mic) {
        std::thread::spawn(move || sound::listen(&shared, wanted.sound, wanted.mic, &send));
    } else {
        drop(send);
    }
    std::thread::sleep((asked + wanted.wait).saturating_sub(now()));
    begin(Box::new(move |tell| watch(&x, &common, &about, &tell, &frames, &empty)))?;
    Ok(Box::new(running))
}

/// Looks at the screen until it's over, and says so once the first frame is there.
fn watch(x: &X, shared: &Shared, wanted: &Wanted, tell: &mpsc::Sender<Result<(), String>>, send: &mpsc::Sender<Say>, empty: &mpsc::Receiver<Vec<u8>>) {
    let area = wanted.area;
    let (mut secrets, mut hiding) = (Secrets::default(), Hiding::default());
    let mut find = || if wanted.hide_secrets { hiding.look(now(), secrets.find(x, area)) } else { Cover::Parts(Vec::new()) };
    // Looked for before the first frame as well as after it, as one could have been there until just now.
    find();
    let (mut before, mut fresh) = (Vec::new(), Vec::new());
    if let Err(why) = x.dots(area, &mut before) {
        let _ = tell.send(Err(why));
        return;
    }
    let (mut clicks, mut down) = (Vec::<((i32, i32), Duration)>::new(), [true; 3]);
    let mut spare: Vec<Vec<u8>> = vec![Vec::new(); FRAMES];
    // What was drawn on the last frame, and whether the screen has changed since.
    let (mut drawn, mut stale) = (None, true);
    let (mut next, mut last) = (0, None);
    let mut room = now();
    lock(&shared.clock).start(room);
    let _ = tell.send(Ok(()));

    while !shared.halt.load(Relaxed) {
        let time = now();
        let (long, paused) = {
            let mut clock = lock(&shared.clock);
            (clock.so_far(time), clock.paused())
        };
        let due = place(next, wanted.rate);
        if paused || long < due {
            std::thread::sleep(if paused { Duration::from_millis(10) } else { (due - long).min(Duration::from_millis(50)) });
            continue;
        }
        // Those that it's too late for are left out.
        let frame = number(long, wanted.rate).max(next);
        next = frame + 1;
        let at = place(frame, wanted.rate);
        if time.saturating_sub(room) > Duration::from_secs(1) {
            room = time;
            if free(&wanted.to).is_some_and(|free| free < LEFT) {
                shared.fail("The disk is nearly full, so the recording stopped".into());
                break;
            }
        }

        // A part that can't be read for a moment, as while the screens change, stays as it was.
        if x.dots(area, &mut fresh).is_ok() && fresh != before {
            std::mem::swap(&mut fresh, &mut before);
            stale = true;
        }
        let covered = find();
        let pointer = x.pointer();
        if wanted.clicks && let Some(((x, y), held)) = pointer {
            for (was, key) in down.iter_mut().zip([KeyButMask::BUTTON1, KeyButMask::BUTTON3, KeyButMask::BUTTON2]) {
                let is = u16::from(held) & u16::from(key) != 0;
                if is && !*was {
                    clicks.push(((x - area.left, y - area.top), at));
                }
                *was = is;
            }
            clicks.retain(|(_, since)| at.saturating_sub(*since) < RING);
        }
        let shown = pointer.map(|(at, _)| at).filter(|(x, y)| wanted.pointer && area.holds(*x, *y));
        while let Ok(back) = empty.try_recv() {
            spare.push(back);
        }
        // While it can't be told what may be seen, the last frame stays. If there's none yet it's all covered.
        let parts = match covered {
            Cover::Parts(parts) => parts.into_iter().map(|part| part.moved(-area.left, -area.top)).collect(),
            Cover::All if last.is_none() => vec![Box2::new(0, 0, area.wide(), area.high())],
            Cover::All => {
                say_again(shared, send, at, &mut last);
                continue;
            }
        };
        let draws = (parts, shown, !clicks.is_empty());
        if !stale && clicks.is_empty() && drawn.as_ref() == Some(&draws) {
            say_again(shared, send, at, &mut last);
            continue;
        }
        stale = true;
        let Some(mut dots) = spare.pop() else { continue };
        dots.clear();
        dots.extend_from_slice(&before);
        cover(&mut dots, area.wide() as u32, &draws.0);
        for (place, since) in &clicks {
            ring(&mut dots, area.wide() as u32, *place, at.saturating_sub(*since));
        }
        if shown.is_some() {
            x.draw_pointer(&mut dots, area);
        }
        shared.waiting.fetch_add(1, Relaxed);
        if send.send(Say::Frame(dots, at)).is_err() {
            break;
        }
        (stale, drawn, last) = (false, Some(draws), Some(at));
    }
    shared.halt();
    let long = lock(&shared.clock).long(now());
    let least = last.map_or(Duration::ZERO, |last| last + place(1, wanted.rate));
    *lock(&shared.ended) = Some((long.max(least), now()));
}

/// The last frame once more, unless the file is behind already.
fn say_again(shared: &Shared, send: &mpsc::Sender<Say>, at: Duration, last: &mut Option<Duration>) {
    if shared.waiting.load(Relaxed) < FRAMES * 2 {
        shared.waiting.fetch_add(1, Relaxed);
        let _ = send.send(Say::Again(at));
        *last = Some(at);
    }
}

/// Makes the file, and puts everything into it until nobody has anything to say any more. Gives back the first frame.
fn write(shared: &Shared, wanted: &Wanted, size: Size, part: &Path, tell: &mpsc::Sender<Result<(), String>>, heard: &mpsc::Receiver<Say>, give: &mpsc::Sender<Vec<u8>>) -> Result<RgbaImage, String> {
    let (wide, high) = size.to;
    let made = match wanted.reel {
        Reel::Video => mp4_sink(part, (wide, high), wanted.rate, wanted.quality, wanted.sound || wanted.mic),
        Reel::Gif => crate::gif::GifSink::new(part, wide, high, wanted.quality).map(|sink| Box::new(sink) as Box<dyn Sink>),
    };
    let mut sink = match made {
        Ok(sink) => sink,
        Err(why) => {
            let _ = std::fs::remove_file(part);
            let _ = tell.send(Err(why.clone()));
            return Err(why);
        }
    };
    let _ = tell.send(Ok(()));
    let mut shrink = (size.from != size.to).then(|| Shrink::new(size.from, size.to));
    let (mut small, mut first, mut end) = (Vec::new(), None, Duration::ZERO);
    for said in heard {
        if shared.thrown.load(Relaxed) {
            break;
        }
        let went = match said {
            Say::Frame(new, at) => {
                if let Some(shrink) = &mut shrink {
                    shrink.run(&new, &mut small);
                    let _ = give.send(new);
                } else {
                    // The one before is free again.
                    let _ = give.send(std::mem::replace(&mut small, new));
                }
                shared.waiting.fetch_sub(1, Relaxed);
                first = first.or_else(|| picture(&small, wide, high));
                end = at + place(1, wanted.rate);
                sink.frame(&small, at)
            }
            Say::Again(at) => {
                shared.waiting.fetch_sub(1, Relaxed);
                end = at + place(1, wanted.rate);
                sink.again(at).and_then(|done| if done { Ok(()) } else { sink.frame(&small, at) })
            }
            Say::Sound(samples, at) => sink.sound(&samples, at),
        };
        if let Err(why) = went {
            shared.fail(why);
            break;
        }
    }
    if shared.thrown.load(Relaxed) {
        drop(sink);
        let _ = crate::disk::patiently(|| std::fs::remove_file(part));
        return Err("It was thrown away".into());
    }
    let long = lock(&shared.ended).map_or(end, |(long, _)| long.max(end));
    let done = sink.finish(long).and_then(|()| first.ok_or("Nothing was recorded".into()));
    if done.is_err() || shared.thrown.load(Relaxed) {
        let _ = crate::disk::patiently(|| std::fs::remove_file(part));
    }
    done
}

/// A video file that frames and sound can be put into.
pub fn mp4_sink(file: &Path, size: (u32, u32), rate: u32, quality: u32, sound: bool) -> Result<Box<dyn Sink>, String> {
    Ok(Box::new(mp4::Mp4::new(file, size, rate, quality, sound)?))
}

/// Finds the windows that must not be seen, for every frame. What they're called is remembered, and what can't be told counts as secret.
#[derive(Default)]
struct Secrets { names: std::collections::HashMap<u32, bool> }

impl Secrets {
    /// Those on the screens that `area` is on, by their place on the desktop.
    fn find(&mut self, x: &X, area: Box2) -> Option<Found> {
        let (mut panes, mut windows) = (Vec::new(), Vec::new());
        let mut names = std::collections::HashMap::new();
        for one in x.windows()?.into_iter().filter(|one| !one.own) {
            let secret = self.names.get(&one.id).copied().unwrap_or_else(|| one.app.is_empty() || is_secret(&one.app));
            names.insert(one.id, secret);
            if secret {
                windows.push((one.id as isize, one.area));
                panes.push(Pane { area: one.area, app: crate::machine::SECRET[0].into(), ..Default::default() });
            } else if !one.clear && !one.desktop {
                panes.push(Pane { area: one.area, ..Default::default() });
            }
        }
        self.names = names;
        windows.retain(|(_, window)| x.screens().iter().any(|screen| !screen.meet(area).is_empty() && !screen.meet(*window).is_empty()));
        Some(Found { parts: secret_parts(&panes), windows })
    }
}

impl Rolling for Running {
    fn pause(&mut self, on: bool) {
        lock(&self.shared.clock).pause(on, now());
    }

    fn hear(&mut self, sound: bool, mic: bool) {
        for (mute, on) in self.shared.mute.iter().zip([sound, mic]) {
            mute.store(!on, Relaxed);
        }
    }

    fn long(&self) -> Duration {
        lock(&self.shared.clock).so_far(now())
    }

    fn wrong(&self) -> Option<String> {
        lock(&self.shared.wrong).clone()
    }

    fn stop(mut self: Box<Self>) -> Result<Made, String> {
        self.shared.halt();
        let first = self.over.recv().unwrap_or_else(|_| Err("The recording broke off".into()));
        self.kept = true;
        let first = first?;
        let file = self.wanted.to.clone();
        crate::disk::patiently(|| std::fs::rename(&self.part, &file)).map_err(|e| format!("The recording couldn’t get its name, it’s in the same folder with .part behind it: {e}"))?;
        let bytes = std::fs::metadata(&file).map_or(0, |about| about.len());
        let but = lock(&self.shared.but).join(" ");
        let long = lock(&self.shared.ended).map_or(Duration::ZERO, |(long, _)| long);
        Ok(Made { file, wide: self.size.to.0, high: self.size.to.1, long, bytes, first, but: Some(but).filter(|but| !but.is_empty()) })
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if !self.kept {
            self.shared.thrown.store(true, Relaxed);
            self.shared.halt();
            // The file's gone after this, unless something holds it up. Then it goes a little later.
            let _ = self.over.recv_timeout(Duration::from_secs(2));
        }
    }
}
