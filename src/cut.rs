//! Cutting a recording: reading one back, showing what's in it, and putting the part that's wanted into a file of its own.
//! How a video is taken apart is in `win/film/back.rs`; a GIF is read right here.

use crate::film::{Sink, dots, tones};
use image::{AnimationDecoder, Frames, RgbaImage, codecs::gif::GifDecoder};
use std::{
    cell::RefCell,
    fs::File,
    io::{BufReader, Read},
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError},
    time::{Duration, Instant},
};

/// Less than this can't be kept.
pub const LEAST: Duration = Duration::from_millis(500);

/// A frame, row by row from the top.
#[derive(Clone)]
pub enum Dots {
    /// Four bytes a dot, blue first.
    Plain(Vec<u8>),
    /// As a video keeps them, see `dots::nv12`. Handed on like that, nothing is lost on the way.
    Video(Vec<u8>),
}

pub enum Piece {
    Frame(Dots, Duration),
    /// Left and right in turn, 48,000 of each a second.
    Sound(Vec<i16>, Duration),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct About {
    pub wide: u32,
    pub high: u32,
    pub long: Duration,
    /// Frames a second, about.
    pub rate: u32,
    pub sound: bool,
}

/// A finished recording that's read back.
pub trait Source {
    fn about(&self) -> About;
    /// What comes next is from there, or a little earlier: not every frame can be begun with.
    fn seek(&mut self, to: Duration) -> Result<(), String>;
    fn next(&mut self) -> Result<Option<Piece>, String>;
}

/// The rate that was most likely asked for, as some frames may have been left out.
pub fn rate(measured: f64) -> u32 {
    [15, 30, 60, 120].into_iter().find(|rate| measured <= f64::from(*rate) + 0.5 && measured > f64::from(*rate) * 0.7).unwrap_or((measured.round() as u32).clamp(1, 240))
}

/// Puts what's between `from` and `to` into the sink and finishes it. `go_on` hears how many percent are done, and can end it.
/// Gives back the first frame.
pub fn keep(source: &mut dyn Source, mut sink: Box<dyn Sink>, from: Duration, to: Duration, go_on: &mut dyn FnMut(u32) -> bool) -> Result<RgbaImage, String> {
    let about = source.about();
    let long = to.saturating_sub(from);
    // One that comes this soon after the start is the first, or there would be one that nobody can see before it.
    let soon = from + Duration::from_secs(1) / (2 * about.rate.max(1));
    let mut before = None;
    let mut first = None;
    let mut put = |sink: &mut dyn Sink, dots: Dots, at: Duration| -> Result<(), String> {
        if first.is_none() {
            first = Some(small(&dots, (about.wide, about.high), (about.wide, about.high)));
        }
        match dots {
            Dots::Video(dots) if sink.ready(&dots, at)? => Ok(()),
            Dots::Video(dots) => sink.frame(&dots::from_nv12(&dots, about.wide as usize, about.high as usize), at),
            Dots::Plain(dots) => sink.frame(&dots, at),
        }
    };
    let (low, high) = (tones::pairs(from), tones::pairs(to));
    let (mut begun, mut seen, mut heard, mut next) = (false, false, !about.sound, 0);
    source.seek(from)?;
    while !(seen && heard) {
        match source.next()? {
            None => break,
            Some(Piece::Frame(dots, at)) if at <= soon => before = Some(dots),
            Some(Piece::Frame(dots, at)) => {
                let rest = if begun {
                    Some(dots)
                } else {
                    // What was on the screen when it starts.
                    let (one, rest) = match before.take() {
                        Some(before) => (before, Some(dots)),
                        None => (dots, None),
                    };
                    put(&mut *sink, one, Duration::ZERO)?;
                    begun = true;
                    rest
                };
                if at >= to {
                    seen = true;
                    // Its sound never comes this much later.
                    heard |= at > to + Duration::from_secs(3);
                } else if let Some(dots) = rest {
                    put(&mut *sink, dots, at - from)?;
                    if !go_on(((at - from).as_secs_f64() / long.as_secs_f64() * 100.0) as u32) {
                        return Err(CALLED_OFF.into());
                    }
                }
            }
            Some(Piece::Sound(samples, at)) => {
                let start = tones::pairs(at);
                let end = start + samples.len() as u64 / 2;
                heard |= end >= high;
                let (a, b) = (start.max(low), end.min(high));
                if a < b {
                    let part = &samples[(a - start) as usize * 2..(b - start) as usize * 2];
                    // Rounding could leave a gap of one between two pieces, and that can be heard.
                    let place = if (a - low).abs_diff(next) <= 2 { next } else { a - low };
                    next = place + (b - a);
                    sink.sound(part, tones::lasts(place))?;
                }
            }
        }
    }
    if let (false, Some(before)) = (begun, before.take()) {
        put(&mut *sink, before, Duration::ZERO)?;
    }
    let first = first.ok_or("There’s nothing in that part")?;
    sink.finish(long)?;
    Ok(first)
}

/// What's said when it was ended on purpose.
pub const CALLED_OFF: &str = "It was called off";

/// A smaller picture of a frame, no bigger than `most`.
fn small(dots: &Dots, (wide, high): (u32, u32), most: (u32, u32)) -> RgbaImage {
    let part = (f64::from(most.0) / f64::from(wide)).min(f64::from(most.1) / f64::from(high)).min(1.0);
    let to = |many: u32| ((f64::from(many) * part).round() as u32).max(1);
    let (w, h) = (wide as usize, high as usize);
    let dot = |x: usize, y: usize| -> [i32; 3] {
        match dots {
            Dots::Plain(all) => {
                let at = (y * w + x) * 4;
                [all[at + 2], all[at + 1], all[at]].map(i32::from)
            }
            Dots::Video(all) => {
                let two = w * h + y / 2 * w + x / 2 * 2;
                dots::seen(all[y * w + x], all[two], all[two + 1]).map(i32::from)
            }
        }
    };
    // A few dots of each part are as good as all of them at this size.
    let each = ((1.0 / part).ceil() as usize).clamp(1, 4);
    RgbaImage::from_fn(to(wide), to(high), |x, y| {
        let place = |at: u32, step: usize, whole: usize| ((f64::from(at) + (step as f64 + 0.5) / each as f64) / part) as usize % whole.max(1);
        let mut sum = [0; 3];
        for (down, across) in (0..each).flat_map(|down| (0..each).map(move |across| (down, across))) {
            let one = dot(place(x, across, w).min(w - 1), place(y, down, h).min(h - 1));
            (0..3).for_each(|c| sum[c] += one[c]);
        }
        let all = (each * each) as i32;
        let [r, g, b] = sum.map(|c| ((c + all / 2) / all) as u8);
        image::Rgba([r, g, b, 255])
    })
}

// ---------------------------------------------------------------- showing what's in it

pub enum Order {
    /// What's there at that moment.
    Peek(Duration),
    /// From here to there, as fast as it is, without its sound.
    Play(Duration, Duration),
    /// Nothing moves any more.
    Still,
}

pub enum Seen {
    About(About),
    /// One of the small pictures side by side.
    Strip(usize, RgbaImage),
    Frame(RgbaImage, Duration),
    /// It played to the end.
    Over,
    Wrong(String),
}

/// How a preview is wanted: the most a frame and one of the small ones may be, and how many of those there are.
#[derive(Clone, Copy)]
pub struct Wish {
    pub frame: (u32, u32),
    pub strip: (u32, u32),
    pub many: usize,
}

/// Goes through a source, one frame ahead of what's shown, as only the next one says how long this one is there.
struct Walk<'s> {
    source: &'s mut dyn Source,
    now: Option<(Dots, Duration)>,
    ahead: Option<(Dots, Duration)>,
}

