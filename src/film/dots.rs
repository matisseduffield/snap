//! Sums on the dots of a frame: how big it gets, making it smaller, what's drawn on it, and the colours a video wants.
//! Four bytes a dot, blue first. The fourth means nothing.

use super::Reel;
use crate::marks::Box2;
use image::RgbaImage;
use std::time::Duration;

/// The most that every player can be trusted with.
const LONGEST: f64 = 4096.0;
const MOST: f64 = 4096.0 * 2304.0;

/// What's taken from the screen, and how big it gets in the file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub from: (u32, u32),
    pub to: (u32, u32),
    /// It had to be made smaller than was asked.
    pub less: bool,
}

pub fn size(reel: Reel, wide: u32, high: u32, scale: u32) -> Size {
    let mut by = f64::from(scale.clamp(1, 100)) / 100.0;
    let mut less = false;
    if reel == Reel::Video {
        let (w, h) = (f64::from(wide.max(1)) * by, f64::from(high.max(1)) * by);
        let fits = (LONGEST / w.max(h)).min((MOST / (w * h)).sqrt());
        less = fits < 1.0;
        by *= fits.min(1.0);
    }
    // A video needs even sizes.
    let whole = |many: u32| if reel == Reel::Video { (many & !1).max(2) } else { many.max(1) };
    if by >= 1.0 {
        let size = (whole(wide), whole(high));
        return Size { from: size, to: size, less };
    }
    let small = |many: u32| whole((f64::from(many) * by + 1e-6).round() as u32);
    Size { from: (wide, high), to: (small(wide), small(high)), less }
}

/// Bits a second. Twice the frames doesn't need twice the bits, as they differ less.
pub fn bits(wide: u32, high: u32, rate: u32, quality: u32) -> u32 {
    let frames = 30.0 * (f64::from(rate.max(1)) / 30.0).powf(0.6);
    let each = 0.02 * 2f64.powf(f64::from(quality.min(100)) / 25.0);
    (f64::from(wide) * f64::from(high) * frames * each).clamp(400_000.0, 100_000_000.0) as u32
}

/// How a video spends its bits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spend {
    /// All that `bits` allows, whether anything moves or not.
    All,
    /// At most those, and no frame finer than this. That's H.264's own scale: 0 is every dot as it was, 51 the coarsest, and 6 more
    /// are half the bits. A still screen then takes little, and a wild one no more than it's allowed.
    Floor(u32),
    /// Every frame just as fine, whatever it takes.
    Even(u32),
}

/// How fine a frame gets at most. What's finer than that can't be seen.
pub fn finest(quality: u32) -> u32 {
    (23.0 - (f64::from(quality.min(100)) - 70.0) * 6.0 / 25.0).round().min(28.0) as u32
}

/// For each new dot, the first old one it covers and how much of each counts, 256 together.
fn shares(from: usize, to: usize) -> Vec<(usize, Vec<u16>)> {
    let one = |at: usize| {
        let (start, end) = (at * from, (at + 1) * from);
        // Rounded so that they always make 256: each gets what the ones up to it should have, less what those got.
        let part = |old: usize| ((((old + 1) * to).min(end) - start) * 512 + from) / (from * 2);
        let first = start / to;
        let mut done = 0;
        let all = (first..end.div_ceil(to)).map(|old| (part(old) - std::mem::replace(&mut done, part(old))) as u16);
        (first, all.collect())
    };
    (0..to).map(one).collect()
}

/// Makes a frame smaller. Each new dot is the mean of all the old ones it covers.
pub struct Shrink {
    across: Vec<(usize, Vec<u16>)>,
    down: Vec<(usize, Vec<u16>)>,
    /// One new row that's still as wide as the old ones, 256 times as bright.
    row: Vec<u16>,
}

impl Shrink {
    pub fn new(from: (u32, u32), to: (u32, u32)) -> Self {
        let shares = |from: u32, to: u32| shares(from as usize, to.min(from) as usize);
        Self { across: shares(from.0, to.0), down: shares(from.1, to.1), row: vec![0; from.0 as usize * 4] }
    }

