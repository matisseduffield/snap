//! Recordings as a GIF. Each frame holds only the dots that changed, in colours picked for them, so whatever stands still on the screen
//! stands still in the file too. It goes straight to the disk: at most a handful of frames is in memory, however long it gets.
//!
//! One thread compares frames and picks colours, another packs and writes. `frame` waits when they can't keep up.

use crate::film::Sink;
use std::{
    cmp::Reverse,
    fs::File,
    io::{self, BufWriter, Write},
    ops::Range,
    path::Path,
    sync::mpsc::{Receiver, SyncSender, sync_channel},
    thread::JoinHandle,
    time::Duration,
};

/// Browsers slow a frame down when it's shorter than this many hundredths of a second.
const SHORTEST: u64 = 2;
/// The file has no room for a longer one.
const LONGEST: u64 = 65535;
/// One of the 256 is for see-through.
const COLOURS: usize = 255;
/// No colour of the screen, as those are 0xRRGGBB.
const NOTHING: u32 = u32::MAX;

/// What `quality` comes down to.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Care {
    colours: usize,
    /// How far each of red, green and blue may move before a dot counts as changed.
    slack: i32,
    /// From how much of the way between two colours on they're mixed. A half is never.
    mix: f32,
}

impl Care {
    fn of(quality: u32) -> Self {
        let quality = quality.min(100) as usize;
        Self {
            colours: (48 + quality * quality * 207 / 8100).min(COLOURS),
            slack: 90usize.saturating_sub(quality).div_ceil(16) as i32,
            mix: (0.06 + (100 - quality) as f32 * 0.009).min(0.5),
        }
    }
}

enum Work {
    Frame { dots: Vec<u32>, start: u64 },
    /// Where the last frame ends.
    End(u64),
}

/// The changed part of a frame. Each dot is the number of its colour, with `EITHER` if it may as well be see-through.
struct Piece {
    start: u64,
    at: (usize, usize),
    size: (usize, usize),
    dots: Vec<u16>,
    colours: Vec<u32>,
}

const EITHER: u16 = 256;

enum Packed {
    Piece(Piece),
    End(u64),
}

pub struct GifSink {
    many: usize,
    /// The newest frame. It's held back because the next one may come too soon to have both.
    held: Option<(Vec<u32>, u64)>,
    /// Where the one before it starts.
    before: Option<u64>,
    work: Option<SyncSender<Work>>,
    empty: Receiver<Vec<u32>>,
    painter: Option<JoinHandle<()>>,
    writer: Option<JoinHandle<Result<(), String>>>,
}

fn failed(e: io::Error) -> String {
    format!("Couldn’t save the recording: {e}")
}

/// The nearest hundredth of a second. Always counted from the start, so that rounding never adds up.
fn hundredths(at: Duration) -> u64 {
    ((at.as_micros() + 5_000) / 10_000) as u64
}

impl GifSink {
    /// `quality` is a percentage. From 90 on, everything that changes is in the file.
    pub fn new(file: &Path, wide: u32, high: u32, quality: u32) -> Result<Self, String> {
        let (Ok(across), Ok(down)) = (u16::try_from(wide), u16::try_from(high)) else {
            return Err("That’s too big for a GIF: it can be 65,535 dots wide and high at most.".into());
        };
        if across == 0 || down == 0 {
            return Err("There’s nothing to record: the area is empty.".into());
        }
        let out = BufWriter::with_capacity(1 << 18, File::create(file).map_err(failed)?);
        let (wide, high) = (usize::from(across), usize::from(down));
        let (work, works) = sync_channel(1);
        let (packed, pieces) = sync_channel(1);
        let (back, empty) = sync_channel(4);
        let named = |name: &str| std::thread::Builder::new().name(name.into());
        let painter = named("gif colours").spawn(move || {
            let mut canvas = Canvas::new(wide, high, Care::of(quality));
            for one in works {
                let next = match one {
                    Work::Frame { dots, start } => {
                        let piece = canvas.piece(&dots, start);
                        let _ = back.try_send(dots);
                        piece.map(Packed::Piece)
                    }
                    Work::End(end) => Some(Packed::End(end)),
                };
                if next.is_some_and(|next| packed.send(next).is_err()) {
                    return;
                }
            }
        });
        let writer = named("gif file").spawn(move || write(out, (across, down), &pieces));
        Ok(Self {
            many: wide * high,
            held: None,
            before: None,
            work: Some(work),
            empty,
            painter: Some(painter.map_err(failed)?),
            writer: Some(writer.map_err(failed)?),
        })
    }

    /// Hands it on, or says why the file went wrong.
    fn send(&mut self, work: Work) -> Result<(), String> {
        match &self.work {
            Some(way) if way.send(work).is_ok() => Ok(()),
            _ => self.close().and(Err("Couldn’t save the recording: it stopped halfway.".into())),
        }
    }

    /// Waits for both threads, after which nothing has the file open any more.
    fn close(&mut self) -> Result<(), String> {
        self.work = None;
        let painted = self.painter.take().is_none_or(|painter| painter.join().is_ok());
        let written = self.writer.take().map_or(Ok(Ok(())), JoinHandle::join);
        match written {
            Ok(Err(e)) => Err(e),
            Ok(Ok(())) if painted => Ok(()),
            _ => Err("Couldn’t save the recording: something went wrong while making the GIF.".into()),
        }
    }
}

impl Sink for GifSink {
    fn frame(&mut self, dots: &[u8], at: Duration) -> Result<(), String> {
        if dots.len() != self.many * 4 {
            return Err("Couldn’t save the recording: a frame has the wrong size.".into());
        }
        // Whenever the first one came, that's where the recording starts.
        let mut start = if self.held.is_none() { 0 } else { hundredths(at) };
        let mut room = match self.held.take() {
            Some((old, begun)) if start < begun + SHORTEST => {
                start = begun;
                old
            }
            Some((old, begun)) => {
                self.send(Work::Frame { dots: old, start: begun })?;
                self.before = Some(begun);
                self.empty.try_recv().unwrap_or_default()
            }
            None => Vec::new(),
        };
        room.clear();
        room.extend(dots.as_chunks::<4>().0.iter().map(|dot| u32::from_le_bytes(*dot) & 0xFF_FFFF));
        self.held = Some((room, start));
        Ok(())
    }