impl Walk<'_> {
    fn step(&mut self) -> Result<bool, String> {
        let next = loop {
            match self.source.next()? {
                Some(Piece::Frame(dots, at)) => break Some((dots, at)),
                Some(Piece::Sound(..)) => {}
                None => break None,
            }
        };
        let more = next.is_some();
        if let Some(ahead) = std::mem::replace(&mut self.ahead, next) {
            self.now = Some(ahead);
        }
        Ok(more)
    }

    /// Stops halfway if there's something more urgent, and then shows how far it got.
    fn go(&mut self, to: Duration, hurry: &dyn Fn() -> bool) -> Result<(), String> {
        // Whole pictures are five seconds apart. Nearer than that, going on is quicker than beginning anew.
        let near = self.now.as_ref().is_some_and(|(_, now)| *now <= to && to - *now < Duration::from_secs(5));
        if !near {
            self.source.seek(to)?;
            (self.now, self.ahead) = (None, None);
            self.step()?;
        }
        while self.ahead.as_ref().is_some_and(|(_, ahead)| *ahead <= to || self.now.is_none()) {
            if !self.step()? || (self.now.is_some() && hurry()) {
                break;
            }
        }
        Ok(())
    }
}

/// Does what's ordered until nobody can order anything any more. Whatever was ordered last counts.
pub fn show(source: &mut dyn Source, wish: Wish, orders: &Receiver<Order>, tell: &dyn Fn(Seen)) {
    let about = source.about();
    let size = (about.wide, about.high);
    tell(Seen::About(about));
    let waiting = RefCell::new(None);
    let over = RefCell::new(false);
    let hurry = || {
        loop {
            match orders.try_recv() {
                Ok(order) => *waiting.borrow_mut() = Some(order),
                Err(TryRecvError::Empty) => return waiting.borrow().is_some() || *over.borrow(),
                Err(TryRecvError::Disconnected) => {
                    *over.borrow_mut() = true;
                    return true;
                }
            }
        }
    };
    let mut walk = Walk { source, now: None, ahead: None };
    let mut strip = 0;
    let mut work = || -> Result<bool, String> {
        hurry();
        if *over.borrow() {
            return Ok(false);
        }
        let order = waiting.borrow_mut().take();
        match order {
            Some(Order::Peek(to)) => {
                walk.go(to, &hurry)?;
                if let Some((dots, _)) = &walk.now {
                    tell(Seen::Frame(small(dots, size, wish.frame), to));
                }
            }
            Some(Order::Play(from, to)) => {
                walk.go(from, &hurry)?;
                let begun = Instant::now();
                let mut last = None;
                while !hurry() {
                    let Some((dots, at)) = &walk.now else { break };
                    let at = (*at).max(from);
                    if at >= to {
                        break;
                    }
                    let due = at - from;
                    while begun.elapsed() < due && !hurry() {
                        std::thread::sleep((due.saturating_sub(begun.elapsed())).min(Duration::from_millis(15)));
                    }
                    // Late ones are left out, and more than thirty a second nobody needs here.
                    let late = begun.elapsed().saturating_sub(due) > Duration::from_millis(100);
                    if !late && last.is_none_or(|last: Duration| due.saturating_sub(last) >= Duration::from_millis(30)) {
                        last = Some(due);
                        tell(Seen::Frame(small(dots, size, wish.frame), at));
                    }
                    let ends = walk.ahead.is_none();
                    if ends {
                        break;
                    }
                    walk.step()?;
                }
                // The last frame stays until the end.
                while !hurry() && begun.elapsed() < to.saturating_sub(from) {
                    std::thread::sleep(Duration::from_millis(15));
                }
                if waiting.borrow().is_none() {
                    tell(Seen::Over);
                }
            }
            Some(Order::Still) => {}
            None if strip < wish.many => {
                let at = about.long.mul_f64((strip as f64 + 0.5) / wish.many as f64);
                walk.go(at, &hurry)?;
                if waiting.borrow().is_none() && let Some((dots, _)) = &walk.now {
                    tell(Seen::Strip(strip, small(dots, size, wish.strip)));
                    strip += 1;
                }
            }
            None => match orders.recv_timeout(Duration::from_secs(3600)) {
                Ok(order) => *waiting.borrow_mut() = Some(order),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ok(false),
            },
        }
        Ok(true)
    };
    loop {
        match work() {
            Ok(true) => {}
            Ok(false) => return,
            Err(why) => return tell(Seen::Wrong(why)),
        }
    }
}

