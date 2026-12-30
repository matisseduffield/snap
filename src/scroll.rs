//! Scrolling shots: one tall picture of a page that's longer than the screen.
//!
//! The wheel is turned a bit at a time, and each look at the page is laid under the one before. How far the page went is found by
//! matching rows, never by trusting the wheel. What doesn't move along is left out where it would come back in the middle: each look
//! only gives the rows between a header and a footer, so the header stays at the top and the footer comes with the last look.

use crate::{machine::Machine, marks::Box2};
use image::RgbaImage;
use std::{
    cell::OnceCell,
    ops::Range,
    time::{Duration, Instant},
};

/// How to go about it.
#[derive(Clone, Debug, PartialEq)]
pub struct How {
    /// The most notches at once. It starts with one, and turns more when there's room for it.
    pub notches: i32,
    /// How long a page may take to start moving. It may take five times as long to come to rest.
    pub wait: Duration,
    /// The highest a picture gets, in dots.
    pub most: u32,
    /// Go to the top of the page first, instead of starting with what's there.
    pub to_top: bool,
    /// Windows of Stash and Swap that lie over it are painted over.
    pub hide_secrets: bool,
}

impl Default for How {
    fn default() -> Self {
        Self { notches: 10, wait: Duration::from_millis(400), most: 20_000, to_top: false, hide_secrets: true }
    }
}

/// How it's going.
pub struct Step {
    /// How high the picture is so far. Nought while it's still on its way to the top.
    pub high: u32,
    /// What was just added, no wider than `PREVIEW`. The first is all of what was there. It's empty, 0 by 0, when a turn brought nothing.
    pub added: RgbaImage,
}

pub const PREVIEW: u32 = 240;

/// What came of it.
pub struct Long {
    pub picture: RgbaImage,
    /// What isn't quite right with it.
    pub but: Option<String>,
}

/// Where the wheel is turned, from left to right. The next is tried when nothing moves, as something small there may have caught the wheel.
const PLACES: [f32; 3] = [0.5, 0.92, 0.08];
/// Rows are compared in this many pieces or so, so that what moves in one place doesn't spoil the rest.
const PIECES: usize = 24;
/// How much has to be found again before it counts.
const ENOUGH: f32 = 6.0;
/// The widest that a scroll bar gets, and the room its arrows take.
const BAR: usize = 40;

// ------------------------------------------------------------ one look at the page

/// A look at the page, with a number for each piece of each row.
struct Look {
    dots: RgbaImage,
    across: Range<usize>,
    /// How many pieces a row has.
    many: usize,
    sums: Vec<u64>,
    /// The same as right above and right below it, so it says nothing about where it is.
    plain: Vec<bool>,
    /// It changes by itself, such as a video.
    restless: Vec<bool>,
    known: OnceCell<Known>,
}

struct Known {
    /// For each piece across, what's there and on which row, in order of the first.
    lines: Vec<Vec<(u64, u32)>>,
    /// How much each piece says: 1 if there's only one like it, half if there are two.
    rare: Vec<f32>,
}

impl Look {
    fn new(dots: RgbaImage, across: Range<usize>) -> Self {
        let (wide, high) = (dots.width() as usize, dots.height() as usize);
        let piece = (across.len() / PIECES).clamp(16, 128);
        let many = (across.len() / piece).max(1);
        let mut sums = Vec::with_capacity(many * high);
        for row in dots.as_raw().chunks_exact(wide * 4) {
            sums.extend((0..many).map(|at| sum(&row[part(&across, many, at)])));
        }
        let plain = (0..sums.len()).map(|at| (at < many || sums[at - many] == sums[at]) && sums.get(at + many).is_none_or(|below| *below == sums[at])).collect();
        Self { dots, across, many, restless: vec![false; sums.len()], sums, plain, known: OnceCell::new() }
    }

    /// The same look, compared by other columns.
    fn by(&self, across: &Range<usize>) -> Self {
        let mut new = Self::new(self.dots.clone(), across.clone());
        for (at, _) in self.restless.iter().enumerate().filter(|(_, restless)| **restless) {
            let old = part(&self.across, self.many, at % self.many);
            for there in 0..new.many {
                let part = part(across, new.many, there);
                new.restless[at / self.many * new.many + there] |= part.start < old.end && old.start < part.end;
            }
        }
        new
    }

    fn high(&self) -> usize {
        self.dots.height() as usize
    }

    fn row(&self, y: usize) -> &[u8] {
        let long = self.dots.width() as usize * 4;
        &self.dots.as_raw()[y * long..(y + 1) * long]
    }

    fn known(&self) -> &Known {
        self.known.get_or_init(|| {
            let mut rare = vec![0.0; self.sums.len()];
            let lines = (0..self.many).map(|at| {
                let mut all: Vec<(u64, u32)> = (0..self.high()).filter(|y| !self.plain[y * self.many + at]).map(|y| (self.sums[y * self.many + at], y as u32)).collect();
                all.sort_unstable();
                for same in all.chunk_by(|a, b| a.0 == b.0) {
                    same.iter().for_each(|(_, y)| rare[*y as usize * self.many + at] = 1.0 / same.len() as f32);
                }
                all
            });
            Known { lines: lines.collect(), rare }
        })
    }

    /// Whether two pieces look the same to anyone, even if they aren't to the dot.
    fn near(&self, at: usize, other: &Self, there: usize) -> bool {
        let part = part(&self.across, self.many, at % self.many);
        let (a, b) = (&self.row(at / self.many)[part.clone()], &other.row(there / self.many)[part]);
        a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= 8)
    }
}

/// The bytes of a row that are this piece of it.
fn part(across: &Range<usize>, many: usize, at: usize) -> Range<usize> {
    let edge = |at: usize| (across.start + across.len() * at / many) * 4;
    edge(at)..edge(at + 1)
}

fn sum(bytes: &[u8]) -> u64 {
    let (all, rest) = bytes.as_chunks::<8>();
    let mix = |sum: u64, more: u64| (sum ^ more).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29);
    let sum = all.iter().fold(7, |sum, dots| mix(sum, u64::from_le_bytes(*dots)));
    rest.iter().fold(sum, |sum, byte| mix(sum, u64::from(*byte) + 1))
}

// ------------------------------------------------------------ how far it went

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Fit {
    /// What moved along, what didn't fit, and what stayed where it was.
    good: f32,
    bad: f32,
    stuck: f32,
}