    fn finish(mut self: Box<Self>, long: Duration) -> Result<(), String> {
        let Some((dots, begun)) = self.held.take() else {
            self.close()?;
            return Err("There’s nothing to save: not a single frame was recorded.".into());
        };
        let end = hundredths(long);
        // The last one may have come just before the end, and then starts a little early.
        let start = begun.min(end.saturating_sub(SHORTEST)).max(self.before.map_or(0, |before| before + SHORTEST));
        self.send(Work::Frame { dots, start })?;
        self.send(Work::End(end.max(start + SHORTEST)))?;
        self.close()
    }
}

impl Drop for GifSink {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

// ---- What changed ----

/// What the one who looks at the GIF sees by now.
struct Canvas {
    wide: usize,
    care: Care,
    /// The colour each dot really had when it was last drawn. Comparing with that keeps small changes from adding up unseen.
    real: Vec<u32>,
    /// The colour it was given.
    shown: Vec<u32>,
    tally: Tally,
    /// For frames with more colours than fit. It's kept for as long as it does well, as with new ones everything would look a little different.
    many: Mapper,
    /// For frames whose colours all fit.
    few: Mapper,
    plain: Plain,
}

impl Canvas {
    fn new(wide: usize, high: usize, care: Care) -> Self {
        let mapper = || Mapper::new(care.mix);
        Self { wide, care, real: vec![NOTHING; wide * high], shown: vec![NOTHING; wide * high], tally: Tally::new(), many: mapper(), few: mapper(), plain: Plain::new() }
    }

    /// Nothing if it looks the same as the one before.
    fn piece(&mut self, dots: &[u32], start: u64) -> Option<Piece> {
        let (wide, slack) = (self.wide, self.care.slack);
        self.tally.clear();
        let mut around: Option<(Range<usize>, Range<usize>)> = None;
        for (y, (new, old)) in dots.chunks_exact(wide).zip(self.real.chunks_exact(wide)).enumerate() {
            let shown = &self.shown[y * wide..];
            if new == old {
                continue;
            }
            let (mut first, mut last) = (wide, 0);
            let mut x = 0;
            while x < wide {
                let colour = new[x];
                if same(colour, old[x], shown[x], slack) {
                    x += 1;
                    continue;
                }
                let from = x;
                while x < wide && new[x] == colour && !same(colour, old[x], shown[x], slack) {
                    x += 1;
                }
                self.tally.add(colour, (x - from) as u32);
                (first, last) = (first.min(from), x);
            }
            if first < last {
                around = Some(match around {
                    None => (first..last, y..y + 1),
                    Some((across, down)) => (across.start.min(first)..across.end.max(last), down.start..y + 1),
                });
            }
        }
        let (across, down) = around?;
        let seen = self.tally.colours();
        let mapper = if self.tally.exact() && seen.len() <= self.care.colours {
            let mut all: Vec<u32> = seen.iter().map(|one| one.0).collect();
            all.sort_unstable();
            self.few.take(all);
            self.plain.keep(&self.few.colours, &seen);
            &mut self.few
        } else {
            let fresh = palette(&seen, &self.plain, self.care.colours);
            if self.many.colours.is_empty() || self.many.worse(&fresh, &seen) {
                self.many.take(fresh);
                self.plain.keep(&self.many.colours, &seen);
            }
            &mut self.many
        };
        let clear = mapper.colours.len() as u16;
        let mut drawn = Vec::with_capacity(across.len() * down.len());
        for y in down.clone() {
            let row = y * wide + across.start..y * wide + across.end;
            let (real, shown) = (&mut self.real[row.clone()], &mut self.shown[row.clone()]);
            for (i, (&colour, (real, shown))) in dots[row].iter().zip(real.iter_mut().zip(shown)).enumerate() {
                drawn.push(if same(colour, *real, *shown, slack) {
                    clear
                } else {
                    *real = colour;
                    let number = mapper.pick(colour, across.start + i, y);
                    let given = mapper.colours[usize::from(number)];
                    if std::mem::replace(shown, given) == given { u16::from(number) | EITHER } else { u16::from(number) }
                });
            }
        }
        trim(Piece { start, at: (across.start, down.start), size: (across.len(), down.len()), dots: drawn, colours: mapper.colours.clone() })
    }
}

/// Whether a dot can stay as it is. If it was mixed from two colours it has to look right by itself too, or it would be left as a speck.
fn same(colour: u32, real: u32, shown: u32, slack: i32) -> bool {
    let part = |other: u32, by: u32| ((colour >> by & 255) as i32 - (other >> by & 255) as i32).abs();
    let near = |other: u32, far: i32| part(other, 8) <= far && part(other, 16) <= far && part(other, 0) <= far;
    colour == real || (slack > 0 && real != NOTHING && near(real, slack) && near(shown, slack * 2 + 2))
}

/// Leaves out rows and columns at the edges that turned out to look the same.
fn trim(piece: Piece) -> Option<Piece> {
    let (wide, high) = piece.size;
    let clear = piece.colours.len() as u16;
    let needed = |dot: &u16| *dot < clear;
    let rows: Vec<&[u16]> = piece.dots.chunks_exact(wide).collect();
    let top = rows.iter().position(|row| row.iter().any(needed))?;
    let bottom = rows.iter().rposition(|row| row.iter().any(needed))? + 1;
    let left = rows[top..bottom].iter().filter_map(|row| row.iter().position(needed)).min()?;
    let right = rows[top..bottom].iter().filter_map(|row| row.iter().rposition(needed)).max()? + 1;
    if (left, top, right, bottom) == (0, 0, wide, high) {
        return Some(piece);
    }
    let dots = rows[top..bottom].iter().flat_map(|row| &row[left..right]).copied().collect();
    Some(Piece { at: (piece.at.0 + left, piece.at.1 + top), size: (right - left, bottom - top), dots, ..piece })
}

// ---- Colours ----

/// Red, green and blue.
fn parts(colour: u32) -> [i32; 3] {
    [(colour >> 16 & 255) as i32, (colour >> 8 & 255) as i32, (colour & 255) as i32]
}

/// The eye sees green best and blue worst.
const WEIGHTS: [i32; 3] = [3, 5, 2];

fn apart(a: [i32; 3], b: [i32; 3]) -> i32 {
    let far = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    far[0] * far[0] * WEIGHTS[0] + far[1] * far[1] * WEIGHTS[1] + far[2] * far[2] * WEIGHTS[2]
}

fn spread(colour: u32) -> usize {
    (colour.wrapping_mul(0x9E37_79B1) >> 16) as usize
}

/// Which colours there are and how often. With very many, those that are nearly the same count as one.
struct Tally {
    slots: Vec<Slot>,
    used: usize,
    /// How many of the lowest bits don't matter.
    coarse: u32,
}

#[derive(Clone, Copy)]
struct Slot {
    key: u32,
    many: u32,
    /// The one that most of them are, if any is, and by how much.
    chief: u32,
    lead: u32,
}

const FREE: Slot = Slot { key: NOTHING, many: 0, chief: 0, lead: 0 };

impl Tally {
    const SLOTS: usize = 1 << 16;
    const MOST: usize = 24_000;