    pub fn run(&mut self, dots: &[u8], out: &mut Vec<u8>) {
        let long = self.row.len();
        out.resize(self.across.len() * self.down.len() * 4, 255);
        for (out, (first, shares)) in out.chunks_exact_mut(self.across.len() * 4).zip(&self.down) {
            for (at, (share, old)) in shares.iter().zip(dots[first * long..].chunks_exact(long)).enumerate() {
                if at == 0 {
                    self.row.iter_mut().zip(old).for_each(|(sum, dot)| *sum = u16::from(*dot) * share);
                } else {
                    self.row.iter_mut().zip(old).for_each(|(sum, dot)| *sum += u16::from(*dot) * share);
                }
            }
            for (out, (first, shares)) in out.as_chunks_mut::<4>().0.iter_mut().zip(&self.across) {
                let mut sum = [1u32 << 15; 4];
                for (dot, share) in self.row.as_chunks::<4>().0[*first..].iter().zip(shares) {
                    let share = u32::from(*share);
                    sum = std::array::from_fn(|at| sum[at] + u32::from(dot[at]) * share);
                }
                *out = sum.map(|sum| (sum >> 16) as u8);
            }
        }
    }
}

/// The dots as a video keeps them: how bright each is, then the colour of each four, in the limits of BT.709.
pub fn nv12(dots: &[u8], wide: usize, high: usize, out: &mut [u8]) {
    let (bright, colour) = out[..wide * high * 3 / 2].split_at_mut(wide * high);
    // Whole dots at a time, as that's what the processor does many of at once.
    for (dot, out) in dots.as_chunks::<4>().0.iter().zip(bright) {
        let dot = u32::from_le_bytes(*dot);
        *out = (((dot & 255) * 16 + (dot >> 8 & 255) * 157 + (dot >> 16 & 255) * 47 + 128 + 16 * 256) >> 8) as u8;
    }
    for (lines, out) in dots.chunks_exact(wide * 8).zip(colour.chunks_exact_mut(wide)) {
        let (above, below) = lines.split_at(wide * 4);
        for ((a, b), out) in above.as_chunks::<8>().0.iter().zip(below.as_chunks::<8>().0).zip(out.as_chunks_mut::<2>().0) {
            let (a, b) = (u64::from_le_bytes(*a), u64::from_le_bytes(*b));
            let four = [a as u32, (a >> 32) as u32, b as u32, (b >> 32) as u32];
            let ends = (four[0] & 0xFF_00FF) + (four[1] & 0xFF_00FF) + (four[2] & 0xFF_00FF) + (four[3] & 0xFF_00FF);
            let green = ((four[0] >> 8 & 255) + (four[1] >> 8 & 255) + (four[2] >> 8 & 255) + (four[3] >> 8 & 255)) as i32;
            let (blue, red) = ((ends & 0xFFFF) as i32, (ends >> 16) as i32);
            *out = [((112 * blue - 86 * green - 26 * red + (128 << 10) + 512) >> 10) as u8, ((112 * red - 102 * green - 10 * blue + (128 << 10) + 512) >> 10) as u8];
        }
    }
}

/// One dot of a video as it's seen, red first.
pub fn seen(bright: u8, blue: u8, red: u8) -> [u8; 3] {
    let (y, u, v) = ((i32::from(bright) - 16) * 298, i32::from(blue) - 128, i32::from(red) - 128);
    [y + 459 * v, y - 55 * u - 136 * v, y + 541 * u].map(|sum| ((sum + 128) >> 8).clamp(0, 255) as u8)
}

/// The other way round: a frame of a video as dots.
pub fn from_nv12(dots: &[u8], wide: usize, high: usize) -> Vec<u8> {
    let (bright, colour) = dots.split_at(wide * high);
    let mut out = Vec::with_capacity(wide * high * 4);
    for (y, row) in bright.chunks_exact(wide).enumerate() {
        let colours = &colour[y / 2 * wide..][..wide];
        for (x, bright) in row.iter().enumerate() {
            let [r, g, b] = seen(*bright, colours[x & !1], colours[x | 1]);
            out.extend([b, g, r, 255]);
        }
    }
    out
}

/// Paints these parts over.
pub fn cover(dots: &mut [u8], wide: u32, parts: &[Box2]) {
    let high = dots.len() as i32 / 4 / wide.max(1) as i32;
    for part in parts {
        let part = part.meet(Box2::new(0, 0, wide as i32, high));
        if part.is_empty() {
            continue;
        }
        for line in dots.chunks_exact_mut(wide as usize * 4).take(part.bottom as usize).skip(part.top as usize) {
            line.as_chunks_mut::<4>().0[part.left as usize..part.right as usize].fill([0x25, 0x23, 0x20, 255]);
        }
    }
}

/// How long the ring of a click is there.
pub const RING: Duration = Duration::from_millis(450);