// ---------------------------------------------------------------- a GIF

pub struct Gif {
    file: PathBuf,
    about: About,
    frames: Option<Frames<'static>>,
    at: Duration,
}

fn broken<E>(_: E) -> String {
    "That recording can’t be read".into()
}

impl Gif {
    pub fn open(file: &Path) -> Result<Self, String> {
        let bytes = File::open(file).map_err(|_| "That recording isn’t there any more")?;
        let (wide, high, frames, long) = measure(BufReader::new(bytes)).ok_or("That recording can’t be read")?;
        let about = About { wide, high, long, rate: rate(f64::from(frames) / long.as_secs_f64().max(0.01)), sound: false };
        Ok(Self { file: file.into(), about, frames: None, at: Duration::ZERO })
    }
}

/// How big it is, how many frames there are, and how long all of them take, without unpacking any.
fn measure(mut from: impl Read) -> Option<(u32, u32, u32, Duration)> {
    fn take<const MANY: usize>(from: &mut impl Read) -> Option<[u8; MANY]> {
        let mut bytes = [0; MANY];
        from.read_exact(&mut bytes).ok()?;
        Some(bytes)
    }
    fn skip(from: &mut impl Read, many: u64) -> Option<()> {
        (std::io::copy(&mut from.take(many), &mut std::io::sink()).ok()? == many).then_some(())
    }
    fn blocks(from: &mut impl Read) -> Option<()> {
        loop {
            match take::<1>(from)?[0] {
                0 => return Some(()),
                many => skip(from, many.into())?,
            }
        }
    }
    let colours = |flags: u8| if flags & 128 != 0 { 3 << (u64::from(flags & 7) + 1) } else { 0 };
    let head = take::<13>(&mut from)?;
    if &head[..3] != b"GIF" {
        return None;
    }
    let two = |at: usize| u32::from(u16::from_le_bytes([head[at], head[at + 1]]));
    skip(&mut from, colours(head[10]))?;
    let (mut frames, mut long) = (0, 0u64);
    loop {
        match take::<1>(&mut from).map(|[kind]| kind) {
            Some(0x21) => {
                if take::<1>(&mut from)?[0] == 0xF9 {
                    let about = take::<5>(&mut from)?;
                    long += u64::from(u16::from_le_bytes([about[2], about[3]]));
                }
                blocks(&mut from)?;
            }
            Some(0x2C) => {
                frames += 1;
                let own = colours(take::<9>(&mut from)?[8]);
                skip(&mut from, own + 1)?;
                blocks(&mut from)?;
            }
            _ => break,
        }
    }
    (frames > 0 && two(6) > 0 && two(8) > 0).then(|| (two(6), two(8), frames, Duration::from_millis(long * 10)))
}