    fn new() -> Self {
        Self { slots: vec![FREE; Self::SLOTS], used: 0, coarse: 0 }
    }

    fn clear(&mut self) {
        if self.used > 0 {
            self.slots.fill(FREE);
        }
        (self.used, self.coarse) = (0, 0);
    }

    fn exact(&self) -> bool {
        self.coarse == 0
    }

    fn add(&mut self, colour: u32, many: u32) {
        self.put(Slot { key: 0, many, chief: colour, lead: many });
        if self.used > Self::MOST {
            let old = std::mem::replace(&mut self.slots, vec![FREE; Self::SLOTS]);
            (self.used, self.coarse) = (0, self.coarse + 1);
            old.into_iter().filter(|slot| slot.many > 0).for_each(|slot| self.put(slot));
        }
    }

    fn put(&mut self, new: Slot) {
        let low = (1 << self.coarse) - 1;
        let key = new.chief & !(low * 0x01_0101);
        let mut at = spread(key);
        loop {
            let slot = &mut self.slots[at];
            if slot.many == 0 {
                *slot = Slot { key, ..new };
                self.used += 1;
                return;
            }
            if slot.key == key {
                slot.many += new.many;
                if slot.chief == new.chief {
                    slot.lead += new.lead;
                } else if slot.lead >= new.lead {
                    slot.lead -= new.lead;
                } else {
                    (slot.chief, slot.lead) = (new.chief, new.lead - slot.lead);
                }
                return;
            }
            at = (at + 1) % Self::SLOTS;
        }
    }

    fn colours(&self) -> Vec<(u32, u32)> {
        self.slots.iter().filter(|slot| slot.many > 0).map(|slot| (slot.chief, slot.many)).collect()
    }
}

/// The colours of plain areas that were ever in the file just as they are, a bit for each. When something moves away from such an area, what
/// comes back has to match the rest of it.
struct Plain(Vec<u64>);

impl Plain {
    /// So many dots of the same colour are an area of their own.
    const LEAST: u32 = 64;

    fn new() -> Self {
        Self(vec![0; 1 << 18])
    }

    fn has(&self, colour: u32) -> bool {
        self.0[colour as usize / 64] >> (colour % 64) & 1 == 1
    }

    /// Those of them that have to be there again, but not all steps of a gradient.
    fn sure(&self, seen: &[(u32, u32)], most: usize) -> Vec<u32> {
        let mut all: Vec<(u32, u32)> = seen.iter().copied().filter(|one| one.1 >= Self::LEAST && self.has(one.0)).collect();
        all.sort_unstable_by_key(|one| (Reverse(one.1), one.0));
        let mut close = Mapper::OFF;
        loop {
            let mut sure: Vec<u32> = Vec::new();
            for &(colour, _) in &all {
                if sure.len() <= most && sure.iter().all(|other| apart(parts(*other), parts(colour)) > close) {
                    sure.push(colour);
                }
            }
            if sure.len() <= most {
                return sure;
            }
            close *= 2;
        }
    }

