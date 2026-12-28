//! Sums on sound: what a device gives becomes 48,000 pairs a second, kept in time with the clock and mixed together.

use std::{collections::VecDeque, f64::consts::PI, time::Duration};

pub const RATE: u32 = 48_000;
/// Left and right.
pub type Pair = [f32; 2];

/// How many pairs fit in this time.
pub fn pairs(long: Duration) -> u64 {
    (long.as_nanos() * u128::from(RATE) / 1_000_000_000) as u64
}

pub fn lasts(pairs: u64) -> Duration {
    Duration::from_nanos((u128::from(pairs) * 1_000_000_000).div_ceil(u128::from(RATE)) as u64)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind { Float, Whole16, Whole24, Whole32 }

/// How a device gives its sound.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub kind: Kind,
    pub rate: u32,
    /// How much of each channel goes left and right.
    gains: Vec<Pair>,
}

impl Shape {
    /// `mask` tells which speakers the channels are for, in Windows' own way, or is nought.
    pub fn new(kind: Kind, rate: u32, channels: u32, mask: u32) -> Option<Self> {
        if !(4000..=768_000).contains(&rate) || !(1..=64).contains(&channels) {
            return None;
        }
        let usual = match channels {
            1 => 0x4,
            2 => 0x3,
            3 => 0x7,
            4 => 0x33,
            5 => 0x37,
            6 => 0x3F,
            8 => 0x63F,
            _ => 0,
        };
        let mask = if mask.count_ones() == channels { mask } else { usual };
        let mut speakers = (0..18).filter(|at| mask & (1 << at) != 0);
        let mut gains: Vec<Pair> = (0..channels)
            .map(|at| match speakers.next() {
                _ if channels == 1 => [1.0, 1.0],
                // The front ones, then the middle, then what's behind and beside.
                Some(0) => [1.0, 0.0],
                Some(1) => [0.0, 1.0],
                Some(2) => [0.7, 0.7],
                Some(4 | 6 | 9 | 12 | 15) => [0.7, 0.0],
                Some(5 | 7 | 10 | 14 | 17) => [0.0, 0.7],
                Some(8) => [0.5, 0.5],
                Some(_) => [0.0, 0.0],
                None if at == 0 => [1.0, 0.0],
                None if at == 1 => [0.0, 1.0],
                None => [0.0, 0.0],
            })
            .collect();
        // Speakers none of which are left or right are still heard.
        if gains.iter().all(|gain| *gain == [0.0, 0.0]) {
            gains.fill([1.0, 1.0]);
        }
        Some(Self { kind, rate, gains })
    }

    fn bytes(&self) -> usize {
        match self.kind {
            Kind::Whole16 => 2,
            Kind::Whole24 => 3,
            Kind::Float | Kind::Whole32 => 4,
        }
    }

    /// How long a sample of all channels is, in bytes.
    pub fn block(&self) -> usize {
        self.bytes() * self.gains.len()
    }

    pub fn read(&self, bytes: &[u8]) -> Vec<Pair> {
        let one = |b: &[u8]| match self.kind {
            Kind::Float => Some(f32::from_le_bytes([b[0], b[1], b[2], b[3]])).filter(|x| x.is_finite()).unwrap_or(0.0),
            Kind::Whole16 => f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0,
            Kind::Whole24 => i32::from_le_bytes([0, b[0], b[1], b[2]]) as f32 / 2_147_483_648.0,
            Kind::Whole32 => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2_147_483_648.0,
        };
        let mix = |all: &[u8]| all.chunks_exact(self.bytes()).zip(&self.gains).fold([0.0; 2], |sum, (b, gain)| [sum[0] + one(b) * gain[0], sum[1] + one(b) * gain[1]]);
        bytes.chunks_exact(self.block()).map(mix).collect()
    }
}

/// How finely the table is cut between two samples.
const STEPS: usize = 256;

/// Changes how many samples there are a second. How much may differ a little from one call to the next.
struct Change {
    /// For each place between two samples, how much the ones around it count.
    table: Vec<Vec<f32>>,
    half: usize,
    old: Vec<Pair>,
    at: f64,
}