impl Fit {
    fn wrong(self) -> f32 {
        self.bad / (self.good + self.bad).max(0.001)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Went {
    /// Nowhere. At most something small changed.
    Nowhere,
    /// This far. It's `sure` if nothing else fits as well.
    By { far: usize, sure: bool, fit: Fit },
    /// Somewhere, but nothing fits.
    Lost,
}

/// How well `b` is `a` moved up by `far`. The covered rows aren't looked at.
fn fit(a: &Look, b: &Look, far: usize, covered: &[bool], kindly: bool) -> Fit {
    let (mut fit, many) = (Fit::default(), a.many);
    let (rare_a, rare_b) = (&a.known().rare, &b.known().rare);
    for y in (0..a.high() - far).filter(|y| !covered[*y] && !covered[y + far]) {
        for now in y * many..(y + 1) * many {
            let was = now + far * many;
            if a.restless[was] || b.restless[now] {
                continue;
            }
            let stayed = (a.sums[now] == b.sums[now], a.sums[was] == b.sums[was]);
            let (says, said) = (!b.plain[now], !a.plain[was]);
            if a.sums[was] == b.sums[now] || kindly && a.near(was, b, now) {
                if says && !stayed.0 {
                    fit.good += rare_b[now];
                }
            } else if says || said {
                let worth = rare_a[was].max(rare_b[now]);
                if stayed.0 && (says || stayed.1) || stayed.1 && said {
                    fit.stuck += worth;
                } else {
                    fit.bad += if says && said { worth } else { worth / 2.0 };
                }
            }
        }
    }
    fit
}

/// How far down the page went from `a` to `b`. `about` is how far it should be, if that's known.
fn went(a: &Look, b: &Look, covered: &[bool], about: Option<usize>) -> Went {
    let (high, many) = (a.high(), a.many);
    let open = |at: usize| !covered[at / many] && !a.restless[at] && !b.restless[at];
    let changed: Vec<usize> = (0..a.sums.len()).filter(|at| a.sums[*at] != b.sums[*at] && open(*at)).collect();
    if changed.is_empty() {
        return Went::Nowhere;
    }

    // Rows that are there only once say it best.
    let mut votes = vec![0.0f32; high];
    for (was, now) in a.known().lines.iter().zip(&b.known().lines) {
        let mut rest = now.as_slice();
        for was in was.chunk_by(|a, b| a.0 == b.0) {
            rest = &rest[rest.partition_point(|now| now.0 < was[0].0)..];
            let same = &rest[..rest.iter().take(5).take_while(|now| now.0 == was[0].0).count()];
            if was.len() * same.len() <= 16 {
                let worth = 1.0 / (was.len() * same.len()) as f32;
                let pairs = was.iter().flat_map(|was| same.iter().map(move |now| (was.1, now.1)));
                pairs.filter(|(was, now)| was > now).for_each(|(was, now)| votes[(was - now) as usize] += worth);
            }
        }
    }
    // A few of the others are held against every place there is, for pages that repeat themselves.
    let telling: Vec<usize> = changed.iter().copied().filter(|at| !b.plain[*at]).collect();
    let some: Vec<usize> = (0..telling.len().min(256)).map(|at| telling[at * 7919 % telling.len()]).collect();
    let hits: Vec<f32> = (0..high).map(|far| some.iter().filter(|now| a.sums.get(*now + far * many) == Some(&b.sums[**now])).count() as f32).collect();
    let best = |of: &[f32], many: usize, within: Range<usize>| {
        let mut all: Vec<usize> = within.filter(|far| of[*far] >= 1.0).collect();
        all.sort_by(|a, b| of[*b].total_cmp(&of[*a]).then(a.cmp(b)));
        all.truncate(many);
        all
    };
    let close = |far: usize| about.is_some_and(|about| far.abs_diff(about) <= 2 + about / 40);
    let mut tries = best(&votes, 8, 1..high);
    tries.extend(best(&hits, 16, 1..high));
    if let Some(about) = about.filter(|about| *about < high) {
        tries.extend(best(&hits, 3, about.saturating_sub(2 + about / 40).max(1)..(about + 3 + about / 40).min(high)));
        tries.push(about.max(1));
    }
    tries.sort_unstable();
    tries.dedup();

    let choose = |kindly: bool| {
        let fits: Vec<(usize, Fit)> = tries.iter().map(|far| (*far, fit(a, b, *far, covered, kindly))).filter(|(_, fit)| fit.good >= ENOUGH && fit.wrong() <= 0.5).collect();
        let most = fits.iter().map(|(_, fit)| fit.good).fold(0.0, f32::max);
        let fits: Vec<(usize, Fit)> = fits.into_iter().filter(|(_, fit)| fit.good >= most / 10.0).collect();
        let least = fits.iter().map(|(_, fit)| fit.wrong()).fold(1.0, f32::min);
        let fits: Vec<(usize, Fit)> = fits.into_iter().filter(|(_, fit)| fit.wrong() <= least + 0.03).collect();
        // What earlier turns did decides between equals. Without that it's what a browser does, or else what has the most in common.
        let usual = fits.iter().find(|(far, _)| far.abs_diff(100) <= 2).filter(|_| about.is_none());
        let known = fits.iter().filter(|(far, _)| close(*far)).min_by_key(|(far, _)| far.abs_diff(about.unwrap_or(0)));
        let (far, fit) = *known.or(usual).or(fits.iter().max_by(|a, b| a.1.good.total_cmp(&b.1.good)))?;
        Some(Went::By { far, sure: known.is_some() || fits.len() == 1, fit })
    };
    if let Some(found) = choose(false).or_else(|| choose(true)) {
        return found;
    }
    // Blank where they'd overlap, or all the same: that fits what's known, and it's all there is to go by.
    let telling = (0..b.sums.len()).filter(|at| open(*at) && !(a.plain[*at] && b.plain[*at]));
    let (all, stayed) = telling.fold((0, 0), |(all, stayed), at| (all + 1, stayed + usize::from(a.sums[at] == b.sums[at])));
    // Once it's known how the page moves, a lot that stayed means that something on it moved instead.
    let small = changed.len() * 7 <= all || little(&changed, many) || about.is_some() && stayed * 4 >= all;
    match about.filter(|about| *about < high).map(|about| (about, fit(a, b, about, covered, true))) {
        Some((far, fit)) if fit.bad <= 1.0 && (fit.stuck <= 1.0 || !small) => Went::By { far, sure: false, fit },
        _ if small => Went::Nowhere,
        _ => Went::Lost,
    }
}

/// Whether it would look the same if it went that far, so that it may have. One little thing may be there still.
fn could_have(look: &Look, far: usize, covered: &[bool]) -> bool {
    let many = look.many;
    let rows = (0..look.high().saturating_sub(far)).filter(|y| !covered[*y] && !covered[y + far]);
    let others = rows.flat_map(|y| y * many..(y + 1) * many).filter(|at| look.sums[*at] != look.sums[at + far * many] && !look.restless[*at] && !look.restless[at + far * many]);
    // Once where it is, and once where it would have come from.
    let others: Vec<usize> = others.collect();
    far < look.high() && others.iter().all(|at| little(&[others[0], *at], many) || little(&[*at, others[others.len() - 1]], many))
}

/// Whether these pieces, in order, are no more than something like a caret.
fn little(pieces: &[usize], many: usize) -> bool {
    let (Some(first), Some(last)) = (pieces.first(), pieces.last()) else { return true };
    let across = || pieces.iter().map(|at| at % many);
    last / many - first / many <= 40 && across().max().unwrap_or(0) - across().min().unwrap_or(0) <= 1
}

// ------------------------------------------------------------ what doesn't move along

/// A scroll bar: where it is across, and its colour without the part that moves.
#[derive(Clone, Debug, PartialEq)]
struct Bar { across: Range<usize>, track: [u8; 4] }

/// Finds it near the right side, by what's on it having gone down from the first look to a later one.
fn bar(first: &RgbaImage, later: &RgbaImage) -> Option<Bar> {
    type Run = (image::Rgba<u8>, u32, u32);
    let (wide, high) = first.dimensions();
    let arrows = BAR as u32;
    if high < arrows * 3 || wide < arrows * 4 {
        return None;
    }
    let runs = |of: &RgbaImage, x: u32| {
        let mut runs: Vec<Run> = Vec::new();
        for y in 0..high {
            let dot = *of.get_pixel(x, y);
            match runs.last_mut() {
                Some(run) if run.0 == dot => run.2 = y + 1,
                _ => runs.push((dot, y, y + 1)),
            }
        }
        // The round ends have colours of their own, and so have the arrows.
        runs.retain(|run| run.2 - run.1 > if run.1 < arrows || run.2 > high - arrows { 13 } else { 6 });
        runs.dedup_by(|b, a| a.0 == b.0);
        runs
    };
    // The part that moves, on this column: its colour, the one behind it, and where it starts before and after.
    let moves = |x: u32| {
        let (was, now) = (runs(first, x), runs(later, x));
        let (track, thumb) = (was.last()?.0, now.last().filter(|run| Some(run.0) != was.last().map(|run| run.0)).or(now.get(1))?);
        let before = was.iter().find(|run| run.0 == thumb.0)?;
        let all = (1..=3).contains(&was.len()) && (2..=3).contains(&now.len()) && track != thumb.0 && now[0].0 == track;
        (all && was.iter().chain(&now).all(|run| run.0 == track || run.0 == thumb.0) && thumb.1 >= (before.1 + 3).max(arrows)).then_some((track.0, thumb.0.0, thumb.1))
    };
    let same = |of: &RgbaImage, x: u32, track: [u8; 4]| (arrows..high - arrows).all(|y| of.get_pixel(x, y).0 == track);
    let right = (wide - arrows * 2..wide).rev().find(|x| moves(*x).is_some())?;
    let (track, thumb, top) = moves(right)?;
    let left = (0..=right).rev().take_while(|x| moves(*x).is_some_and(|found| (found.0, found.1) == (track, thumb) && found.2.abs_diff(top) <= 8)).last()?;
    let blank = |x: u32| x < wide && same(first, x, track) && same(later, x, track);
    // The same room is left on both sides of what moves.
    let room = (right + 1..wide).take_while(|x| blank(*x)).count().min(arrows as usize / 2) as u32;
    let before = (0..left).rev().take(room as usize).take_while(|x| blank(*x)).count() as u32;
    let across = (left - before) as usize..(right + 1 + room) as usize;
    ((2..=arrows).contains(&(right + 1 - left)) && across.len() <= BAR).then_some(Bar { across, track })
}

/// The rows from `far` down that a look gives when nothing covered should be on them: where they start.
fn seam(odd: &[i8], far: usize) -> usize {
    let covered = |rows: Range<usize>| rows.filter(|y| odd[*y] > 0).count();
    let (mut now, mut best) = (covered(0..far), (covered(0..far), 0));
    for start in 1..=odd.len() - far {
        now = now + usize::from(odd[start + far - 1] > 0) - usize::from(odd[start - 1] > 0);
        best = best.min((now, start));
    }
    best.1
}

/// The one that's there most.
fn most<T: Ord + Copy>(of: impl Iterator<Item = T>) -> Option<T> {
    let mut all: Vec<T> = of.collect();
    all.sort_unstable();
    all.chunk_by(|a, b| a == b).max_by_key(|same| same.len()).map(|same| same[0])
}

// ------------------------------------------------------------ taking it

struct Scroll<'a> {
    machine: &'a dyn Machine,
    area: Box2,
    how: &'a How,
    go_on: &'a mut dyn FnMut(Step) -> bool,
    /// Which of the places the wheel is turned at.
    place: usize,
    /// The part that's compared, without a sidebar or a scroll bar.
    across: Range<usize>,
    /// For each row of the area: above nought, something on it doesn't move along.
    odd: Vec<i8>,
    /// How far one notch goes.
    notch: Option<f32>,
    /// All the rows so far, and how far down the last look starts.
    rows: Vec<u8>,
    down: usize,
    /// How many times it moved, and for each column when it last changed.
    steps: usize,
    changed: Vec<usize>,
    /// The first few looks, for sidebars. The first number is where they start.
    early: Vec<(usize, RgbaImage)>,
    /// The look before the last one, and how far it went from there.
    before: Option<(Look, usize)>,
    bar: Option<Bar>,
    /// Someone said that's enough.
    stopped: bool,
}

/// Takes a picture of all that comes by when `area` is scrolled down. It stops at the end of the page, at the highest that's wanted, or
/// when `go_on` says so. What was taken until then is kept, also if something went wrong.
pub fn take(machine: &dyn Machine, area: Box2, how: &How, go_on: &mut dyn FnMut(Step) -> bool) -> Result<Long, String> {
    if area.wide() < 32 || area.high() < 32 {
        return Err("That part is too small to scroll".into());
    }
    let pointer = machine.pointer();
    let wide = area.wide() as usize;
    let mut scroll = Scroll {
        machine,
        area,
        how,
        go_on,
        place: 0,
        across: 0..wide,
        odd: vec![0; area.high() as usize],
        notch: None,
        rows: Vec::new(),
        down: 0,
        steps: 0,
        changed: vec![0; wide],
        early: Vec::new(),
        before: None,
        bar: None,
        stopped: false,
    };
    let found = scroll.all();
    // Back where it was, unless someone is using it.
    let now = machine.pointer();
    let left = |at: (i32, i32)| now.0.abs_diff(at.0) <= 2 && now.1.abs_diff(at.1) <= 2;
    if now != pointer && (left(scroll.aside()) || (0..PLACES.len()).any(|place| left(scroll.at(place)))) {
        machine.move_pointer(pointer.0, pointer.1);
    }
    found
}

impl Scroll<'_> {
    fn at(&self, place: usize) -> (i32, i32) {
        (self.area.left + (self.area.wide() as f32 * PLACES[place]) as i32, (self.area.top + self.area.bottom) / 2)
    }