    /// `colours` in order.
    fn keep(&mut self, colours: &[u32], seen: &[(u32, u32)]) {
        for (colour, _) in seen.iter().filter(|one| one.1 >= Self::LEAST && colours.binary_search(&one.0).is_ok()) {
            self.0[*colour as usize / 64] |= 1 << (colour % 64);
        }
    }
}

/// A box of colours that will become one.
struct Heap {
    range: Range<usize>,
    /// How much is lost by making them one.
    loss: f64,
    /// Red, green or blue, whichever differs most, and its middle.
    way: usize,
    middle: f64,
}

/// Picks the best few for all of them, by splitting the worst group again and again.
fn palette(seen: &[(u32, u32)], plain: &Plain, most: usize) -> Vec<u32> {
    let sure = plain.sure(seen, most / 2);
    let most = most - sure.len();
    // What there's little of counts for more than its share: a red dot on a grey screen has to stay red.
    let mut all: Vec<([i32; 3], f64, u32)> = seen.iter().map(|&(colour, many)| (parts(colour), f64::from(many).powf(0.7), colour)).collect();
    let heap = |all: &[([i32; 3], f64, u32)], range: Range<usize>| {
        let (mut sum, mut squares, mut weight) = ([0.0; 3], [0.0; 3], 0.0);
        for (dot, many, _) in &all[range.clone()] {
            weight += many;
            for i in 0..3 {
                let value = f64::from(dot[i]);
                sum[i] += value * many;
                squares[i] += value * value * many;
            }
        }
        let loss: [f64; 3] = std::array::from_fn(|i| (squares[i] - sum[i] * sum[i] / weight) * f64::from(WEIGHTS[i]));
        let way = (0..3).max_by(|a, b| loss[*a].total_cmp(&loss[*b])).unwrap_or(0);
        // A small group that's far off is seen sooner than a big one that's nearly right.
        Heap { range, loss: loss.iter().sum::<f64>() / weight.sqrt(), way, middle: sum[way] / weight }
    };
    all.retain(|one| !sure.contains(&one.2));
    let mut heaps = vec![heap(&all, 0..all.len())];
    while heaps.len() < most {
        let Some(worst) = (0..heaps.len()).filter(|i| heaps[*i].range.len() > 1 && heaps[*i].loss > 0.01).max_by(|a, b| heaps[*a].loss.total_cmp(&heaps[*b].loss)) else { break };
        let Heap { range, way, middle, .. } = heaps.swap_remove(worst);
        let part = &mut all[range.clone()];
        let mut split = 0;
        for i in 0..part.len() {
            if f64::from(part[i].0[way]) <= middle {
                part.swap(i, split);
                split += 1;
            }
        }
        let split = range.start + split.clamp(1, part.len() - 1);
        heaps.push(heap(&all, range.start..split));
        heaps.push(heap(&all, split..range.end));
    }
    let mut colours: Vec<u32> = heaps
        .iter()
        .map(|heap| {
            let part = &all[heap.range.clone()];
            let whole: f64 = part.iter().map(|one| one.1).sum();
            // A background or a letter's colour stays exactly what it is.
            if let Some(chief) = part.iter().find(|one| one.1 * 2.0 >= whole) {
                return chief.2;
            }
            let mean = |i: usize| (part.iter().map(|one| f64::from(one.0[i]) * one.1).sum::<f64>() / whole).round() as u32;
            mean(0) << 16 | mean(1) << 8 | mean(2)
        })
        .chain(sure.iter().copied())
        .collect();
    colours.sort_unstable();
    colours.dedup();
    colours
}

/// Finds the colour for a dot. In between two, it mixes them in a pattern that stays where it is on the screen: a dot that doesn't change
/// looks the same in every frame, and flat colours have no specks.
struct Mapper {
    colours: Vec<u32>,
    /// By how green they are, with their number.
    sorted: Vec<([i32; 3], u8)>,
    /// For each colour the ones that it may be mixed with, the way there and how far it is.
    near: Vec<Vec<(u8, [i32; 3], f32)>>,
    mix: f32,
    /// What was found before. A key is a colour with `round` before it.
    known: Vec<(u32, Mixed)>,
    round: u32,
}

/// `second` has `share` of 64 dots.
#[derive(Clone, Copy, Default)]
struct Mixed {
    first: u8,
    second: u8,
    share: u8,
}

/// Which dots of a square of eight by eight become the second colour first.
const PATTERN: [[u8; 8]; 8] = {
    let mut all = [[0; 8]; 8];
    let mut i = 0;
    while i < 64 {
        let (x, y) = (i % 8, i / 8);
        let (mut value, mut bit) = (0, 0);
        while bit < 3 {
            let (a, b) = (x >> bit & 1, y >> bit & 1);
            value |= ((a ^ b) << 1 | b) << (4 - 2 * bit);
            bit += 1;
        }
        all[y][x] = value as u8;
        i += 1;
    }
    all
};

impl Mapper {
    /// Any further apart, and mixing them shows as specks: at the edges of letters, say.
    const TOO_FAR: i32 = 28 * 28 * 10;
    /// Three steps of red, green and blue each.
    const OFF: i32 = 3 * 3 * 10;
    /// Even a few dots that are this wrong are seen.
    const FAR_OFF: i32 = 12 * 12 * 10;
    const NEAR: usize = 16;

    fn new(mix: f32) -> Self {
        Self { colours: Vec::new(), sorted: Vec::new(), near: Vec::new(), mix, known: vec![(NOTHING, Mixed::default()); 1 << 16], round: 0 }
    }

    fn take(&mut self, colours: Vec<u32>) {
        self.sorted = colours.iter().enumerate().map(|(i, colour)| (parts(*colour), i as u8)).collect();
        self.sorted.sort_unstable_by_key(|one| one.0[1]);
        self.near.clear();
        self.near.resize(colours.len(), Vec::new());
        self.colours = colours;
        self.round += 1;
        if self.round == 255 {
            self.round = 0;
            self.known.fill((NOTHING, Mixed::default()));
        }
    }

    fn pick(&mut self, colour: u32, x: usize, y: usize) -> u8 {
        let key = self.round << 24 | colour;
        let at = spread(colour);
        let mut found = self.known[at];
        if found.0 != key {
            found = (key, self.find(colour));
            self.known[at] = found;
        }
        let Mixed { first, second, share } = found.1;
        if PATTERN[y % 8][x % 8] < share { second } else { first }
    }

    /// The closest one and how far it is.
    fn closest(&self, dot: [i32; 3]) -> (u8, i32) {
        let middle = self.sorted.partition_point(|one| one.0[1] < dot[1]);
        let mut best = (0, i32::MAX);
        let mut look = |one: &([i32; 3], u8)| {
            let green = one.0[1] - dot[1];
            if green * green * WEIGHTS[1] >= best.1 {
                return false;
            }
            let far = apart(one.0, dot);
            if far < best.1 {
                best = (one.1, far);
            }
            true
        };
        let (mut up, mut down) = (middle, middle);
        let (mut upward, mut downward) = (true, true);
        while upward || downward {
            upward = upward && self.sorted.get(up).is_some_and(&mut look);
            up += 1;
            downward = downward && down > 0 && look(&self.sorted[down - 1]);
            down = down.saturating_sub(1);
        }
        best
    }

    fn find(&mut self, colour: u32) -> Mixed {
        let dot = parts(colour);
        let (first, far) = self.closest(dot);
        let plain = Mixed { first, second: first, share: 0 };
        // Nobody sees a difference of one.
        if far <= WEIGHTS.iter().sum() || self.mix >= 0.5 {
            return plain;
        }
        let from = parts(self.colours[usize::from(first)]);
        if self.near[usize::from(first)].is_empty() {
            let mut all: Vec<(i32, u8)> = self.sorted.iter().map(|one| (apart(one.0, from), one.1)).filter(|one| (1..Self::TOO_FAR).contains(&one.0)).collect();
            if all.len() > Self::NEAR {
                all.select_nth_unstable(Self::NEAR);
                all.truncate(Self::NEAR);
            }
            self.near[usize::from(first)] = all
                .into_iter()
                .map(|(length, second)| {
                    let to = parts(self.colours[usize::from(second)]);
                    (second, std::array::from_fn(|i| (to[i] - from[i]) * WEIGHTS[i]), length as f32)
                })
                .collect();
        }
        let (mut best, mut mixed) = (far as f32, plain);
        let ahead = [dot[0] - from[0], dot[1] - from[1], dot[2] - from[2]];
        for &(second, way, length) in &self.near[usize::from(first)] {
            let along = (ahead[0] * way[0] + ahead[1] * way[1] + ahead[2] * way[2]) as f32;
            if along <= 0.0 {
                continue;
            }
            let share = (along / length).min(0.5);
            // What's still wrong after mixing, and how much the mixing itself shows.
            let wrong = far as f32 - 2.0 * share * along + share * share * length + self.mix * share * (1.0 - share) * length;
            if wrong < best {
                let share = (share * 64.0).round() as u8;
                // Always the same way around, or the pattern would jump halfway between the two.
                mixed = if first < second { Mixed { first, second, share } } else { Mixed { first: second, second: first, share: 64 - share } };
                best = wrong;
            }
        }
        mixed
    }

