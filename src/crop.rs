//! The frame that a picture is cropped with: how it's pulled, moved and kept in shape. Everything is in the picture's own dots.

use crate::marks::Box2;
use eframe::egui::Pos2;
use image::RgbaImage;

/// What the frame has to look like.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shape { Free, Square, Four, Wide, Same }

impl Shape {
    pub const ALL: [Self; 5] = [Self::Free, Self::Square, Self::Four, Self::Wide, Self::Same];

    pub fn name(self) -> &'static str {
        match self {
            Self::Free => "Free",
            Self::Square => "1:1",
            Self::Four => "4:3",
            Self::Wide => "16:9",
            Self::Same => "Same shape as the picture",
        }
    }

    /// How many times as wide as it's high.
    pub fn ratio(self, whole: Box2) -> Option<f32> {
        match self {
            Self::Free => None,
            Self::Square => Some(1.0),
            Self::Four => Some(4.0 / 3.0),
            Self::Wide => Some(16.0 / 9.0),
            Self::Same => Some(ratio(whole)),
        }
    }
}

pub fn ratio(area: Box2) -> f32 {
    area.wide() as f32 / area.high() as f32
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub area: Box2,
    /// As it was before a shape was chosen, so that going from one shape to the next doesn't make it smaller and smaller.
    base: Box2,
    pub shape: Shape,
}

impl Frame {
    pub fn of(area: Box2) -> Self {
        Self { area, base: area, shape: Shape::Free }
    }

    pub fn set(&mut self, area: Box2) {
        (self.area, self.base) = (area, area);
    }

    /// As much of what's in it as fits that shape, around the same middle.
    pub fn choose(&mut self, shape: Shape, whole: Box2) {
        self.shape = shape;
        let Some(ratio) = shape.ratio(whole) else { return };
        let (wide, high) = (self.base.wide() as f32, self.base.high() as f32);
        let (wide, high) = if wide > high * ratio { (high * ratio, high) } else { (wide, wide / ratio) };
        let (wide, high) = (dots(wide), dots(high));
        let (left, top) = (self.base.left + (self.base.wide() - wide) / 2, self.base.top + (self.base.high() - high) / 2);
        self.area = Box2::new(left, top, left + wide, top + high);
    }
}

fn dots(long: f32) -> i32 {
    (long.round() as i32).max(1)
}

/// The nearest place between two dots.
fn between_dots(at: Pos2, whole: Box2) -> (i32, i32) {
    ((at.x.round() as i32).clamp(whole.left, whole.right), (at.y.round() as i32).clamp(whole.top, whole.bottom))
}

/// A new one, from one corner to the other.
pub fn drawn(from: Pos2, to: Pos2, whole: Box2, ratio: Option<f32>) -> Box2 {
    let (from, to) = (between_dots(from, whole), between_dots(to, whole));
    // From the far edge it can only go back.
    let way = |from: i32, to: i32, end: i32| if to < from || from == end { -1 } else { 1 };
    let way = (way(from.0, to.0, whole.right), way(from.1, to.1, whole.bottom));
    pulled(Box2::new(from.0, from.1, from.0, from.1), way, (to.0 - from.0, to.1 - from.1), whole, ratio)
}