impl Source for Gif {
    fn about(&self) -> About {
        self.about
    }

    fn seek(&mut self, _: Duration) -> Result<(), String> {
        // Each frame only says what's different from the one before.
        let decoder = GifDecoder::new(BufReader::new(File::open(&self.file).map_err(broken)?)).map_err(broken)?;
        (self.frames, self.at) = (Some(decoder.into_frames()), Duration::ZERO);
        Ok(())
    }

    fn next(&mut self) -> Result<Option<Piece>, String> {
        if self.frames.is_none() {
            self.seek(Duration::ZERO)?;
        }
        let Some(frame) = self.frames.as_mut().and_then(Iterator::next) else { return Ok(None) };
        let frame = frame.map_err(broken)?;
        let at = self.at;
        self.at += Duration::from(frame.delay());
        let mut dots = frame.into_buffer().into_raw();
        dots.as_chunks_mut::<4>().0.iter_mut().for_each(|dot| dot.swap(0, 2));
        Ok(Some(Piece::Frame(Dots::Plain(dots), at)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{film::clock::place, gif::GifSink};
    use std::sync::{Arc, Mutex, mpsc};

    /// Ten a second for four seconds, each in its own grey, with sound that counts.
    struct Made { at: u64, sound: bool, seeks: usize }

    const MADE: About = About { wide: 4, high: 2, long: Duration::from_secs(4), rate: 10, sound: true };

    fn grey(at: u64) -> u8 {
        (at * 6) as u8
    }

    impl Source for Made {
        fn about(&self) -> About {
            MADE
        }
        fn seek(&mut self, to: Duration) -> Result<(), String> {
            self.seeks += 1;
            // Only every twentieth can be begun with.
            (self.at, self.sound) = (to.as_millis() as u64 / 100 / 20 * 20, false);
            Ok(())
        }
        fn next(&mut self) -> Result<Option<Piece>, String> {
            if self.at >= 40 {
                return Ok(None);
            }
            let at = place(self.at, 10);
            self.sound ^= true;
            if self.sound {
                return Ok(Some(Piece::Frame(Dots::Plain(vec![grey(self.at); 32]), at)));
            }
            self.at += 1;
            Ok(Some(Piece::Sound((0..4800).flat_map(|n| [((tones::pairs(at) + n) % 30_000) as i16; 2]).collect(), at)))
        }
    }

    #[derive(Default, Clone)]
    struct Kept(Arc<Mutex<(Vec<(u8, Duration)>, Vec<i16>, Duration)>>);

    impl Sink for Kept {
        fn frame(&mut self, dots: &[u8], at: Duration) -> Result<(), String> {
            self.0.lock().unwrap().0.push((dots[0], at));
            Ok(())
        }
        fn sound(&mut self, samples: &[i16], at: Duration) -> Result<(), String> {
            let mut all = self.0.lock().unwrap();
            assert_eq!(tones::pairs(at) as usize * 2, all.1.len(), "no gap and nothing twice");
            all.1.extend(samples);
            Ok(())
        }
        fn finish(self: Box<Self>, long: Duration) -> Result<(), String> {
            self.0.lock().unwrap().2 = long;
            Ok(())
        }
    }

    #[test]
    fn only_the_part_that_was_chosen_is_kept_and_it_starts_at_nought() {
        let ms = Duration::from_millis;
        for (from, to, first, last) in [(ms(0), ms(4000), 0, 39), (ms(1000), ms(2000), 10, 19), (ms(1040), ms(1960), 10, 19), (ms(2990), ms(4000), 30, 39), (ms(3920), ms(4000), 39, 39)] {
            let kept = Kept::default();
            let mut told = Vec::new();
            let picture = keep(&mut Made { at: 0, sound: false, seeks: 0 }, Box::new(kept.clone()), from, to, &mut |part| { told.push(part); true }).unwrap();
            let (frames, sound, long) = &*kept.0.lock().unwrap();
            assert_eq!((frames[0], frames.last().unwrap().0), ((grey(first), Duration::ZERO), grey(last)), "{from:?}");
            assert_eq!((frames.len() as u64, *long), (last - first + 1, to - from));
            assert!(frames.windows(2).all(|two| two[0].1 < two[1].1) && told.is_sorted() && told.iter().all(|part| *part <= 100));
            assert_eq!(picture.get_pixel(0, 0).0[0], grey(first));
            // The sound begins and ends with it, to the sample.
            assert_eq!(sound.len() as u64 / 2, tones::pairs(to) - tones::pairs(from));
            assert!(sound.iter().step_by(2).enumerate().all(|(n, is)| *is == ((tones::pairs(from) + n as u64) % 30_000) as i16));
        }
    }

    #[test]
    fn it_can_be_called_off() {
        let mut many = 0;
        let end = keep(&mut Made { at: 0, sound: false, seeks: 0 }, Box::new(Kept::default()), Duration::ZERO, MADE.long, &mut |_| { many += 1; many < 5 });
        assert_eq!((end.unwrap_err().as_str(), many), (CALLED_OFF, 5));
    }

    #[test]
    fn looking_shows_the_right_frames_and_the_newest_order_counts() {
        let (order, orders) = mpsc::channel();
        let (tell, seen) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let mut source = Made { at: 0, sound: false, seeks: 0 };
            show(&mut source, Wish { frame: (4, 4), strip: (2, 2), many: 4 }, &orders, &|seen| _ = tell.send(seen));
            source.seeks
        });
        let next = || seen.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(matches!(next(), Seen::About(MADE)));
        for (at, frame) in [(0, 5), (1, 15), (2, 25), (3, 35)] {
            let Seen::Strip(which, picture) = next() else { panic!("a small one should come") };
            assert_eq!((which, picture.dimensions(), picture.get_pixel(0, 0).0[0]), (at, (2, 1), grey(frame)));
        }
        for (at, frame) in [(1234, 12), (90, 0), (3999, 39), (4000, 39), (0, 0)] {
            order.send(Order::Peek(Duration::from_millis(at))).unwrap();
            let Seen::Frame(picture, to) = next() else { panic!("a frame should come") };
            assert_eq!((picture.get_pixel(0, 0).0[0], to), (grey(frame), Duration::from_millis(at)));
        }
        // It plays as long as it is, and says when it's over.
        let begun = Instant::now();
        order.send(Order::Play(Duration::from_millis(1000), Duration::from_millis(1500))).unwrap();
        let mut played = Vec::new();
        while let Seen::Frame(picture, _) = next() {
            played.push(picture.get_pixel(0, 0).0[0]);
        }
        assert!(played[0] == grey(10) && *played.last().unwrap() == grey(14) && begun.elapsed() >= Duration::from_millis(490), "{played:?}");
        // Something else ends it, and nobody listening ends all of it.
        order.send(Order::Play(Duration::ZERO, MADE.long)).unwrap();
        order.send(Order::Still).unwrap();
        drop(order);
        assert!(thread.join().unwrap() < 10);
        assert!(begun.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn a_gif_is_cut_and_nothing_of_the_rest_is_in_it() {
        let folder = std::env::temp_dir().join(format!("snap-cut-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (whole, part) = (folder.join("whole.gif"), folder.join("part.gif"));
        let mut sink = GifSink::new(&whole, 40, 30, 100).unwrap();
        let colour = |at: u64| [(at * 9) as u8, 200 - (at * 5) as u8, 90, 255];
        for at in 0..20 {
            // Half of it stays, so that the file only has the other half of each.
            let dots: Vec<u8> = (0..40 * 30).flat_map(|n| if n % 40 < 20 { [10, 20, 30, 255] } else { colour(at) }).collect();
            sink.frame(&dots, place(at, 10)).unwrap();
        }
        Box::new(sink).finish(Duration::from_secs(2)).unwrap();
        let mut source = Gif::open(&whole).unwrap();
        assert_eq!(source.about(), About { wide: 40, high: 30, long: Duration::from_secs(2), rate: 10, sound: false });
        let first = keep(&mut source, Box::new(GifSink::new(&part, 40, 30, 100).unwrap()), Duration::from_millis(540), Duration::from_millis(1200), &mut |_| true).unwrap();
        assert_eq!((first.get_pixel(0, 0).0, first.get_pixel(39, 0).0), ([30, 20, 10, 255], { let [b, g, r, a] = colour(5); [r, g, b, a] }));
        let mut again = Gif::open(&part).unwrap();
        assert_eq!(again.about().long, Duration::from_millis(660));
        let mut frames = Vec::new();
        while let Some(Piece::Frame(Dots::Plain(dots), at)) = again.next().unwrap() {
            assert_eq!(dots[..4], [10, 20, 30, 255]);
            frames.push((dots[39 * 4], at.as_millis()));
        }
        assert_eq!(frames, [(45, 0), (54, 60), (63, 160), (72, 260), (81, 360), (90, 460), (99, 560)]);
        // On Windows a folder only goes once nothing in it is open.
        drop((source, again));
        assert!(Gif::open(&folder.join("nothing.gif")).is_err());
        std::fs::write(&whole, b"GIF89a broken").unwrap();
        assert!(Gif::open(&whole).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_rate_is_the_one_that_was_asked_for() {
        assert_eq!([29.4, 30.0, 58.0, 60.0, 14.9, 10.0, 20.0, 25.0, 119.0, 0.2].map(rate), [30, 30, 60, 60, 15, 10, 20, 30, 120, 1]);
    }

    #[test]
    fn a_frame_of_a_video_keeps_its_colours_when_its_shown() {
        let (wide, high) = (8, 4);
        let dots: Vec<u8> = [40u8, 90, 200, 255].repeat(wide * high);
        let mut video = vec![0; wide * high * 3 / 2];
        dots::nv12(&dots, wide, high, &mut video);
        let near = |is: &[u8], was: [u8; 3]| is.iter().zip(was).all(|(is, was)| is.abs_diff(was) <= 3);
        assert!(near(&small(&Dots::Video(video.clone()), (8, 4), (4, 4)).get_pixel(1, 1).0[..3], [200, 90, 40]));
        assert!(dots::from_nv12(&video, wide, high).as_chunks::<4>().0.iter().all(|dot| near(&dot[..3], [40, 90, 200])));
    }
}