    /// If these colours are so much better for what's there that it's worth having everything look a little different.
    fn worse(&self, fresh: &[u32], seen: &[(u32, u32)]) -> bool {
        let mut other = Self { known: Vec::new(), ..Self::new(0.5) };
        other.take(fresh.to_vec());
        let some = seen.len().div_ceil(4096).max(1);
        let (mut now, mut then, mut all, mut spots) = (0.0, 0.0, 0.0, 0);
        for (i, &(colour, many)) in seen.iter().enumerate() {
            // Any plain area has to be right by itself. From the rest a few will do.
            let plain = many >= Plain::LEAST;
            if !plain && i % some != 0 {
                continue;
            }
            let (old, new) = (self.closest(parts(colour)).1, other.closest(parts(colour)).1);
            if old > new + Self::FAR_OFF {
                spots += many as usize * if plain { 1 } else { some };
            }
            if (plain && old > new + Self::OFF) || spots >= 24 {
                return true;
            }
            let many = f64::from(many).sqrt();
            now += f64::from(old) * many;
            then += f64::from(new) * many;
            all += many;
        }
        now > then * 1.25 + all * 4.0
    }
}

// ---- The file ----

/// Writes pieces as they come. How long each one stays is only known when the next one is there.
fn write(mut out: BufWriter<File>, size: (u16, u16), pieces: &Receiver<Packed>) -> Result<(), String> {
    let mut packer = Packer::new();
    // The first one's colours are for the whole file, others only bring theirs if they differ.
    let mut common: Vec<u32> = Vec::new();
    let mut last: Option<(Piece, Vec<u8>)> = None;
    for one in pieces {
        let until = match &one {
            Packed::Piece(piece) => piece.start,
            Packed::End(end) => *end,
        };
        if let Some((piece, dots)) = last.take() {
            stay(&mut out, &piece, &dots, &common, until - piece.start).map_err(failed)?;
        }
        match one {
            Packed::Piece(mut piece) => {
                if common.is_empty() {
                    common.clone_from(&piece.colours);
                    begin(&mut out, size, &common).map_err(failed)?;
                }
                let dots = packer.pack(&piece.dots, piece.colours.len() as u16);
                piece.dots = Vec::new();
                last = Some((piece, dots));
            }
            Packed::End(_) => {
                out.write_all(b";").and_then(|()| out.flush()).and_then(|()| out.get_ref().sync_all()).map_err(failed)?;
            }
        }
    }
    Ok(())
}

/// How many bits it takes to number the colours and see-through.
fn bits(colours: usize) -> u8 {
    (usize::BITS - colours.leading_zeros()).max(1) as u8
}

fn table(out: &mut impl Write, colours: &[u32]) -> io::Result<()> {
    let mut all: Vec<u8> = colours.iter().flat_map(|colour| parts(*colour).map(|part| part as u8)).collect();
    all.resize(3 << bits(colours.len()), 0);
    out.write_all(&all)
}

fn begin(out: &mut impl Write, size: (u16, u16), colours: &[u32]) -> io::Result<()> {
    out.write_all(b"GIF89a")?;
    out.write_all(&size.0.to_le_bytes())?;
    out.write_all(&size.1.to_le_bytes())?;
    out.write_all(&[0xF0 | (bits(colours.len()) - 1), 0, 0])?;
    table(out, colours)?;
    // Over and over again.
    out.write_all(b"\x21\xFF\x0BNETSCAPE2.0\x03\x01\x00\x00\x00")
}

/// A piece that's there for `long` hundredths. If that's more than fits, empty ones after it take the rest.
fn stay(out: &mut impl Write, piece: &Piece, dots: &[u8], common: &[u32], long: u64) -> io::Result<()> {
    // What's left over has to be long enough as well.
    let take = |left: u64| if left <= LONGEST { left } else { LONGEST.min(left - SHORTEST) };
    let mut left = long - take(long);
    let own = (piece.colours != common).then_some(&piece.colours[..]);
    image(out, piece.at, piece.size, own, piece.colours.len() as u8, take(long), dots)?;
    while left > 0 {
        let now = take(left);
        left -= now;
        // One see-through dot: start, number 1, end, in three bits each.
        image(out, (0, 0), (1, 1), Some(&[0]), 1, now, &[2, 2, 0b0100_1100, 0b1, 0])?;
    }
    Ok(())
}

fn image(out: &mut impl Write, at: (usize, usize), size: (usize, usize), own: Option<&[u32]>, clear: u8, long: u64, dots: &[u8]) -> io::Result<()> {
    // It stays when the next one comes, and has a see-through colour.
    out.write_all(&[0x21, 0xF9, 4, 0b101])?;
    out.write_all(&(long as u16).to_le_bytes())?;
    out.write_all(&[clear, 0, 0x2C])?;
    for number in [at.0, at.1, size.0, size.1] {
        out.write_all(&(number as u16).to_le_bytes())?;
    }
    out.write_all(&[own.map_or(0, |own| 0x80 | (bits(own.len()) - 1))])?;
    own.map_or(Ok(()), |own| table(out, own))?;
    out.write_all(dots)
}

/// The file's own way of packing (LZW): each number stands for a row of dots that was there before.
struct Packer {
    /// Which row comes from an older one with a dot behind it: the older one's number, the dot and the new number, in 12, 8 and 12 bits.
    rows: Vec<u32>,
}

impl Packer {
    const SLOTS: usize = 1 << 14;
    const FULL: u32 = 4096;

    fn new() -> Self {
        Self { rows: vec![NOTHING; Self::SLOTS] }
    }