impl Change {
    fn new(from: u32) -> Self {
        let low = (f64::from(RATE) / f64::from(from)).min(1.0) * 0.94;
        let half = (16.0 / low).ceil() as usize;
        let weight = |away: f64| {
            let edge = away / half as f64;
            if edge.abs() >= 1.0 {
                return 0.0;
            }
            let wave = if away == 0.0 { 1.0 } else { (PI * low * away).sin() / (PI * low * away) };
            wave * (0.42 + 0.5 * (PI * edge).cos() + 0.08 * (2.0 * PI * edge).cos())
        };
        let table = (0..=STEPS)
            .map(|step| {
                let row: Vec<f64> = (0..half * 2).map(|at| weight(at as f64 + 1.0 - half as f64 - step as f64 / STEPS as f64)).collect();
                let all: f64 = row.iter().sum();
                row.into_iter().map(|one| (one / all) as f32).collect()
            })
            .collect();
        Self { table, half, old: vec![[0.0; 2]; half], at: half as f64 }
    }

    /// `step` is how far to go through the old samples for each new one.
    fn run(&mut self, new: &[Pair], step: f64, mut out: impl FnMut(Pair)) {
        self.old.extend_from_slice(new);
        while self.at as usize + self.half < self.old.len() {
            let (whole, part) = (self.at as usize, self.at.fract() * STEPS as f64);
            let (row, more) = (part as usize, part.fract() as f32);
            let mut sum = [0.0f32; 2];
            let around = &self.old[whole + 1 - self.half..][..self.half * 2];
            for ((pair, a), b) in around.iter().zip(&self.table[row]).zip(&self.table[row + 1]) {
                let much = a + (b - a) * more;
                sum = [sum[0] + pair[0] * much, sum[1] + pair[1] * much];
            }
            out(sum);
            self.at += step;
        }
        let over = (self.at as usize + 1 - self.half).min(self.old.len());
        self.old.drain(..over);
        self.at -= over as f64;
    }

    /// The last ones, which waited for what comes after them.
    fn end(&mut self, step: f64, out: impl FnMut(Pair)) {
        self.run(&vec![[0.0; 2]; self.half], step, out);
        self.old = vec![[0.0; 2]; self.half];
        self.at = self.half as f64;
    }
}

/// So far from its time that it isn't the device's clock but a gap: a twentieth of a second.
const GAP: f64 = RATE as f64 / 20.0;

/// What one device gave, each sample in its place in the recording. Where it gave nothing there's silence.
pub struct Track {
    from: u32,
    change: Change,
    out: VecDeque<Pair>,
    /// The place of the first one in `out`, and of the one that's written next.
    base: u64,
    wrote: u64,
    /// These are left out before the next one's written.
    skip: u64,
    /// Where the next sample goes that's put in.
    next: Option<f64>,
    /// How far it's off by now, in the long run.
    off: f64,
}

impl Track {
    pub fn new(from: u32, base: u64) -> Self {
        Self { from, change: Change::new(from), out: VecDeque::new(), base, wrote: base, skip: 0, next: None, off: 0.0 }
    }

    fn write(&mut self, by: impl FnOnce(&mut Change, &mut dyn FnMut(Pair))) {
        let Self { change, out, base, wrote, skip, .. } = self;
        by(change, &mut |pair| {
            if *skip > 0 {
                *skip -= 1;
                return;
            }
            if *wrote >= *base {
                out.push_back(pair);
            }
            *wrote += 1;
        });
    }

    /// Goes on somewhere else.
    fn jump(&mut self, at: f64) {
        let step = f64::from(self.from) / f64::from(RATE);
        if self.next.take().is_some() {
            self.write(|change, out| change.end(step, out));
        }
        let to = at.max(0.0).round() as u64;
        self.skip = self.wrote.saturating_sub(to);
        if to > self.wrote {
            let from = self.wrote.max(self.base).min(to);
            self.out.extend(std::iter::repeat_n([0.0; 2], (to - from) as usize));
            self.wrote = to;
        }
        (self.next, self.off) = (Some(at), 0.0);
    }

    /// What's put in from here on has another rate, as it's from another device.
    pub fn device(&mut self, from: u32) {
        if self.next.is_some() {
            let step = f64::from(self.from) / f64::from(RATE);
            self.write(|change, out| change.end(step, out));
        }
        (self.from, self.change, self.next, self.off) = (from, Change::new(from), None, 0.0);
    }