/// One of its corners or edges goes along: `way` says which, -1 being left or up. With a ratio it keeps that shape, as far as there's room.
pub fn pulled(was: Box2, way: (i32, i32), by: (i32, i32), whole: Box2, ratio: Option<f32>) -> Box2 {
    let mut now = was;
    match way.0 { -1 => now.left = (was.left + by.0).clamp(whole.left, was.right - 1), 1 => now.right = (was.right + by.0).clamp(was.left + 1, whole.right), _ => {} }
    match way.1 { -1 => now.top = (was.top + by.1).clamp(whole.top, was.bottom - 1), 1 => now.bottom = (was.bottom + by.1).clamp(was.top + 1, whole.bottom), _ => {} }
    let Some(ratio) = ratio else { return now };
    let room = |way: i32, start: i32, end: i32, first: i32, last: i32| match way { -1 => end - first, 1 => last - start, _ => last - first };
    let most = (room(way.0, was.left, was.right, whole.left, whole.right) as f32).min(room(way.1, was.top, was.bottom, whole.top, whole.bottom) as f32 * ratio);
    let wide = match way { (0, _) => now.high() as f32 * ratio, (_, 0) => now.wide() as f32, _ => (now.wide() as f32).max(now.high() as f32 * ratio) }.min(most);
    // The other side of what's pulled stays. Pulled by an edge it grows both ways, until it's in a corner.
    let start = |way: i32, start: i32, end: i32, long: i32, first: i32, last: i32| match way { -1 => end - long, 1 => start, _ => ((start + end - long) / 2).min(last - long).max(first) };
    let (wide, high) = (dots(wide), dots(wide / ratio));
    let (left, top) = (start(way.0, was.left, was.right, wide, whole.left, whole.right), start(way.1, was.top, was.bottom, high, whole.top, whole.bottom));
    Box2::new(left, top, left + wide, top + high)
}

/// All of it goes along, as far as the edge.
pub fn slid(was: Box2, by: (i32, i32), whole: Box2) -> Box2 {
    was.moved(by.0.clamp(whole.left - was.left, whole.right - was.right), by.1.clamp(whole.top - was.top, whole.bottom - was.bottom))
}