    fn find(&self, row: u32, dot: u16) -> Result<u32, usize> {
        let key = row << 8 | u32::from(dot);
        let mut at = (key.wrapping_mul(0x9E37_79B1) >> 18) as usize;
        loop {
            match self.rows[at] {
                NOTHING => return Err(at),
                one if one >> 12 == key => return Ok(one & 0xFFF),
                _ => at = (at + 1) % Self::SLOTS,
            }
        }
    }

    /// The dots in the file's own blocks, with what comes before and after them.
    fn pack(&mut self, dots: &[u16], clear: u16) -> Vec<u8> {
        let least = bits(usize::from(clear)).max(2);
        let start = 1u32 << least;
        let mut out = Bits::new(least);
        let mut next = start + 2;
        out.wide = u32::from(least) + 1;
        self.rows.fill(NOTHING);
        out.put(start);
        let mut row = None;
        for &dot in dots {
            let own = dot & 0xFF;
            let free = dot & EITHER != 0;
            let Some(old) = row else {
                row = Some(u32::from(own));
                continue;
            };
            // If either will do, it's the one that goes on with what was there before.
            let room = match self.find(old, own) {
                Ok(longer) => {
                    row = Some(longer);
                    continue;
                }
                Err(room) => room,
            };
            let (dot, room) = if free {
                match self.find(old, clear) {
                    Ok(longer) => {
                        row = Some(longer);
                        continue;
                    }
                    Err(room) => (clear, room),
                }
            } else {
                (own, room)
            };
            out.put(old);
            if next < Self::FULL {
                out.fit(next);
                self.rows[room] = old << 20 | u32::from(dot) << 12 | next;
                next += 1;
            } else {
                out.put(start);
                self.rows.fill(NOTHING);
                next = start + 2;
                out.wide = u32::from(least) + 1;
            }
            row = Some(u32::from(dot));
        }
        if let Some(row) = row {
            out.put(row);
            out.fit(next);
        }
        out.put(start + 1);
        out.done()
    }
}

/// Numbers of a few bits each, in blocks of at most 255 bytes.
struct Bits {
    bytes: Vec<u8>,
    /// Where the block's length goes.
    block: usize,
    held: u64,
    many: u32,
    wide: u32,
}

impl Bits {
    fn new(least: u8) -> Self {
        Self { bytes: vec![least, 0], block: 1, held: 0, many: 0, wide: 0 }
    }

    fn put(&mut self, number: u32) {
        self.held |= u64::from(number) << self.many;
        self.many += self.wide;
        while self.many >= 8 {
            self.byte();
        }
    }

    /// Whoever reads it makes the numbers wider at this very moment.
    fn fit(&mut self, next: u32) {
        if next == 1 << self.wide && self.wide < 12 {
            self.wide += 1;
        }
    }

    fn byte(&mut self) {
        if self.bytes.len() - self.block == 256 {
            self.bytes[self.block] = 255;
            self.block = self.bytes.len();
            self.bytes.push(0);
        }
        self.bytes.push(self.held as u8);
        self.held >>= 8;
        self.many = self.many.saturating_sub(8);
    }