    /// `at` is where the clock says the first of these goes, if it says.
    pub fn put(&mut self, at: Option<f64>, new: &[Pair]) {
        let at = at.unwrap_or_else(|| self.next.unwrap_or(self.wrote.max(self.base) as f64));
        if self.next.is_none_or(|next| (at - next).abs() > GAP) {
            self.jump(at);
        }
        let next = self.next.unwrap_or(at);
        // The device's clock is never quite the PC's. It's followed so gently that nobody hears it.
        self.off += (at - next - self.off) * 0.05;
        let much = f64::from(RATE) / f64::from(self.from) * (1.0 + (self.off / f64::from(RATE * 2)).clamp(-0.005, 0.005));
        self.write(|change, out| change.run(new, 1.0 / much, out));
        self.next = Some(next + new.len() as f64 * much);
    }

    /// Everything before this place, with silence where nothing came.
    fn take(&mut self, to: u64) -> impl Iterator<Item = Pair> {
        let many = to.saturating_sub(self.base) as usize;
        self.base = self.base.max(to);
        let there = many.min(self.out.len());
        self.out.drain(..there).chain(std::iter::repeat_n([0.0; 2], many - there))
    }
}

/// All devices together.
#[derive(Default)]
pub struct Mixer {
    pub tracks: Vec<Track>,
    /// How far it's done.
    pub at: u64,
}