    /// Where the pointer waits while a look is taken, so that nothing in the middle lights up under it.
    fn aside(&self) -> (i32, i32) {
        (self.area.left, self.area.bottom - 1)
    }

    fn step_aside(&self) {
        let (x, y) = self.aside();
        self.machine.move_pointer(x, y);
    }

    fn turn(&self, notches: i32) {
        let at = self.at(self.place);
        if self.machine.pointer() != at {
            self.machine.move_pointer(at.0, at.1);
        }
        self.machine.wheel(at, notches);
    }

    fn look(&self) -> Result<Look, String> {
        let dots = self.machine.dots(self.area, self.how.hide_secrets)?;
        if (dots.width() as i32, dots.height() as i32) != (self.area.wide(), self.area.high()) {
            return Err("The screen can’t be read right now".into());
        }
        Ok(Look::new(dots, self.across.clone()))
    }

    fn covered(&self) -> Vec<bool> {
        self.odd.iter().map(|odd| *odd > 0).collect()
    }

    /// Whether the page is on its way from one look to the other. Something small that moves by itself doesn't count.
    fn moving(&self, was: &Look, now: &Look, patient: bool) -> bool {
        let changed = (0..was.sums.len()).filter(|at| was.sums[*at] != now.sums[*at]).count();
        if changed == 0 {
            return false;
        }
        let telling = (0..was.sums.len()).filter(|at| !(was.plain[*at] && now.plain[*at])).count();
        let covered = self.covered();
        let along = |a, b| matches!(went(a, b, &covered, None), Went::By { fit, .. } if fit.good > fit.stuck / 20.0);
        patient && changed * 5 > telling * 2 || along(was, now) || along(now, was)
    }

    /// Waits until the page holds still. If it was at `from`, it gets some time to start moving, and the answer is whether it did.
    fn settle(&self, from: Option<&Look>) -> Result<(Look, bool), String> {
        let pause = (self.how.wait / 16).clamp(Duration::from_millis(1), Duration::from_millis(30));
        let look = || {
            std::thread::sleep(pause);
            self.look()
        };
        let mut last = self.look()?;
        if let Some(from) = from {
            let (start, mut looks) = (Instant::now(), 1);
            while !self.moving(from, &last, true) {
                if looks >= 4 && start.elapsed() >= self.how.wait {
                    return Ok((last, false));
                }
                (last, looks) = (look()?, looks + 1);
            }
            self.step_aside();
        }
        let (start, mut looks, mut calm) = (Instant::now(), 0, 0);
        loop {
            let mut next = look()?;
            looks += 1;
            let still = !self.moving(&last, &next, looks < 12);
            if still {
                calm += 1;
                for at in 0..next.sums.len() {
                    next.restless[at] = last.restless[at] || next.sums[at] != last.sums[at];
                }
            }
            // Where something keeps moving by itself, a second time tells better what.
            if still && (calm > 1 || !next.restless.contains(&true)) || looks > 40 && start.elapsed() >= self.how.wait * 5 {
                return Ok((next, true));
            }
            last = next;
        }
    }

    fn high(&self) -> usize {
        self.rows.len() / (self.area.wide() as usize * 4)
    }

    /// Shows what's new. False if that's enough.
    fn tell(&mut self, from: usize) -> bool {
        let (wide, high) = (self.area.wide() as u32, self.high());
        let from = from.min(high - 1);
        let new = RgbaImage::from_raw(wide, (high - from) as u32, self.rows[from * wide as usize * 4..].to_vec());
        let added = new.map(|new| small(&new)).unwrap_or_default();
        self.say(Step { high: high.min(self.how.most as usize) as u32, added })
    }

    /// Whether to go on, though there's nothing new.
    fn ask(&mut self) -> bool {
        let high = self.high().min(self.how.most as usize) as u32;
        self.say(Step { high, added: RgbaImage::default() })
    }

    fn say(&mut self, step: Step) -> bool {
        self.stopped = !(self.go_on)(step);
        !self.stopped
    }

    fn go_up(&mut self) -> Result<bool, String> {
        let mut last = self.settle(None)?.0;
        for _ in 0..200 {
            if !(self.go_on)(Step { high: 0, added: small(&last.dots) }) {
                return Ok(false);
            }
            self.turn(-30);
            let (next, moved) = self.settle(Some(&last))?;
            if !moved {
                break;
            }
            last = next;
        }
        Ok(true)
    }

    fn all(&mut self) -> Result<Long, String> {
        self.step_aside();
        let goes_on = !self.how.to_top || self.go_up()?;
        let first = self.settle(None)?.0;
        self.rows = first.dots.as_raw().clone();
        self.early.push((0, first.dots.clone()));
        if !goes_on || !self.tell(0) {
            return Ok(Long { picture: first.dots, but: None });
        }
        let but = self.down(first)?;
        if self.steps == 0 && but.is_none() && !self.stopped {
            return self.nothing();
        }
        Ok(Long { picture: self.finish()?, but })
    }

    /// It didn't move down. That's fine if it was at the end already, and then it moves up.
    fn nothing(&mut self) -> Result<Long, String> {
        let last = self.settle(None)?.0;
        self.place = 0;
        self.turn(-1);
        if !self.settle(Some(&last))?.1 {
            return Err("That part doesn’t scroll".into());
        }
        self.turn(1);
        Ok(Long { picture: last.dots, but: Some("It was at the end of the page already".into()) })
    }