/// Without its borders of one plain colour. Each side may have its own, and None is when none of them has any.
pub fn trimmed(picture: &RgbaImage, area: Box2) -> Option<Box2> {
    let dot = |x: i32, y: i32| picture.get_pixel(x as u32, y as u32).0;
    // A JPG never is quite plain.
    let same = |a: [u8; 4], b: [u8; 4]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 4);
    let mut now = area;
    let mut gone: Vec<[u8; 4]> = Vec::new();
    loop {
        let before = now;
        for side in 0..4 {
            let line = |at: i32, colour| if side < 2 { (before.left..before.right).all(|x| same(dot(x, at), colour)) } else { (before.top..before.bottom).all(|y| same(dot(at, y), colour)) };
            let colour = if side % 2 == 0 { dot(before.left, before.top) } else { dot(before.right - 1, before.bottom - 1) };
            // A side that isn't plain may be once the one beside it is gone, but then only what looks like a border goes, not what's in it.
            if before != area && !gone.iter().any(|gone| same(*gone, colour)) {
                continue;
            }
            let was = now;
            match side {
                0 => while !now.is_empty() && line(now.top, colour) { now.top += 1 },
                1 => while !now.is_empty() && line(now.bottom - 1, colour) { now.bottom -= 1 },
                2 => while !now.is_empty() && line(now.left, colour) { now.left += 1 },
                _ => while !now.is_empty() && line(now.right - 1, colour) { now.right -= 1 },
            }
            if now.is_empty() {
                // Nothing but one colour.
                return (before != area).then_some(before);
            }
            if now != was {
                gone.push(colour);
            }
        }
        if now == before {
            return (now != area).then_some(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;
    use image::Rgba;

    const WHOLE: Box2 = Box2::new(0, 0, 300, 200);
    const WAYS: [(i32, i32); 8] = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];

    #[test]
    fn the_side_that_is_not_pulled_stays() {
        let was = Box2::new(50, 40, 150, 100);
        assert_eq!(pulled(was, (1, 1), (10, -20), WHOLE, None), Box2::new(50, 40, 160, 80));
        assert_eq!(pulled(was, (-1, 0), (-999, 7), WHOLE, None), Box2::new(0, 40, 150, 100));
        // Past the other side there's always one dot left.
        assert_eq!(pulled(was, (-1, -1), (999, 999), WHOLE, None), Box2::new(149, 99, 150, 100));
        assert_eq!(slid(was, (999, -999), WHOLE), Box2::new(200, 0, 300, 60));
    }

    #[test]
    fn a_shape_is_kept_wherever_it_is_pulled_and_never_leaves_the_picture() {
        for whole in [WHOLE, Box2::new(0, 0, 1, 1), Box2::new(0, 0, 3, 90), Box2::new(0, 0, 7, 5)] {
            for shape in Shape::ALL {
                let mut frame = Frame::of(whole);
                frame.choose(shape, whole);
                for way in WAYS {
                    for by in [(0, 0), (-40, 3), (25, -60), (999, 999), (-999, -999)] {
                        let now = pulled(frame.area, way, by, whole, shape.ratio(whole));
                        assert!(!now.is_empty() && now.meet(whole) == now, "{whole:?} {shape:?} {way:?} {by:?} {now:?}");
                        if let Some(ratio) = shape.ratio(whole)
                            && now.high() > 1
                        {
                            assert!((now.wide() as f32 - now.high() as f32 * ratio).abs() <= 0.5 + ratio / 2.0, "{whole:?} {shape:?} {way:?} {by:?} {now:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_new_one_goes_from_corner_to_corner_even_from_beside_the_picture() {
        assert_eq!(drawn(pos2(20.4, 10.0), pos2(120.0, 59.6), WHOLE, None), Box2::new(20, 10, 120, 60));
        assert_eq!(drawn(pos2(500.0, 500.0), pos2(250.0, 150.0), WHOLE, None), Box2::new(250, 150, 300, 200));
        assert_eq!(drawn(pos2(500.0, 500.0), pos2(500.0, 500.0), WHOLE, None), Box2::new(299, 199, 300, 200));
        assert_eq!(drawn(pos2(100.0, 100.0), pos2(40.0, 90.0), WHOLE, Some(1.0)), Box2::new(40, 40, 100, 100));
    }

    #[test]
    fn one_shape_after_the_other_does_not_make_it_smaller() {
        let mut frame = Frame::of(WHOLE);
        for _ in 0..3 {
            frame.choose(Shape::Square, WHOLE);
            assert_eq!(frame.area, Box2::new(50, 0, 250, 200));
            frame.choose(Shape::Wide, WHOLE);
            assert_eq!(frame.area, Box2::new(0, 15, 300, 184));
        }
        frame.choose(Shape::Same, WHOLE);
        assert_eq!(frame.area, WHOLE);
    }

    #[test]
    fn plain_borders_go_and_nothing_else() {
        let (white, grey, red) = (Rgba([255; 4]), Rgba([90, 90, 90, 255]), Rgba([200, 0, 0, 255]));
        let mut picture = RgbaImage::from_pixel(60, 40, white);
        (10..30).for_each(|x| (5..25).for_each(|y| picture.put_pixel(x, y, red)));
        assert_eq!(trimmed(&picture, Box2::new(0, 0, 60, 40)), Some(Box2::new(10, 5, 30, 25)));
        // Another colour at each side, and the inside of the frame only.
        (0..60).for_each(|x| (0..5).for_each(|y| picture.put_pixel(x, y, grey)));
        assert_eq!(trimmed(&picture, Box2::new(0, 0, 60, 40)), Some(Box2::new(10, 5, 30, 25)));
        assert_eq!(trimmed(&picture, Box2::new(12, 7, 60, 40)), Some(Box2::new(12, 7, 30, 25)));
        // What it's around may be plain too.
        assert_eq!(trimmed(&picture, Box2::new(10, 5, 60, 40)), Some(Box2::new(10, 5, 30, 25)));
        // One colour, or nothing plain at all.
        assert_eq!(trimmed(&picture, Box2::new(12, 7, 20, 20)), None);
        let busy = RgbaImage::from_fn(30, 20, |x, y| if (x + y) % 2 == 0 { white } else { red });
        assert_eq!(trimmed(&busy, Box2::new(0, 0, 30, 20)), None);
    }
}