/// A ring that grows and fades, `age` after the click.
pub fn ring(dots: &mut [u8], wide: u32, at: (i32, i32), age: Duration) {
    const COLOUR: [f32; 3] = [0xEE as f32, 0x82 as f32, 0x3F as f32];
    let gone = age.as_secs_f32() / RING.as_secs_f32();
    if gone >= 1.0 || dots.is_empty() {
        return;
    }
    let (far, thick, solid) = (10.0 + 18.0 * (1.0 - (1.0 - gone).powi(2)), 2.2, 1.0 - gone * gone);
    let room = (far + thick).ceil() as i32 + 1;
    let high = dots.len() as i32 / 4 / wide as i32;
    let part = Box2::new(at.0 - room, at.1 - room, at.0 + room + 1, at.1 + room + 1).meet(Box2::new(0, 0, wide as i32, high));
    for y in part.top..part.bottom {
        for x in part.left..part.right {
            let away = (((x - at.0) as f32).hypot((y - at.1) as f32) - far).abs();
            let much = (thick + 0.5 - away).clamp(0.0, 1.0) * solid;
            if much > 0.0 {
                let dot = &mut dots[(y as usize * wide as usize + x as usize) * 4..][..3];
                for (dot, colour) in dot.iter_mut().zip(COLOUR) {
                    *dot = (f32::from(*dot) + (colour - f32::from(*dot)) * much).round() as u8;
                }
            }
        }
    }
}