    /// How many notches bring in a lot, and still leave enough of what was there to see how it fits.
    fn notches(&self, most: i32) -> i32 {
        let Some(notch) = self.notch else { return 1 };
        let open = self.odd.chunk_by(|a, b| (*a > 0) == (*b > 0)).filter(|rows| rows[0] <= 0).map(<[i8]>::len).max().unwrap_or(0);
        let far = (open as f32 * 0.85).min(self.odd.len() as f32 * 0.6);
        ((far / notch) as i32).min(most).clamp(1, self.how.notches.max(1))
    }

    fn recut(&mut self, looks: [&mut Look; 2], across: Range<usize>) {
        looks.into_iter().for_each(|look| *look = look.by(&across));
        self.across = across;
    }

    /// How far it went, also if something that was left out of it has to be looked at after all.
    fn went(&mut self, a: &mut Look, b: &mut Look, about: Option<usize>) -> Went {
        let covered = self.covered();
        let found = went(a, b, &covered, about);
        let still = found == Went::Nowhere && (a.dots == b.dots || about.is_some_and(|about| could_have(a, about, &covered)));
        if still || matches!(found, Went::By { .. }) {
            return found;
        }
        let all = 0..self.bar.as_ref().map_or(self.area.wide() as usize, |bar| bar.across.start);
        match went(&a.by(&all), &b.by(&all), &vec![false; covered.len()], about) {
            again @ Went::By { sure: true, fit, .. } if fit.stuck <= fit.good => {
                self.recut([a, b], all);
                again
            }
            _ => found,
        }
    }

    /// Goes down for as long as there's more. The answer is what went wrong, if anything did.
    fn down(&mut self, first: Look) -> Result<Option<String>, String> {
        const LOST: &str = "It stopped where two parts didn’t fit together";
        let mut last = first;
        // How many notches it may turn, how often nothing moved, and how far it may have gone without anything to see.
        let (mut most, mut nothing) = (i32::MAX, 0);
        let mut unseen: Vec<usize> = Vec::new();
        let mut guessed = false;
        loop {
            if self.high() >= self.how.most as usize {
                return Ok(Some(format!("The page goes on, but {} dots is the highest it gets", self.how.most)));
            }
            let notches = self.notches(most);
            self.turn(notches);
            let mut next = match self.settle(Some(&last)) {
                Ok((next, _)) => next,
                Err(wrong) if self.steps > 0 => return Ok(Some(wrong)),
                Err(wrong) => return Err(wrong),
            };
            let about = self.notch.map(|notch| (notch * notches as f32).round() as usize);
            let found = self.went(&mut last, &mut next, about);
            let (far, sure) = match found {
                // Something smaller in the page caught the wheel.
                Went::By { fit, .. } if self.steps > 0 && fit.stuck > fit.good => (0, true),
                Went::By { far, .. } if nothing > 0 && self.all_of_it(&last, &next, far) => {
                    self.turn(-notches);
                    return Ok(self.guess(guessed));
                }
                Went::By { far, sure, .. } => (far, sure),
                Went::Nowhere => (0, true),
                Went::Lost => (0, false),
            };
            if far == 0 && sure {
                if !self.ask() {
                    return Ok(self.guess(guessed));
                }
                if let Some(about) = about.filter(|about| unseen.iter().sum::<usize>() < 5 * last.high() && could_have(&last, *about, &self.covered())) {
                    unseen.push(about);
                    continue;
                }
                if !unseen.is_empty() && last.plain.iter().zip(&last.restless).enumerate().any(|(at, (plain, restless))| !plain && !restless && self.odd[at / last.many] <= 0) {
                    return Ok(Some("It looks the same from there on, so that’s where it stopped".into()));
                }
                nothing += 1;
                self.place = (self.place + 1) % PLACES.len();
                if nothing >= if self.steps == 0 { PLACES.len() } else { 2 } {
                    return Ok(self.guess(guessed));
                }
                continue;
            }
            if !sure && notches > 1 {
                // Back, and then less at once.
                self.turn(-notches);
                let mut back = match self.settle(Some(&next)) {
                    Ok((back, _)) => back,
                    Err(wrong) if self.steps > 0 => return Ok(Some(wrong)),
                    Err(wrong) => return Err(wrong),
                };
                let covered = self.covered();
                match (went(&last, &back, &covered, None), went(&back, &last, &covered, None)) {
                    (Went::Nowhere, _) => {}
                    (_, Went::By { far, .. }) if far <= self.down => {
                        self.down -= far;
                        std::mem::swap(&mut last, &mut back);
                    }
                    _ => return Ok(Some(LOST.into())),
                }
                most = notches / 2;
                continue;
            }
            if far == 0 {
                return Ok(Some(LOST.into()));
            }
            // It did go on where there was nothing to see.
            unseen.drain(..).for_each(|far| self.add(&last, far));
            guessed |= !sure && !about.is_some_and(|about| about.abs_diff(far) <= 2);
            if sure {
                let one = far as f32 / notches as f32;
                // The last one is often shorter, and says nothing about the others.
                if self.notch.is_none_or(|notch| one > notch * 0.8) {
                    self.notch = Some(one);
                }
                most = i32::MAX;
            }
            (nothing, self.place) = (0, if nothing > 0 { self.place } else { 0 });
            let had = self.high();
            self.learn(&mut last, &mut next, far);
            self.add(&next, far);
            if self.early.len() == self.steps && self.steps < 4 {
                self.early.push((self.down, next.dots.clone()));
                if self.steps == 3 {
                    self.again();
                }
            }
            self.before = Some((std::mem::replace(&mut last, next), far));
            if !self.tell(had) {
                return Ok(self.guess(guessed));
            }
        }
    }

    fn guess(&self, guessed: bool) -> Option<String> {
        guessed.then(|| "Much of it looks the same, so there may be a few rows too many or too few".into())
    }

    /// Whether what never moved before moves along now. Then it's something around the page that scrolls.
    fn all_of_it(&self, a: &Look, b: &Look, far: usize) -> bool {
        let rows = (far..a.high()).filter(|y| self.odd[*y] > 1);
        let pieces = rows.flat_map(|y| y * a.many..(y + 1) * a.many).filter(|at| !a.plain[*at]);
        let (all, along) = pieces.fold((0, 0), |(all, along), at| (all + 1, along + usize::from(a.sums[at] == b.sums[at - far * a.many])));
        all > 0 && along * 10 > all * 7
    }

    /// Finds out what doesn't move along: rows, columns and the scroll bar.
    fn learn(&mut self, a: &mut Look, b: &mut Look, far: usize) {
        self.steps += 1;
        if self.columns(a, b) {
            // What was found with other columns may be wrong.
            self.odd.fill(0);
            for at in 1..self.early.len() {
                let [a, b] = [at - 1, at].map(|at| (self.early[at].0, Look::new(self.early[at].1.clone(), self.across.clone())));
                if (a.0 + 1..a.0 + self.odd.len()).contains(&b.0) {
                    self.rows(&a.1, &b.1, b.0 - a.0);
                }
            }
        }
        self.rows(a, b, far);
    }

    /// Finds out which rows move.
    fn rows(&mut self, a: &Look, b: &Look, far: usize) {
        let (high, many) = (a.high(), a.many);
        // The number of the page's background, for each piece across.
        let ground: Vec<u64> = (0..many).map(|at| most((0..high).map(|y| b.sums[y * many + at])).unwrap_or(0)).collect();
        for y in 0..high - far {
            // Which of the two is covered: the one that stayed as it was, or else the one closest to an edge.
            let (mut fits, mut wrong, mut still, mut top, mut bottom) = (false, 0, false, 0, 0);
            let stayed = |look: &Look, at: usize| if a.sums[at] != b.sums[at] { 0 } else if look.sums[at] == ground[at % many] { 1 } else { 4 };
            for now in y * many..(y + 1) * many {
                let was = now + far * many;
                if a.restless[was] || b.restless[now] {
                } else if a.sums[was] == b.sums[now] || a.near(was, b, now) {
                    fits |= !b.plain[now];
                } else {
                    wrong += 1;
                    let near = if y < high - far - y { (2, 0) } else { (0, 2) };
                    let (here, there) = (stayed(b, now), stayed(a, was));
                    still |= here.max(there) > 1;
                    (top, bottom) = (top + near.0 + here, bottom + near.1 + there);
                }
            }
            let mut say = |y: usize, more: i8| self.odd[y] = (self.odd[y].max(-2) + more).min(6);
            if wrong > 0 && !still && wrong * 3 < many {
                // Something small that moves by itself.
            } else if wrong > 0 {
                say(if top > bottom { y } else { y + far }, 2);
            } else if fits {
                say(y, -1);
                say(y + far, -1);
            }
        }
    }