    fn done(mut self) -> Vec<u8> {
        if self.many > 0 {
            self.byte();
        }
        self.bytes[self.block] = (self.bytes.len() - self.block - 1) as u8;
        self.bytes.push(0);
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct Place(PathBuf);

    impl Place {
        fn new(name: &str) -> Self {
            Self(std::env::temp_dir().join(format!("snap-gif-{name}-{}.gif", std::process::id())))
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    /// Blue, green, red and something that doesn't matter.
    fn raw(dots: &[u32]) -> Vec<u8> {
        dots.iter().enumerate().flat_map(|(i, dot)| (dot | (i as u32) << 24).to_le_bytes()).collect()
    }

    fn made(name: &str, size: (u32, u32), quality: u32, frames: &[(Vec<u32>, u64)], long: u64) -> Vec<u8> {
        let place = Place::new(name);
        let mut sink = Box::new(GifSink::new(&place.0, size.0, size.1, quality).unwrap());
        for (dots, at) in frames {
            sink.frame(&raw(dots), Duration::from_millis(*at)).unwrap();
        }
        sink.finish(Duration::from_millis(long)).unwrap();
        std::fs::read(&place.0).unwrap()
    }

    /// What someone else's reader shows for each frame, and for how many hundredths.
    fn seen(file: &[u8]) -> Vec<(Vec<u32>, u64)> {
        let mut options = ::gif::DecodeOptions::new();
        options.set_color_output(::gif::ColorOutput::RGBA);
        options.check_frame_consistency(true);
        let mut reader = options.read_info(file).unwrap();
        assert_eq!(reader.repeat(), ::gif::Repeat::Infinite);
        let wide = usize::from(reader.width());
        let mut canvas = vec![NOTHING; wide * usize::from(reader.height())];
        let mut all = Vec::new();
        while let Some(frame) = reader.read_next_frame().unwrap() {
            assert!(frame.delay >= 2);
            for (i, dot) in frame.buffer.as_chunks::<4>().0.iter().enumerate().filter(|(_, dot)| dot[3] > 0) {
                let (x, y) = (i % usize::from(frame.width), i / usize::from(frame.width));
                canvas[(usize::from(frame.top) + y) * wide + usize::from(frame.left) + x] = u32::from_be_bytes([0, dot[0], dot[1], dot[2]]);
            }
            all.push((canvas.clone(), u64::from(frame.delay)));
        }
        all
    }

    fn long(all: &[(Vec<u32>, u64)]) -> u64 {
        all.iter().map(|one| one.1).sum()
    }

    /// The farthest that any dot is off, and how far they are on average.
    fn off(a: &[u32], b: &[u32]) -> (i32, f64) {
        assert_eq!(a.len(), b.len());
        let all = a.iter().zip(b).map(|(a, b)| parts(*a).iter().zip(parts(*b)).map(|(a, b)| (a - b).abs()).max().unwrap());
        (all.clone().max().unwrap(), all.map(f64::from).sum::<f64>() / a.len() as f64)
    }

    /// A white screen with rows of letters, sort of, and a blue block at `x`.
    fn page(size: (u32, u32), x: u32) -> Vec<u32> {
        (0..size.0 * size.1)
            .map(|i| (i % size.0, i / size.0))
            .map(|(a, b)| match (a, b) {
                _ if (x..x + 20).contains(&a) && (10..30).contains(&b) => 0x2060E0,
                _ if b % 12 < 7 && (a * 7 + b * 3 + a * b / 5) % 5 == 0 => 0x202428,
                _ if b % 12 < 7 && (a + b) % 6 == 0 => 0x9098A0,
                _ => 0xFFFFFF,
            })
            .collect()
    }

    /// Far more colours than fit.
    fn sky(size: (u32, u32), by: u32) -> Vec<u32> {
        let part = |at: u32, of: u32| (at % of) * 255 / of;
        (0..size.0 * size.1).map(|i| (i % size.0, i / size.0)).map(|(x, y)| part(x + by, size.0) << 16 | part(y, size.1) << 8 | part(x + y, size.0 + size.1)).collect()
    }

    #[test]
    fn few_colours_stay_exactly_what_they_are() {
        let size = (160, 90);
        let frames: Vec<_> = (0..20).map(|i| (page(size, i * 5), u64::from(i) * 50)).collect();
        let all = seen(&made("few", size, 100, &frames, 1000));
        assert_eq!(all.len(), 20);
        for (shown, real) in all.iter().zip(&frames) {
            assert!(shown.0 == real.0);
            assert_eq!(shown.1, 5);
        }
    }

    #[test]
    fn as_many_colours_as_fit_are_exact_and_one_more_is_nearly_so() {
        for (many, worst) in [(255, 0), (256, 1), (300, 2)] {
            let frame: Vec<u32> = (0..900).map(|i| (i % many) << 4).collect();
            let all = seen(&made(&format!("fit{many}"), (30, 30), 100, &[(frame.clone(), 0)], 100));
            assert!(off(&all[0].0, &frame).0 <= worst * 16, "{many}: {:?}", off(&all[0].0, &frame));
        }
    }

    #[test]
    fn the_first_and_the_last_frame_look_right_with_many_colours() {
        let size = (240, 160);
        let frames: Vec<_> = (0..8).map(|i| (sky(size, i * 9), u64::from(i) * 66)).collect();
        for (quality, most) in [(100, 8.0), (60, 11.0), (0, 20.0)] {
            let all = seen(&made(&format!("many{quality}"), size, quality, &frames, 528));
            assert_eq!(all.len(), 8);
            for i in [0, 7] {
                assert!(off(&all[i].0, &frames[i].0).1 < most, "{quality}, frame {i}: {:?}", off(&all[i].0, &frames[i].0));
            }
        }
    }

    #[test]
    fn what_stands_still_never_changes() {
        // A gradient with a block that moves over it.
        let size = (200, 120);
        let still = sky(size, 0);
        let frames: Vec<_> = (0..12u32)
            .map(|i| {
                let mut dots = still.clone();
                (0..30 * 30).for_each(|j| dots[((20 + j / 30) * size.0 + 10 + i * 4 + j % 30) as usize] = 0xFF8000 + j * 7);
                (dots, u64::from(i) * 40)
            })
            .collect();
        for quality in [100, 80, 30] {
            let all = seen(&made(&format!("still{quality}"), size, quality, &frames, 480));
            for pair in all.windows(2) {
                for (i, (a, b)) in pair[0].0.iter().zip(&pair[1].0).enumerate() {
                    let (x, y) = (i as u32 % size.0, i as u32 / size.0);
                    assert!(a == b || ((20..50).contains(&y) && (10..84).contains(&x)), "{quality}: {x}, {y}");
                }
            }
        }
    }

    #[test]
    fn what_was_covered_comes_back_as_it_was() {
        // A plain area next to a gradient, both uncovered bit by bit.
        let size = (300, 100);
        let under: Vec<u32> = sky(size, 0).into_iter().enumerate().map(|(i, dot)| if i % 300 < 150 { 0xAAC6F2 } else { dot }).collect();
        let frames: Vec<_> = (0..20u32)
            .map(|n| {
                let photo = |i: usize| (i as u32).wrapping_mul(2_654_435_761) >> 8 & 0x3F_3F3F;
                ((0..under.len()).map(|i| if i as u32 % 300 >= n * 15 { photo(i) } else { under[i] }).collect(), u64::from(n) * 50)
            })
            .collect();
        for quality in [100, 50] {
            let all = seen(&made(&format!("back{quality}"), size, quality, &frames, 1000));
            let last = &all.last().unwrap().0;
            assert!((0..under.len()).filter(|i| i % 300 < 150).all(|i| last[i] == 0xAAC6F2), "{quality}");
        }
    }

    #[test]
    fn frames_without_a_change_only_make_the_one_before_longer() {
        let size = (50, 40);
        let frames: Vec<_> = (0..100).map(|i| (page(size, if i < 60 { 0 } else { 9 }), i * 33)).collect();
        let all = seen(&made("same", size, 90, &frames, 3300));
        assert_eq!(all.iter().map(|one| one.1).collect::<Vec<_>>(), [198, 132]);
        assert!(all[1].0 == page(size, 9));
    }

    #[test]
    fn only_the_part_that_changed_is_in_the_file() {
        let (size, mut second) = ((400, 300), page((400, 300), 0));
        second[400 * 100 + 70] = 0xFF0000;
        second[400 * 103 + 75] = 0x00FF00;
        let file = made("part", size, 100, &[(page(size, 0), 0), (second, 100)], 200);
        let mut reader = ::gif::DecodeOptions::new().read_info(&file[..]).unwrap();
        reader.read_next_frame().unwrap();
        let frame = reader.read_next_frame().unwrap().unwrap();
        assert_eq!((frame.left, frame.top, frame.width, frame.height), (70, 100, 6, 4));
    }

    #[test]
    fn rounding_never_adds_up() {
        for rate in [7, 15, 24, 30, 60, 144] {
            let frames: Vec<_> = (0..rate * 4).map(|i| (vec![i as u32; 4], i * 1000 / rate)).collect();
            let all = seen(&made(&format!("time{rate}"), (2, 2), 100, &frames, 4000));
            assert_eq!(long(&all), 400, "{rate}");
            assert_eq!(all.last().unwrap().0, frames.last().unwrap().0, "{rate}");
            // Nothing is shown sooner or later than it was there, but for what there's no time for.
            let mut begun = 0;
            for (dots, stay) in all {
                assert!((frames[dots[0] as usize].1 as i64 - begun * 10).abs() <= 20, "{rate}");
                begun += stay as i64;
            }
        }
    }

    #[test]
    fn wherever_it_stops_its_length_is_right_within_a_hundredth() {
        for rate in [15, 30] {
            let frames: Vec<_> = (0..20).map(|i| (vec![i as u32; 4], i * 1000 / rate)).collect();
            let last = frames[19].1;
            for end in last..last + 70 {
                let all = seen(&made(&format!("stop{rate}-{end}"), (2, 2), 100, &frames, end));
                assert!((long(&all) as f64 - end as f64 / 10.0).abs() <= 1.0, "{rate}, {end}: {}", long(&all));
                assert_eq!(all.last().unwrap().0, [19; 4]);
            }
        }
    }

    #[test]
    fn frames_that_come_too_fast_are_merged_and_the_last_one_is_still_there() {
        let one = |i: u32| vec![i * 0x10101; 9];
        let frames: Vec<_> = (0..100).map(|i| (one(i), u64::from(i) * 3)).collect();
        for end in [297, 300, 305] {
            let all = seen(&made(&format!("fast{end}"), (3, 3), 100, &frames, end));
            assert!((long(&all) as f64 - end as f64 / 10.0).abs() < 2.5);
            assert_eq!(all.last().unwrap().0, one(99));
        }
        // All of them at once.
        let all = seen(&made("once", (3, 3), 100, &[(one(1), 0), (one(2), 0), (one(3), 0)], 0));
        assert_eq!(all, [(one(3), 2)]);
    }

    #[test]
    fn a_very_long_still_part_keeps_its_length() {
        for (long_for, parts) in [(655_350, 1), (655_360, 2), (655_370, 2), (2_000_000, 4)] {
            let all = seen(&made(&format!("long{long_for}"), (5, 4), 90, &[(vec![7; 20], 0), (vec![9; 20], long_for)], long_for + 500));
            assert_eq!(all.len(), parts + 1, "{long_for}");
            assert_eq!(long(&all), (long_for + 500) / 10);
            assert!(all[..parts].iter().all(|one| one.0 == [7; 20]));
            assert_eq!(all[parts], (vec![9; 20], 50));
        }
    }

    #[test]
    fn a_single_frame_lasts_as_long_as_the_recording() {
        // Even if it came late: there's nothing else to show before it.
        let all = seen(&made("single", (33, 21), 90, &[(page((33, 21), 3), 400)], 1500));
        assert_eq!(all, [(page((33, 21), 3), 150)]);
    }

    #[test]
    fn any_size_will_do() {
        for size in [(1, 1), (1, 77), (77, 1), (3, 5), (8, 8), (641, 7), (13, 503)] {
            let frames: Vec<_> = (0..6).map(|i| (sky(size, i), u64::from(i) * 100)).collect();
            let all = seen(&made(&format!("size{}x{}", size.0, size.1), size, 100, &frames, 600));
            assert_eq!(long(&all), 60);
            assert!(off(&all.last().unwrap().0, &frames[5].0).1 < 8.0, "{size:?}: {:?}", off(&all.last().unwrap().0, &frames[5].0));
        }
    }

    #[test]
    fn dots_without_any_order_survive_the_packing() {
        // Each kind of table, and long enough for the packer to start anew a few times.
        for many in [1, 2, 3, 4, 7, 8, 15, 16, 100, 127, 128, 255] {
            let mut one = 1u32;
            let mut frame = || {
                let mut next = || {
                    one = one.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (one >> 16) % many * 0x01_0000
                };
                (0..200 * 200).map(|_| next()).collect::<Vec<u32>>()
            };
            let frames = [(frame(), 0), (frame(), 100)];
            let all = seen(&made(&format!("noise{many}"), (200, 200), 100, &frames, 200));
            assert!(all.last().unwrap().0 == frames[1].0, "{many}");
        }
    }

    #[test]
    fn lower_quality_makes_smaller_files() {
        let size = (320, 200);
        let frames: Vec<_> = (0..10u32)
            .map(|i| (sky(size, i * 3).into_iter().zip(page(size, i)).map(|(a, b)| if b == 0xFFFFFF { a } else { b }).collect(), u64::from(i) * 66))
            .collect();
        let sizes: Vec<usize> = [100, 80, 60, 40, 20, 0].iter().map(|quality| made(&format!("quality{quality}"), size, *quality, &frames, 660).len()).collect();
        assert!(sizes.windows(2).all(|pair| pair[1] <= pair[0]) && sizes[5] * 2 < sizes[0], "{sizes:?}");
    }

    #[test]
    fn without_frames_there_is_an_error() {
        let place = Place::new("none");
        let sink = Box::new(GifSink::new(&place.0, 10, 10, 90).unwrap());
        assert!(sink.finish(Duration::from_secs(1)).unwrap_err().contains("not a single frame"));
    }

    #[test]
    fn what_cannot_work_is_said_at_once() {
        let place = Place::new("wrong");
        assert!(GifSink::new(&place.0, 0, 10, 90).is_err());
        assert!(GifSink::new(&place.0, 70_000, 10, 90).is_err());
        assert!(GifSink::new(&place.0.join("nowhere.gif"), 10, 10, 90).is_err());
        let mut sink = GifSink::new(&place.0, 10, 10, 90).unwrap();
        assert!(sink.frame(&[0; 399], Duration::ZERO).is_err());
        // Thrown away without a word, the file is let go of.
        sink.frame(&[0; 400], Duration::ZERO).unwrap();
        drop(sink);
        std::fs::remove_file(&place.0).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_full_disk_is_told() {
        let mut sink = Box::new(GifSink::new(Path::new("/dev/full"), 300, 300, 100).unwrap());
        let went = (0..50).try_for_each(|i| sink.frame(&raw(&sky((300, 300), i)), Duration::from_millis(u64::from(i) * 50)));
        assert!(went.and_then(|()| sink.finish(Duration::from_secs(3))).unwrap_err().starts_with("Couldn’t save the recording: "));
    }
}