impl Mixer {
    /// Left and right in turn, up to this place.
    pub fn take(&mut self, to: u64) -> Vec<i16> {
        let mut sum = vec![[0.0f32; 2]; to.saturating_sub(self.at) as usize];
        self.at = self.at.max(to);
        for track in &mut self.tracks {
            sum.iter_mut().zip(track.take(to)).for_each(|(sum, one)| *sum = [sum[0] + one[0], sum[1] + one[1]]);
        }
        sum.into_iter().flatten().map(|one| (one.clamp(-1.0, 1.0) * 32_767.0).round() as i16).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tone, by its place in time.
    fn tone(at: f64, rate: f64, pitch: f64) -> Pair {
        [(2.0 * PI * pitch * at / rate).sin() as f32 * 0.5; 2]
    }

    #[test]
    fn every_way_a_device_gives_sound_is_read() {
        let shape = |kind| Shape::new(kind, 48_000, 2, 0).unwrap();
        assert_eq!(shape(Kind::Float).read(&[0.5f32.to_le_bytes(), (-0.25f32).to_le_bytes()].concat()), [[0.5, -0.25]]);
        assert_eq!(shape(Kind::Whole16).read(&[0, 0x40, 0, 0xE0, 9]), [[0.5, -0.25]]);
        assert_eq!(shape(Kind::Whole24).read(&[0, 0, 0x40, 0, 0, 0xE0]), [[0.5, -0.25]]);
        assert_eq!(shape(Kind::Whole32).read(&[0, 0, 0, 0x40, 0, 0, 0, 0xE0]), [[0.5, -0.25]]);
        assert_eq!(shape(Kind::Float).read(&[f32::NAN.to_le_bytes(), 1f32.to_le_bytes()].concat()), [[0.0, 1.0]]);
        assert!(Shape::new(Kind::Float, 0, 2, 0).is_none() && Shape::new(Kind::Float, 48_000, 0, 0).is_none());
    }

    #[test]
    fn one_channel_goes_both_ways_and_many_become_two() {
        assert_eq!(Shape::new(Kind::Whole16, 16_000, 1, 0).unwrap().read(&[0, 0x40]), [[0.5, 0.5]]);
        // Front left, front right, middle, bass, and two behind.
        let shape = Shape::new(Kind::Float, 48_000, 6, 0x3F).unwrap();
        let only = |which: usize| shape.read(&(0..6).flat_map(|at| f32::from(u8::from(at == which)).to_le_bytes()).collect::<Vec<_>>())[0];
        assert_eq!([only(0), only(1), only(2), only(3), only(4), only(5)], [[1.0, 0.0], [0.0, 1.0], [0.7, 0.7], [0.0, 0.0], [0.7, 0.0], [0.0, 0.7]]);
        // A mask that doesn't fit the channels says nothing.
        assert_eq!(Shape::new(Kind::Float, 48_000, 2, 0x3F).unwrap(), Shape::new(Kind::Float, 48_000, 2, 0x3).unwrap());
    }

    #[test]
    fn a_tone_keeps_its_pitch_and_place_from_any_rate() {
        for rate in [16_000u32, 44_100, 48_000, 96_000, 192_000] {
            let mut mixer = Mixer { tracks: vec![Track::new(rate, 0)], at: 0 };
            let all: Vec<Pair> = (0..rate).map(|at| tone(f64::from(at), f64::from(rate), 440.0)).collect();
            let part = rate as usize / 100;
            for (at, some) in all.chunks(part).enumerate() {
                mixer.tracks[0].put(Some(at as f64 * 480.0), some);
            }
            let got = mixer.take(48_000);
            assert_eq!(got.len(), 96_000);
            for at in 1000..46_000 {
                let want = tone(at as f64, 48_000.0, 440.0)[0] * 32_767.0;
                assert!((f32::from(got[at * 2]) - want).abs() < 200.0, "{rate} at {at}: {} for {want}", got[at * 2]);
            }
        }
    }

    #[test]
    fn what_is_too_high_to_be_heard_doesnt_come_back_as_something_else() {
        let mut mixer = Mixer { tracks: vec![Track::new(96_000, 0)], at: 0 };
        let all: Vec<Pair> = (0..96_000).map(|at| tone(f64::from(at), 96_000.0, 30_000.0)).collect();
        mixer.tracks[0].put(Some(0.0), &all);
        assert!(mixer.take(47_000)[2000..].iter().all(|one| one.abs() < 60));
    }

    #[test]
    fn a_time_without_sound_is_silent_and_what_comes_after_is_in_its_place() {
        let mut mixer = Mixer { tracks: vec![Track::new(48_000, 0)], at: 0 };
        mixer.tracks[0].put(Some(0.0), &[[0.5; 2]; 4800]);
        assert_eq!(mixer.take(24_000).len(), 48_000);
        // Nothing for a second, and then again.
        mixer.tracks[0].put(Some(48_000.0), &[[0.25; 2]; 4800]);
        let got = mixer.take(60_000);
        let loud = |at: usize| got[(at - 24_000) * 2] > 4000;
        assert_eq!(got.len(), 72_000);
        assert!(!loud(47_980) && loud(48_020) && loud(52_700) && !loud(52_900));
    }

    #[test]
    fn what_comes_too_late_is_left_out_and_shifts_nothing() {
        let mut mixer = Mixer { tracks: vec![Track::new(48_000, 0)], at: 0 };
        mixer.take(10_000);
        mixer.tracks[0].put(Some(8000.0), &(0..4000).map(|at| [if at < 3000 { 0.1 } else { 0.9 }; 2]).collect::<Vec<_>>());
        let got = mixer.take(12_000);
        assert!(got[900 * 2] < 5000 && got[1100 * 2] > 25_000);
    }

    #[test]
    fn a_clock_that_goes_wrong_a_little_never_drifts_away() {
        // The device gives 48,010 a second instead of 48,000, for ten minutes.
        let (mut mixer, mut fed, mut most) = (Mixer { tracks: vec![Track::new(48_000, 0)], at: 0 }, 0u64, 0f64);
        for tick in 0..60_000u64 {
            let until = (tick + 1) * 48_010 / 100;
            let new = vec![[0.0; 2]; (until - fed) as usize];
            let at = fed as f64 * 48_000.0 / 48_010.0;
            mixer.tracks[0].put(Some(at), &new);
            fed = until;
            most = most.max((mixer.tracks[0].next.unwrap() - fed as f64 * 48_000.0 / 48_010.0).abs());
            mixer.take(tick * 480);
        }
        assert!(most < 48.0, "{most}");
    }

    #[test]
    fn another_device_goes_on_where_it_comes_in() {
        let mut mixer = Mixer { tracks: vec![Track::new(48_000, 0)], at: 0 };
        mixer.tracks[0].put(Some(0.0), &[[0.5; 2]; 4800]);
        mixer.tracks[0].device(16_000);
        mixer.tracks[0].put(Some(9600.0), &[[0.5; 2]; 1600]);
        let got = mixer.take(15_000);
        let loud = |at: usize| got[at * 2] > 14_000;
        assert!(loud(100) && loud(4700) && !loud(4900) && !loud(9500) && loud(9700) && loud(14_300) && !loud(14_500));
    }

    #[test]
    fn two_devices_are_heard_together_and_never_wrap_around() {
        let mut mixer = Mixer { tracks: vec![Track::new(48_000, 0), Track::new(48_000, 0)], at: 0 };
        mixer.tracks[0].put(Some(0.0), &[[0.25, 0.75]; 2000]);
        mixer.tracks[1].put(Some(0.0), &[[0.25, 0.75]; 2000]);
        let got = mixer.take(1000);
        assert!((i32::from(got[1000]) - 16_384).abs() < 20 && got[1001] == 32_767);
        assert_eq!((pairs(Duration::from_millis(500)), lasts(24_000)), (24_000, Duration::from_millis(500)));
    }
}