    /// Finds out which columns move, and whether that's others than before.
    fn columns(&mut self, a: &mut Look, b: &mut Look) -> bool {
        let (high, wide) = (a.high(), a.dots.width() as usize);
        let mut dots = vec![0u32; wide];
        for y in (0..high).filter(|y| a.row(*y) != b.row(*y)) {
            for (x, (a, b)) in a.row(y).as_chunks::<4>().0.iter().zip(b.row(y).as_chunks::<4>().0).enumerate() {
                dots[x] += u32::from(a != b);
            }
        }
        dots.iter().zip(&mut self.changed).filter(|(dots, _)| **dots > 0).for_each(|(_, changed)| *changed = self.steps);
        if self.bar.is_none() {
            self.bar = bar(&self.early[0].1, &b.dots);
        }
        // Almost all of what moved is within these columns.
        let to = self.bar.as_ref().map_or(wide, |bar| bar.across.start);
        let all: u32 = dots[..to].iter().sum();
        let within = |x: &usize, rest: &mut u32| {
            *rest += dots[*x];
            *rest * 200 <= all
        };
        let mut rest = 0;
        let from = (0..to).take_while(|x| within(x, &mut rest)).count();
        let mut rest = 0;
        let to = to - (from..to).rev().take_while(|x| within(x, &mut rest)).count();
        if to >= from + 32 {
            let end = self.bar.as_ref().map_or(wide, |bar| bar.across.start);
            let across = if self.steps == 1 { from..to } else { self.across.start.min(from)..self.across.end.max(to).min(end) };
            if across != self.across {
                self.recut([a, b], across);
                return true;
            }
        }
        false
    }

    /// Puts what a look shows of the page under what there is, from below the header down.
    fn add(&mut self, look: &Look, far: usize) {
        let long = look.dots.width() as usize * 4;
        self.down += far;
        // After going back a bit there may be nothing new.
        if self.down + look.high() <= self.high() {
            return;
        }
        let start = seam(&self.odd, far);
        self.rows.truncate((self.down + start) * long);
        // Room for a few looks at once: getting it each time would copy all of it each time.
        if self.rows.capacity() - self.rows.len() < look.high() * long {
            self.rows.reserve_exact(look.high() * long * 8);
        }
        self.rows.extend_from_slice(&look.dots.as_raw()[start * long..]);
    }

    /// Lays the first few looks again, as by now it's known better what doesn't move along.
    fn again(&mut self) {
        let long = self.area.wide() as usize * 4;
        let ends = self.early.last().is_some_and(|(down, look)| (down + look.height() as usize) * long == self.rows.len());
        if !ends || self.early.windows(2).any(|two| !(two[0].0 + 1..two[0].0 + self.odd.len()).contains(&two[1].0)) {
            return;
        }
        self.rows.truncate(self.odd.len() * long);
        self.rows.copy_from_slice(self.early[0].1.as_raw());
        for two in self.early.windows(2) {
            let start = seam(&self.odd, two[1].0 - two[0].0);
            self.rows.truncate((two[1].0 + start) * long);
            self.rows.extend_from_slice(&two[1].1.as_raw()[start * long..]);
        }
    }

    /// The whole of it, with a sidebar only once and without the scroll bar.
    fn finish(&mut self) -> Result<RgbaImage, String> {
        let wide = self.area.wide() as u32;
        let high = self.high().min(self.how.most as usize);
        if self.steps < 3 {
            self.again();
        }
        self.sides();
        self.rows.truncate(high * wide as usize * 4);
        let mut picture = RgbaImage::from_raw(wide, high as u32, std::mem::take(&mut self.rows)).ok_or("There’s no room for a picture that high")?;
        if let Some(bar) = &self.bar {
            if bar.across.end as u32 == wide {
                return Ok(image::imageops::crop_imm(&picture, 0, 0, bar.across.start as u32, high as u32).to_image());
            }
            for y in BAR as u32..(high as u32).saturating_sub(BAR as u32) {
                bar.across.clone().for_each(|x| picture.put_pixel(x as u32, y, image::Rgba(bar.track)));
            }
        }
        Ok(picture)
    }

    /// What stood still beside the page comes back with each look. It stays where it was first, and below that is only its background.
    fn sides(&mut self) {
        let Some((a, far)) = &self.before else { return };
        let (wide, area, high) = (self.area.wide() as usize, a.high(), self.high());
        let dot = |of: &[u8], x: usize, y: usize| -> [u8; 4] { of[(y * wide + x) * 4..][..4].try_into().unwrap_or([255; 4]) };
        let b = &self.rows[(high - area) * wide * 4..];
        let top = self.odd.iter().position(|odd| *odd <= 0).unwrap_or(0);
        // Where the footer starts, which may have rows that say nothing.
        let mut foot = area;
        let here = |of: &[u8], y: usize| of[(y * wide + self.across.start) * 4..(y * wide + self.across.end) * 4].to_vec();
        for y in (area * 2 / 3..area).rev().take_while(|y| here(b, *y) == here(self.early[0].1.as_raw(), *y)) {
            match self.odd[y] > 0 {
                true => foot = y,
                false if foot - y > 12 => break,
                false => {}
            }
        }
        // The columns with something on them that stayed all along, from high up to far down.
        let early = (self.steps / 3).min(self.early.len() - 1);
        let stands = |x: usize, a: &[u8], b: &[u8], far: usize| {
            let stood = |y: &usize| self.odd[*y] <= 0 && dot(a, x, *y) == dot(b, x, *y) && dot(b, x, *y) != dot(a, x, y + far);
            let rows: Vec<usize> = (top..foot.saturating_sub(far)).filter(stood).collect();
            rows.len() > 6 && (rows[rows.len() - 1] - rows[0]) * 3 > area.saturating_sub(far).min(area / 2)
        };
        let (first, second) = (&self.early[0], &self.early[1]);
        let stands = |x: usize| stands(x, first.1.as_raw(), second.1.as_raw(), second.0) || stands(x, a.dots.as_raw(), b, *far);
        let end = self.bar.as_ref().map_or(wide, |bar| bar.across.start);
        let found: Vec<usize> = (0..end).filter(|x| self.changed[*x] <= early && stands(*x)).collect();
        for side in found.chunk_by(|a, b| b - a <= 64) {
            let step = side.iter().map(|x| self.changed[*x]).max().unwrap_or(0);
            let (from, look) = &self.early[step];
            let quiet = |x: &usize| self.changed[*x] <= early;
            let left = side[0] - (0..side[0]).rev().take(64).take_while(quiet).count();
            let right = side[side.len() - 1] + (side[side.len() - 1]..end).take(64).take_while(quiet).count();
            for x in left..right {
                let back = most((top..foot).map(|y| look.get_pixel(x as u32, y as u32).0)).unwrap_or([255; 4]);
                for y in from + top..high - (area - foot) {
                    let new = if y < from + foot { look.get_pixel(x as u32, (y - from) as u32).0 } else { back };
                    self.rows[(y * wide + x) * 4..][..4].copy_from_slice(&new);
                }
            }
        }
    }
}