/// The frame as a picture.
pub fn picture(dots: &[u8], wide: u32, high: u32) -> Option<RgbaImage> {
    RgbaImage::from_raw(wide, high, dots.as_chunks::<4>().0.iter().flat_map(|dot| [dot[2], dot[1], dot[0], 255]).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_video_leaves_out_the_last_row_and_column_of_an_uneven_area() {
        assert_eq!(size(Reel::Video, 641, 361, 100), Size { from: (640, 360), to: (640, 360), less: false });
        assert_eq!(size(Reel::Gif, 641, 361, 100), Size { from: (641, 361), to: (641, 361), less: false });
        assert_eq!(size(Reel::Video, 641, 361, 50), Size { from: (641, 361), to: (320, 180), less: false });
        assert_eq!(size(Reel::Gif, 640, 360, 50).to, (320, 180));
    }

    #[test]
    fn a_video_never_gets_bigger_than_players_can_take() {
        for (w, h) in [(5120, 1440), (5120, 2880), (1440, 5120), (3840, 2160), (7680, 1440)] {
            let size = size(Reel::Video, w, h, 100);
            assert!(size.to.0.max(size.to.1) <= 4096 && size.to.0 * size.to.1 <= 4096 * 2304 && size.to.0 % 2 == 0 && size.to.1 % 2 == 0, "{size:?}");
            assert_eq!(size.less, w * h > 4096 * 2304 || w.max(h) > 4096);
            let (was, is) = (f64::from(w) / f64::from(h), f64::from(size.to.0) / f64::from(size.to.1));
            assert!((was / is - 1.0).abs() < 0.01);
        }
        assert_eq!(size(Reel::Video, 5120, 1440, 100).to, (4096, 1152));
    }

    #[test]
    fn more_dots_frames_and_quality_get_more_bits() {
        let usual = bits(1920, 1080, 30, 70);
        assert!((4_000_000..12_000_000).contains(&usual), "{usual}");
        assert!(bits(2560, 1440, 30, 70) > usual && bits(1920, 1080, 60, 70) > usual && bits(1920, 1080, 30, 80) > usual);
        assert!(bits(1920, 1080, 60, 70) < usual * 2);
        assert_eq!((bits(20, 20, 5, 0), bits(4096, 2304, 144, 100)), (400_000, 100_000_000));
    }

    #[test]
    fn a_better_quality_may_be_finer() {
        assert_eq!([0, 40, 70, 95, 100].map(finest), [28, 28, 23, 17, 16]);
    }

    #[test]
    fn a_smaller_frame_keeps_the_mean_of_what_it_covers() {
        let mut out = Vec::new();
        let dots: Vec<u8> = (0..4 * 2).flat_map(|at| if at % 2 == 0 { [0, 100, 200, 255] } else { [100, 200, 0, 255] }).collect();
        Shrink::new((4, 2), (2, 1)).run(&dots, &mut out);
        assert_eq!(out, [50, 150, 100, 255, 50, 150, 100, 255]);
        // Three dots into two: the middle one is shared.
        let three: Vec<u8> = [0u8, 90, 255].iter().flat_map(|c| [*c; 4]).collect();
        Shrink::new((3, 1), (2, 1)).run(&three, &mut out);
        assert!(out[0].abs_diff(30) < 2 && out[4].abs_diff(200) < 2);
        // One colour stays that colour, however odd the sizes are.
        let flat = [12u8, 130, 251, 255].repeat(1367 * 211);
        Shrink::new((1367, 211), (612, 94)).run(&flat, &mut out);
        assert!(out.len() == 612 * 94 * 4 && out.chunks(4).all(|dot| dot == [12, 130, 251, 255]));
    }

    #[test]
    fn the_same_size_changes_nothing() {
        let dots: Vec<u8> = (0..16 * 8 * 4).map(|at| (at * 7 % 256) as u8).collect();
        let mut out = Vec::new();
        Shrink::new((16, 8), (16, 8)).run(&dots, &mut out);
        assert_eq!(out, dots);
    }

    /// The other way round, the way a player does it.
    fn seen(y: u8, u: u8, v: u8) -> [f64; 3] {
        let (y, u, v) = ((f64::from(y) - 16.0) / 219.0, (f64::from(u) - 128.0) / 224.0, (f64::from(v) - 128.0) / 224.0);
        [y + 1.5748 * v, y - 0.1873 * u - 0.4681 * v, y + 1.8556 * u].map(|c| c * 255.0)
    }

    #[test]
    fn colours_come_back_as_they_were() {
        for [r, g, b] in [[0, 0, 0], [255, 255, 255], [255, 0, 0], [0, 255, 0], [0, 0, 255], [128, 128, 128], [255, 255, 0], [0, 255, 255], [255, 0, 255], [30, 90, 200]] {
            let mut out = [0; 6];
            nv12(&[b, g, r, 0].repeat(4), 2, 2, &mut out);
            assert!(out[..4].iter().all(|y| *y == out[0]) && (16..=235).contains(&out[0]));
            for (is, was) in seen(out[0], out[4], out[5]).into_iter().zip([r, g, b]) {
                assert!((is - f64::from(was)).abs() < 4.0, "{r} {g} {b}: {is} for {was}");
            }
        }
    }

    #[test]
    fn the_colour_of_each_four_dots_lands_in_its_place() {
        // Red on the left and blue on the right, four rows.
        let dots: Vec<u8> = (0..4 * 4).flat_map(|at| if at % 4 < 2 { [0, 0, 255, 0] } else { [255, 0, 0, 0] }).collect();
        let mut out = [0; 24];
        nv12(&dots, 4, 4, &mut out);
        assert!(out[0] > out[3] && out[16..20] == out[20..24]);
        assert!(out[17] > 230 && out[18] > 230 && out[16] < 128);
    }

    #[test]
    fn only_the_covered_part_is_painted_over() {
        let mut dots = [9u8; 10 * 5 * 4];
        cover(&mut dots, 10, &[Box2::new(-3, 1, 2, 3), Box2::new(8, 4, 99, 99), Box2::new(20, 0, 30, 5)]);
        let painted: Vec<usize> = (0..50).filter(|at| dots[at * 4] != 9).collect();
        assert_eq!(painted, [10, 11, 20, 21, 48, 49]);
    }

    #[test]
    fn a_ring_grows_fades_and_stays_on_the_picture() {
        let many = |age: u64, at| {
            let mut dots = vec![0u8; 80 * 80 * 4];
            ring(&mut dots, 80, at, Duration::from_millis(age));
            dots.chunks(4).enumerate().filter(|(_, dot)| dot[0] > 0).map(|(at, _)| (at as i32 % 80, at as i32 / 80)).collect::<Vec<_>>()
        };
        let wide = |dots: &[(i32, i32)]| dots.iter().map(|dot| dot.0).max().unwrap() - 40;
        assert!(wide(&many(0, (40, 40))) < wide(&many(200, (40, 40))));
        assert!(!many(0, (40, 40)).contains(&(40, 40)) && many(450, (40, 40)).is_empty());
        assert!(!many(100, (0, 79)).is_empty() && many(100, (-200, 500)).is_empty());
    }

    #[test]
    fn a_frame_becomes_a_picture_with_red_first() {
        let picture = picture(&[1, 2, 3, 0, 4, 5, 6, 0], 2, 1).unwrap();
        assert_eq!(picture.as_raw(), &[3, 2, 1, 255, 6, 5, 4, 255]);
        assert!(super::picture(&[0; 4], 2, 1).is_none());
    }
}