fn small(picture: &RgbaImage) -> RgbaImage {
    let (wide, high) = picture.dimensions();
    let to = wide.min(PREVIEW);
    image::imageops::thumbnail(picture, to, (u64::from(high) * u64::from(to) / u64::from(wide)).max(1) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::{Did, MadeUp, Over, Ways};
    use image::Rgba;
    use std::sync::Mutex;

    const WHITE: Rgba<u8> = Rgba([255, 255, 255, 255]);
    const INK: Rgba<u8> = Rgba([40, 40, 48, 255]);

    fn fill(on: &mut RgbaImage, area: Box2, dot: Rgba<u8>) {
        let area = area.meet(Box2::new(0, 0, on.width() as i32, on.height() as i32));
        for y in area.top..area.bottom {
            for x in area.left..area.right {
                on.put_pixel(x as u32, y as u32, dot);
            }
        }
    }

    /// Always the same numbers, that look like any.
    fn next(seed: &mut u64) -> u64 {
        *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        *seed >> 33
    }

    /// Something like a line of words. The same seed gives the same line.
    fn words(on: &mut RgbaImage, area: Box2, mut seed: u64) {
        let mut x = area.left;
        while x + 6 < area.right {
            if next(&mut seed).is_multiple_of(6) {
                x += 5;
                continue;
            }
            let (kind, tall) = (next(&mut seed), 6 + (next(&mut seed) % 2) as i32 * 4);
            let foot = area.top + 13;
            fill(on, Box2::new(x, foot - tall, x + 1, foot), INK);
            if kind % 2 == 0 {
                fill(on, Box2::new(x, foot - 6, x + 4, foot - 5), INK);
            }
            if kind % 3 == 0 {
                fill(on, Box2::new(x + 4, foot - 6, x + 5, foot), INK);
            }
            if kind % 5 < 2 {
                fill(on, Box2::new(x, foot - 1, x + 4, foot), INK);
            }
            x += 7;
        }
    }

    /// A page of text with gaps and a picture here and there.
    fn page(wide: u32, high: u32, from: i32, to: i32) -> RgbaImage {
        let (mut page, mut seed, mut y) = (RgbaImage::from_pixel(wide, high, WHITE), 7, 12);
        while y < high as i32 {
            match next(&mut seed) % 14 {
                0 => y += 40,
                1 => {
                    let (x, dot) = (from + (next(&mut seed) % 60) as i32, next(&mut seed));
                    for (x, y) in (y..y + 90).flat_map(|y| (x..(x + 160).min(to)).map(move |x| (x, y))).filter(|(_, y)| *y < high as i32) {
                        page.put_pixel(x as u32, y as u32, Rgba([(x * 2 + y) as u8, (y * 3) as u8, (dot % 251) as u8 ^ (x * y / 9) as u8, 255]));
                    }
                    y += 100;
                }
                _ => {
                    let long = to - from - (next(&mut seed) % 5) as i32 * 30;
                    words(&mut page, Box2::new(from, y, from + long, y + 18), next(&mut seed));
                    y += 20;
                }
            }
        }
        page
    }

    fn pc(page: RgbaImage, wide: u32, high: u32, ways: Ways) -> MadeUp {
        let mut pc = MadeUp { page: Some((page, Mutex::new(0))), ways, ..Default::default() };
        pc.grab.picture = RgbaImage::new(wide, high);
        pc
    }

    fn over(paint: impl Fn(&mut RgbaImage, i32, u32) + Send + Sync + 'static) -> Ways {
        let paint: Over = Box::new(paint);
        Ways { over: Some(paint), ..Default::default() }
    }

    fn how() -> How {
        How { wait: Duration::from_millis(8), ..Default::default() }
    }

    fn all(pc: &MadeUp) -> Long {
        let (wide, high) = pc.grab.picture.dimensions();
        take(pc, Box2::new(0, 0, wide as i32, high as i32), &how(), &mut |_| true).unwrap()
    }

    /// They're the same to the dot, or this says where they aren't.
    fn same(found: &RgbaImage, page: &RgbaImage) {
        let wrong = page.rows().zip(found.rows()).position(|(a, b)| !a.eq(b));
        assert_eq!((found.dimensions(), wrong), (page.dimensions(), None));
    }

    fn header(on: &mut RgbaImage) {
        let wide = on.width() as i32;
        fill(on, Box2::new(0, 0, wide, 40), Rgba([30, 60, 120, 255]));
        fill(on, Box2::new(12, 10, 90, 30), Rgba([240, 240, 250, 255]));
        words(on, Box2::new(120, 12, wide - 60, 30), 99);
    }

    fn footer(on: &mut RgbaImage) {
        let (wide, high) = (on.width() as i32, on.height() as i32);
        fill(on, Box2::new(0, high - 36, wide, high), Rgba([225, 228, 232, 255]));
        words(on, Box2::new(20, high - 28, wide - 40, high - 8), 123);
    }

    #[test]
    fn a_page_comes_out_dot_for_dot() {
        let page = page(640, 5230, 40, 600);
        let pc = pc(page.clone(), 640, 480, Ways::default());
        let long = all(&pc);
        same(&long.picture, &page);
        assert_eq!(long.but, None);
        // It went down in big steps, and the pointer is back.
        assert!(pc.take().iter().filter(|did| matches!(did, Did::Wheeled(_))).count() <= 28);
    }

    #[test]
    fn a_page_that_glides_comes_out_too() {
        let page = page(500, 3010, 20, 480);
        let pc = pc(page.clone(), 500, 400, Ways { glide: 37, notch: 120, ..Default::default() });
        same(&all(&pc).picture, &page);
        assert_eq!(pc.pointer(), pc.grab.pointer);
    }

    #[test]
    fn only_the_chosen_part_is_taken() {
        let page = page(640, 2500, 40, 600);
        let pc = pc(page.clone(), 640, 600, Ways::default());
        let long = take(&pc, Box2::new(30, 100, 500, 560), &how(), &mut |_| true).unwrap();
        same(&long.picture, &image::imageops::crop_imm(&page, 30, 100, 470, 2500 - 100 - 40).to_image());
    }

    #[test]
    fn a_header_stays_at_the_top_and_a_footer_at_the_end() {
        let page = page(640, 4000, 40, 600);
        let pc = pc(page.clone(), 640, 480, over(|on, _, _| (header(on), footer(on)).0));
        let mut wanted = page;
        header(&mut wanted);
        footer(&mut wanted);
        same(&all(&pc).picture, &wanted);
    }

    #[test]
    fn a_header_that_only_sticks_later_isnt_repeated() {
        // It's on the page itself, 150 down, and stays at the top from there on.
        let bar = |on: &mut RgbaImage, y: i32| {
            fill(on, Box2::new(0, y, 640, y + 30), Rgba([200, 220, 200, 255]));
            words(on, Box2::new(60, y + 6, 400, y + 24), 5);
        };
        let mut page = page(640, 3000, 40, 600);
        bar(&mut page, 150);
        let pc = pc(page.clone(), 640, 480, over(move |on, down, _| if down > 150 { bar(on, 0) }));
        same(&all(&pc).picture, &page);
    }

    #[test]
    fn a_see_through_header_isnt_repeated() {
        let blend = |on: &mut RgbaImage| {
            for (x, y) in (0..44).flat_map(|y| (0..640).map(move |x| (x, y))) {
                let dot = on.get_pixel_mut(x, y);
                (0..3).for_each(|at| dot[at] = (u16::from(dot[at]) / 8 + 200) as u8);
            }
        };
        let page = page(640, 3000, 40, 600);
        let pc = pc(page.clone(), 640, 480, over(move |on, _, _| blend(on)));
        let mut wanted = page;
        blend(&mut wanted);
        same(&all(&pc).picture, &wanted);
    }

    #[test]
    fn a_floating_button_is_there_once() {
        let button = |on: &mut RgbaImage| {
            let high = on.height() as i32;
            fill(on, Box2::new(560, high - 80, 610, high - 30), Rgba([20, 120, 220, 255]));
            fill(on, Box2::new(580, high - 70, 590, high - 40), WHITE);
        };
        let page = page(640, 4100, 40, 600);
        let pc = pc(page.clone(), 640, 480, over(move |on, _, _| button(on)));
        let mut wanted = page;
        button(&mut wanted);
        same(&all(&pc).picture, &wanted);
    }

    /// A scroll bar 15 wide at the right, as browsers have it.
    fn scroll_bar(on: &mut RgbaImage, down: i32, page: i32) {
        let (wide, high) = (on.width() as i32, on.height() as i32);
        fill(on, Box2::new(wide - 15, 0, wide, high), Rgba([252, 252, 252, 255]));
        for top in [0, high - 15] {
            fill(on, Box2::new(wide - 10, top + 5, wide - 5, top + 10), INK);
        }
        let (room, long) = (high - 30, ((high - 30) * high / page).max(17));
        let top = 15 + (room - long) * down / (page - high);
        fill(on, Box2::new(wide - 12, top, wide - 3, top + long), Rgba([139, 139, 139, 255]));
        [0, long - 1].iter().for_each(|y| fill(on, Box2::new(wide - 12, top + y, wide - 11, top + y + 1), Rgba([200, 200, 200, 255])));
    }

    #[test]
    fn a_scroll_bar_is_left_out() {
        for high in [900, 3000, 9000] {
            let page = page(640, high, 40, 600);
            let pc = pc(page.clone(), 640, 480, over(move |on, down, _| (header(on), scroll_bar(on, down, high as i32)).0));
            let mut wanted = image::imageops::crop_imm(&page, 0, 0, 625, high).to_image();
            let mut top = RgbaImage::new(640, 40);
            header(&mut top);
            image::imageops::replace(&mut wanted, &top, 0, 0);
            same(&all(&pc).picture, &wanted);
        }
    }

    #[test]
    fn a_scroll_bar_with_an_edge_beside_it_becomes_empty() {
        let page = page(640, 3000, 40, 600);
        let edge = |on: &mut RgbaImage| fill(on, Box2::new(636, 0, 640, 9999), INK);
        let pc = pc(page.clone(), 640, 480, over(move |on, down, _| {
            let mut inside = image::imageops::crop_imm(on, 0, 0, 636, 480).to_image();
            scroll_bar(&mut inside, down, 3000);
            image::imageops::replace(on, &inside, 0, 0);
            edge(on);
        }));
        let found = all(&pc).picture;
        assert_eq!(found.dimensions(), (640, 3000));
        assert!((60..2900).all(|y| found.get_pixel(628, y).0 == [252, 252, 252, 255] && *found.get_pixel(638, y) == INK));
    }

    #[test]
    fn a_sidebar_is_there_once() {
        let side = |on: &mut RgbaImage| {
            fill(on, Box2::new(0, 0, 150, 480), Rgba([244, 245, 247, 255]));
            fill(on, Box2::new(149, 0, 150, 9999), Rgba([210, 210, 215, 255]));
            fill(on, Box2::new(0, 480, 149, 9999), Rgba([244, 245, 247, 255]));
            (0..20).for_each(|at| words(on, Box2::new(12, 10 + at * 22, 130, 30 + at * 22), at as u64 % 7 + 50));
        };
        let page = page(700, 3500, 180, 660);
        let pc = pc(page.clone(), 700, 480, over(move |on, _, _| side(on)));
        let mut wanted = page;
        side(&mut wanted);
        same(&all(&pc).picture, &wanted);
    }

    /// Rows that are all the same but for a number, or altogether.
    fn table(high: u32, numbers: bool, lines: i32) -> RgbaImage {
        let mut page = RgbaImage::from_pixel(600, high, WHITE);
        words(&mut page, Box2::new(40, 20, 300, 40), 1);
        for row in 0..lines {
            let y = 60 + row * 32;
            fill(&mut page, Box2::new(20, y, 580, y + 1), Rgba([220, 220, 220, 255]));
            (0..4).for_each(|at| words(&mut page, Box2::new(120 + at * 110, y + 8, 200 + at * 110, y + 28), at as u64 + 11));
            if numbers {
                words(&mut page, Box2::new(30, y + 8, 70, y + 28), row as u64 + 500);
            }
        }
        page
    }

    #[test]
    fn a_table_with_the_same_words_on_each_row_comes_out() {
        let page = table(4000, true, 120);
        same(&all(&pc(page.clone(), 600, 480, Ways::default())).picture, &page);
    }

    #[test]
    fn a_table_where_every_row_is_the_same_comes_out_by_how_far_it_went_before() {
        let mut page = table(4000, false, 110);
        fill(&mut page, Box2::new(0, 3100, 600, 4000), WHITE);
        [3300, 3700].iter().for_each(|y| words(&mut page, Box2::new(40, *y, 300, y + 20), 8));
        same(&all(&pc(page.clone(), 600, 480, Ways::default())).picture, &page);
        // One where a turn of the wheel is exactly some rows, so that nothing seems to move for a while.
        (0..30).for_each(|at| words(&mut page, Box2::new(40, at * 20, 560, at * 20 + 18), at as u64 + 40));
        let ways = Ways { notch: 96, ..Default::default() };
        same(&all(&pc(page.clone(), 600, 480, ways)).picture, &page);
    }

    #[test]
    fn a_blank_stretch_higher_than_the_screen_isnt_the_end() {
        let mut long = page(600, 4000, 40, 560);
        fill(&mut long, Box2::new(0, 900, 600, 2500), WHITE);
        same(&all(&pc(long.clone(), 600, 480, Ways::default())).picture, &long);
        let mut lines = RgbaImage::from_pixel(600, 3000, WHITE);
        words(&mut lines, Box2::new(40, 100, 500, 120), 3);
        (1..60).for_each(|at| fill(&mut lines, Box2::new(40, 200 + at * 40, 560, 201 + at * 40), INK));
        words(&mut lines, Box2::new(40, 2800, 500, 2820), 4);
        same(&all(&pc(lines.clone(), 600, 480, Ways::default())).picture, &lines);
    }

    #[test]
    fn what_moves_by_itself_doesnt_matter() {
        let page = page(640, 3200, 40, 600);
        // A caret, a ring that turns and a small video, all at a fixed place.
        let paint = |on: &mut RgbaImage, _: i32, looks: u32| {
            if looks % 6 < 3 {
                fill(on, Box2::new(300, 200, 302, 218), INK);
            }
            let turn = [(0, 0), (8, 0), (8, 8), (0, 8)][looks as usize % 4];
            fill(on, Box2::new(500 + turn.0, 430 + turn.1, 508 + turn.0, 438 + turn.1), INK);
            let mut seed = u64::from(looks);
            for (x, y) in (300..420).flat_map(|y| (440..600).map(move |x| (x, y))) {
                on.put_pixel(x, y, Rgba([next(&mut seed) as u8, 90, 120, 255]));
            }
        };
        let long = all(&pc(page.clone(), 640, 480, over(paint)));
        assert_eq!((long.picture.dimensions(), long.but), (page.dimensions(), None));
        // Beside them it's all there.
        let left = |of: &RgbaImage| image::imageops::crop_imm(of, 0, 0, 299, 3200).to_image();
        same(&left(&long.picture), &left(&page));
    }

    #[test]
    fn a_page_with_a_video_on_it_ends_where_it_ends() {
        let page = page(640, 1500, 40, 600);
        let paint = |on: &mut RgbaImage, down: i32, looks: u32| {
            let mut seed = u64::from(looks);
            for (x, y) in (1100 - down..1400 - down).flat_map(|y| (100..560).map(move |x| (x, y))).filter(|(_, y)| (0..480).contains(y)) {
                on.put_pixel(x as u32, y as u32, Rgba([next(&mut seed) as u8, 90, 120, 255]));
            }
        };
        let long = all(&pc(page.clone(), 640, 480, over(paint)));
        assert_eq!((long.picture.dimensions(), long.but), (page.dimensions(), None));
        let top = |of: &RgbaImage| image::imageops::crop_imm(of, 0, 0, 640, 1100).to_image();
        same(&top(&long.picture), &top(&page));
    }

    #[test]
    fn pictures_that_come_later_are_there_in_the_end() {
        let page = page(640, 3000, 40, 600);
        let paint = |on: &mut RgbaImage, down: i32, late: bool| {
            // They're grey until they're in the upper half.
            for top in [300, 1300, 2300].map(|top| top - down) {
                fill(on, Box2::new(60, top, 400, top + 120), if late && top > 240 { Rgba([230, 230, 230, 255]) } else { Rgba([90, 160, 90, 255]) });
            }
        };
        let long = all(&pc(page.clone(), 640, 480, over(move |on, down, _| paint(on, down, true))));
        let mut wanted = page;
        paint(&mut wanted, 0, false);
        same(&long.picture, &wanted);
    }

    #[test]
    fn a_short_last_step_is_no_more_than_that() {
        for more in [1, 7, 99, 101, 250] {
            let page = page(500, 1200 + more, 20, 480);
            same(&all(&pc(page.clone(), 500, 400, Ways::default())).picture, &page);
        }
    }

    #[test]
    fn a_page_without_an_end_stops_at_the_highest() {
        let page = page(200, 9000, 10, 190);
        let pc = pc(page.clone(), 200, 300, Ways::default());
        let how = How { most: 5000, ..how() };
        let long = take(&pc, Box2::new(0, 0, 200, 300), &how, &mut |_| true).unwrap();
        same(&long.picture, &image::imageops::crop_imm(&page, 0, 0, 200, 5000).to_image());
        assert!(long.but.unwrap().contains("5000"));
    }

    #[test]
    fn what_doesnt_scroll_says_so() {
        let still = |pc: &MadeUp| take(pc, Box2::new(0, 0, 400, 300), &how(), &mut |_| true).err();
        let pc = pc(page(400, 300, 20, 380), 400, 300, Ways::default());
        assert_eq!(still(&pc).unwrap(), "That part doesn’t scroll");
        assert_eq!(pc.pointer(), pc.grab.pointer);
        assert!(take(&pc, Box2::new(0, 0, 400, 5), &how(), &mut |_| true).is_err());
    }

    #[test]
    fn at_the_end_already_its_only_what_can_be_seen() {
        let page = page(400, 2000, 20, 380);
        let pc = pc(page.clone(), 400, 300, Ways::default());
        *pc.page.as_ref().unwrap().1.lock().unwrap() = 1700;
        let long = all(&pc);
        same(&long.picture, &image::imageops::crop_imm(&page, 0, 1700, 400, 300).to_image());
        assert!(long.but.is_some());
    }

    #[test]
    fn it_can_go_to_the_top_first() {
        let page = page(400, 6000, 20, 380);
        let pc = pc(page.clone(), 400, 300, Ways { glide: 700, ..Default::default() });
        *pc.page.as_ref().unwrap().1.lock().unwrap() = 4800;
        let long = take(&pc, Box2::new(0, 0, 400, 300), &How { to_top: true, ..how() }, &mut |_| true).unwrap();
        same(&long.picture, &page);
    }

    #[test]
    fn stopping_halfway_keeps_what_there_is() {
        let page = page(480, 4000, 20, 460);
        let pc = pc(page.clone(), 480, 400, Ways::default());
        let mut highs = Vec::new();
        let long = take(&pc, Box2::new(0, 0, 480, 400), &how(), &mut |step| {
            assert_eq!(step.added.width(), PREVIEW);
            highs.push((step.high, step.added.height()));
            step.high < 1500
        });
        let long = long.unwrap();
        same(&long.picture, &image::imageops::crop_imm(&page, 0, 0, 480, long.picture.height()).to_image());
        assert!(long.but.is_none() && (1500..2000).contains(&long.picture.height()));
        assert_eq!((highs[0], highs.last().unwrap().0), ((400, 200), long.picture.height()));
        assert!(highs.windows(2).all(|two| (two[1].1 * 2).abs_diff(two[1].0 - two[0].0) <= 1), "{highs:?}");
    }

    #[test]
    fn it_can_be_stopped_while_nothing_moves() {
        let pc = pc(page(400, 300, 20, 380), 400, 300, Ways::default());
        let long = take(&pc, Box2::new(0, 0, 400, 300), &how(), &mut |step| step.added.height() > 0);
        assert_eq!((long.unwrap().picture.height(), pc.take().iter().filter(|did| matches!(did, Did::Wheeled(_))).count()), (300, 1));
    }

    #[test]
    fn where_nothing_fits_it_keeps_what_was_good() {
        let page = page(480, 4000, 20, 460);
        // From some point on it's something else at every look at another place.
        let pc = pc(page.clone(), 480, 400, over(|on, down, _| if down > 1500 {
            let mut seed = down as u64;
            on.pixels_mut().for_each(|dot| *dot = Rgba([next(&mut seed) as u8, 0, 9, 255]));
        }));
        let long = all(&pc);
        assert_eq!(long.but.as_deref(), Some("It stopped where two parts didn’t fit together"));
        assert!(long.picture.height() > 1500);
        same(&long.picture, &image::imageops::crop_imm(&page, 0, 0, 480, long.picture.height()).to_image());
    }

    /// Shows this part of a page instead of what's there.
    fn show(on: &mut RgbaImage, page: &RgbaImage, down: i32) {
        let part = image::imageops::crop_imm(page, 0, down as u32, on.width(), on.height()).to_image();
        *on = part;
    }

    #[test]
    fn what_scrolls_around_it_after_the_end_isnt_taken() {
        // Inside a window of its own the page ends at 1300. After a turn that does nothing, all of the window moves.
        let page = page(640, 4000, 40, 600);
        let inside = page.clone();
        let pc = pc(page.clone(), 640, 480, over(move |on, down, _| {
            show(on, &inside, down.min(1300));
            header(on);
            footer(on);
            let more = down - 1300 - 250;
            if more > 0 {
                let mut window = RgbaImage::from_pixel(640, 1000 + more as u32, Rgba([90, 90, 90, 255]));
                image::imageops::replace(&mut window, on, 0, 0);
                show(on, &window, more);
            }
        }));
        let mut wanted = image::imageops::crop_imm(&page, 0, 0, 640, 1780).to_image();
        header(&mut wanted);
        footer(&mut wanted);
        same(&all(&pc).picture, &wanted);
    }

    #[test]
    fn a_box_that_catches_the_wheel_isnt_the_page() {
        // While the page is at 1100, a box on it gets the wheel until its own end.
        let page = page(640, 3250, 40, 600);
        let (mut inside, list) = (page.clone(), self::page(200, 900, 5, 195));
        fill(&mut inside, Box2::new(99, 1249, 301, 1401), INK);
        let wanted = inside.clone();
        let pc = pc(page, 640, 480, over(move |on, down, _| {
            let inner = (down - 1100).clamp(0, 250);
            let part = image::imageops::crop_imm(&list, 0, inner as u32, 200, 150).to_image();
            let mut now = inside.clone();
            image::imageops::replace(&mut now, &part, 100, 1250);
            show(on, &now, down - inner);
        }));
        let found = all(&pc);
        assert_eq!(found.but, None);
        // Beside the box it's as it should be.
        let right = |of: &RgbaImage| image::imageops::crop_imm(of, 301, 0, 339, 3000).to_image();
        same(&right(&found.picture), &right(&wanted));
    }

    #[test]
    fn a_big_turn_of_the_wheel_in_a_low_area_is_no_trouble() {
        let page = page(480, 2000, 20, 460);
        same(&all(&pc(page.clone(), 480, 170, Ways { notch: 120, ..Default::default() })).picture, &page);
    }

    #[test]
    fn matching_is_quick() {
        let page = page(1600, 3000, 60, 1540);
        let at = |y| image::imageops::crop_imm(&page, 0, y, 1600, 1200).to_image();
        let (a, b) = (at(0), at(613));
        let start = Instant::now();
        let (a, b) = (Look::new(a, 0..1600), Look::new(b, 0..1600));
        let looked = start.elapsed();
        assert!(matches!(went(&a, &b, &[false; 1200], None), Went::By { far: 613, sure: true, .. }));
        println!("two looks {looked:?}, matched {:?}", start.elapsed() - looked);
        assert!(start.elapsed() < Duration::from_millis(1500));
    }

    /// Everything at once, in many sizes: what stays where it is, what goes along, and how far a turn goes.
    #[test]
    fn many_kinds_of_pages_come_out() {
        let seeds = std::env::var("SEEDS").ok().and_then(|many| many.parse().ok()).unwrap_or(12);
        let mut wrong = Vec::new();
        for seed in 1..=seeds {
            let mut dice = seed;
            let mut any = |from: i32, to: i32| from + (next(&mut dice) % (to - from) as u64) as i32;
            let (wide, high) = (any(420, 900), any(300, 700));
            let long = high + any(40, 4000);
            let (head, foot, side, bar, button) = (any(0, 2) > 0, any(0, 2) > 0, any(0, 3) == 0, any(0, 2) > 0, any(0, 3) == 0);
            let ways = Ways { notch: [48, 57, 100, 120, 125, 150][any(0, 6) as usize], glide: [0, 0, 23, 90][any(0, 4) as usize], ..Default::default() };
            let from = if side { 170 } else { any(5, 60) };
            let mut page = page(wide as u32, long as u32, from, wide - any(20, 60));
            // The same page would be the same each time.
            for y in (0..long).step_by(20) {
                if any(0, 3) == 0 {
                    fill(&mut page, Box2::new(from, y, wide - 20, y + 20), WHITE);
                    words(&mut page, Box2::new(from, y, from + any(30, 240), y + 18), any(0, 9999) as u64);
                }
            }
            let paint = move |on: &mut RgbaImage| {
                let end = on.height() as i32;
                if side {
                    fill(on, Box2::new(0, 0, 150, end), Rgba([244, 245, 247, 255]));
                    (0..(high - 40) / 24).for_each(|at| words(on, Box2::new(12, 4 + at * 24, 130, 24 + at * 24), at as u64 % 7 + 50));
                }
                if button {
                    fill(on, Box2::new(wide - 90, end - 90, wide - 50, end - 50), Rgba([20, 120, 220, 255]));
                }
                if head {
                    header(on);
                }
                if foot {
                    footer(on);
                }
            };
            let pc = pc(page.clone(), wide as u32, high as u32, Ways { over: Some(Box::new(move |on, down, _| {
                paint(on);
                if bar {
                    scroll_bar(on, down, long);
                }
            })), ..ways });
            let found = all(&pc);
            paint(&mut page);
            // How wide it is depends on whether the bar moved far enough to be known.
            let to = (wide as u32 - 15).min(found.picture.width());
            let cut = |of: &RgbaImage| image::imageops::crop_imm(of, 0, 0, to, of.height()).to_image();
            let (a, b) = (cut(&found.picture), cut(&page));
            if a != b || found.but.is_some() {
                let row = a.rows().zip(b.rows()).position(|(a, b)| !a.eq(b));
                wrong.push(format!("{seed}: {wide}x{high} of {long}, header {head} footer {foot} side {side} bar {bar} button {button}, got {} high, wrong from {row:?}, {:?}", a.height(), found.but));
            }
        }
        assert!(wrong.is_empty(), "{} of {seeds}\n{}", wrong.len(), wrong.join("\n"));
    }
}
