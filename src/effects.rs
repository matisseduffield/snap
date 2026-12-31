//! What changes the shot itself rather than drawing on it: blur, blocks, the highlighter, the eraser, the magnifying glass.

use crate::marks::{Box2, Mark, Tool};
use image::{Rgba, RgbaImage, imageops};

/// The part of the shot that an effect is made of. None if it isn't an effect, or there's nothing of it on the shot.
pub fn looks_at(mark: &Mark, shot: &RgbaImage) -> Option<Box2> {
    if !matches!(mark.tool, Tool::Blur | Tool::Pixels | Tool::Marker | Tool::Eraser | Tool::Magnify) {
        return None;
    }
    let whole = Box2::new(0, 0, shot.width() as i32, shot.height() as i32);
    let area = Box2::between(mark.from, mark.to).meet(whole);
    // Those that hide something are made of what's just outside.
    let far = if matches!(mark.tool, Tool::Blur | Tool::Pixels) { EDGE } else { 0 };
    (!area.is_empty()).then(|| Box2::new(area.left - far, area.top - far, area.right + far, area.bottom + far).meet(whole))
}

/// The part of the shot that an effect covers, already changed, and where it goes. None if there's nothing of it on the shot.
pub fn patch(mark: &Mark, shot: &RgbaImage) -> Option<(Box2, RgbaImage)> {
    patch_of(mark, shot, (0, 0))
}

/// The same where `shot` is only a part of it, and `corner` is where that begins.
pub fn patch_of(mark: &Mark, shot: &RgbaImage, corner: (i32, i32)) -> Option<(Box2, RgbaImage)> {
    let whole = Box2::new(0, 0, shot.width() as i32, shot.height() as i32);
    let area = Box2::between(mark.from, mark.to).meet(whole);
    if area.is_empty() {
        return None;
    }
    let cut = |area: Box2| imageops::crop_imm(shot, area.left as u32, area.top as u32, area.wide() as u32, area.high() as u32).to_image();
    let size = mark.style.size;
    // Another pattern for each place, and the same one while the other end is dragged.
    let seed = ((mark.from.x.floor() as i32 + corner.0) << 16 ^ (mark.from.y.floor() as i32 + corner.1)) as u32;
    let done = match mark.tool {
        Tool::Blur => blur(blocks(shot, area, size.max(2.0) as u32, seed), (size / 2.0).max(1.0) as usize),
        Tool::Pixels => blocks(shot, area, size.max(2.0) as u32, seed),
        Tool::Marker => {
            let mut part = cut(area);
            let [r, g, b, _] = mark.style.colour;
            for Rgba([to_r, to_g, to_b, _]) in part.pixels_mut() {
                for (to, by) in [(to_r, r), (to_g, g), (to_b, b)] {
                    *to = (u16::from(*to) * u16::from(by) / 255) as u8;
                }
            }
            part
        }
        // Paints over with the colour where it was put down, so a plain background stays plain.
        Tool::Eraser => {
            let at = |v: f32, most: u32| (v.max(0.0) as u32).min(most - 1);
            let colour = *shot.get_pixel(at(mark.from.x, shot.width()), at(mark.from.y, shot.height()));
            RgbaImage::from_pixel(area.wide() as u32, area.high() as u32, colour)
        }
        Tool::Magnify => {
            let (wide, high) = (area.wide() as f32, area.high() as f32);
            let near = size.max(1.0);
            let (w, h) = ((wide / near).max(1.0), (high / near).max(1.0));
            let (x, y) = (area.left as f32 + (wide - w) / 2.0, area.top as f32 + (high - h) / 2.0);
            let part = imageops::crop_imm(shot, x as u32, y as u32, w as u32, h as u32).to_image();
            imageops::resize(&part, area.wide() as u32, area.high() as u32, imageops::FilterType::CatmullRom)
        }
        _ => return None,
    };
    Some((area, done))
}

/// Three rounds of plain averaging look the same as a real blur.
fn blur(mut part: RgbaImage, far: usize) -> RgbaImage {
    for _ in 0..3 {
        part = across(&part, far);
        part = across(&part, far);
    }
    part
}

/// Averages each line, and turns the picture on its side, so that doing it twice does both directions.
fn across(part: &RgbaImage, far: usize) -> RgbaImage {
    let (wide, high) = (part.width() as usize, part.height() as usize);
    let from = part.as_raw();
    let mut to = vec![0u8; from.len()];
    let many = (2 * far + 1) as u32;
    for y in 0..high {
        let line = &from[y * wide * 4..(y + 1) * wide * 4];
        for c in 0..4 {
            let dot = |x: isize| u32::from(line[x.clamp(0, wide as isize - 1) as usize * 4 + c]);
            let mut sum: u32 = (-(far as isize)..=far as isize).map(dot).sum();
            for x in 0..wide {
                to[(x * high + y) * 4 + c] = (sum / many) as u8;
                sum = sum + dot((x + far + 1) as isize) - dot(x as isize - far as isize);
            }
        }
    }
    RgbaImage::from_raw(high as u32, wide as u32, to).expect("as many dots as before")
}

/// How far outside of what's hidden its colours come from.
const EDGE: i32 = 6;

/// How much lighter or darker than around it a block gets at most.
const STRONG: f32 = 0.1;

/// Blocks that look like something was made coarse, but nothing of what they cover is in them. Averages, however coarse, can be worked
/// back by trying words until they come out the same. So the colours come from around the area, where they can be seen anyway, and
/// which block is lighter or darker only depends on where it is.
fn blocks(shot: &RgbaImage, area: Box2, size: u32, seed: u32) -> RgbaImage {
    let around = around(shot, area);
    let (wide, high) = (area.wide() as u32, area.high() as u32);
    let across = wide.div_ceil(size);
    let colours: Vec<Rgba<u8>> = (0..across * high.div_ceil(size))
        .map(|at| {
            let (column, row) = (at % across, at / across);
            let middle = |at: u32, most: u32| (at * size) as f32 + (size.min(most - at * size)) as f32 / 2.0;
            let base = mixed(&around, middle(column, wide), middle(row, high));
            let light = (base[0] * 0.3 + base[1] * 0.59 + base[2] * 0.11) / 255.0;
            // On a light ground most of it goes darker, on a dark one lighter, as letters would.
            let [by, side] = [0, 1].map(|which| chance(seed, which << 31 | column << 16 | row));
            let to = if side < light { 0.0 } else { 255.0 };
            let by = by * by * STRONG;
            Rgba([0, 1, 2, 3].map(|c| if c == 3 { 255 } else { (base[c] + (to - base[c]) * by).round() as u8 }))
        })
        .collect();
    RgbaImage::from_fn(wide, high, |x, y| colours[(y / size * across + x / size) as usize])
}

/// The usual colours along the outside of an area, and where they are, seen from its corner.
fn around(shot: &RgbaImage, area: Box2) -> Vec<(f32, f32, [f32; 3])> {
    let whole = Box2::new(0, 0, shot.width() as i32, shot.height() as i32);
    let mut all = Vec::new();
    let mut take = |part: Box2| {
        let part = part.meet(whole);
        if part.is_empty() {
            return;
        }
        // The one in the middle, not the average: a letter that's cut through at the edge doesn't count.
        let mut dots: [Vec<u8>; 3] = Default::default();
        for y in part.top..part.bottom {
            for x in part.left..part.right {
                let dot = shot.get_pixel(x as u32, y as u32);
                // What's see-through has no colour.
                if dot[3] > 127 {
                    (0..3).for_each(|c| dots[c].push(dot[c]));
                }
            }
        }
        if dots[0].is_empty() {
            return;
        }
        let colour = dots.map(|mut dots| {
            let half = dots.len() / 2;
            f32::from(*dots.select_nth_unstable(half).1)
        });
        all.push(((part.left + part.right) as f32 / 2.0 - area.left as f32, (part.top + part.bottom) as f32 / 2.0 - area.top as f32, colour));
    };
    let steps = |from: i32, to: i32| {
        let many = ((to - from) / 24).clamp(1, 16);
        (0..many).map(move |at| (from + (to - from) * at / many, from + (to - from) * (at + 1) / many))
    };
    for (from, to) in steps(area.left, area.right) {
        take(Box2::new(from, area.top - EDGE, to, area.top));
        take(Box2::new(from, area.bottom, to, area.bottom + EDGE));
    }
    for (from, to) in steps(area.top, area.bottom) {
        take(Box2::new(area.left - EDGE, from, area.left, to));
        take(Box2::new(area.right, from, area.right + EDGE, to));
    }
    all
}

/// The closer one of the colours is, the more of it there is. Grey if nothing is outside.
fn mixed(around: &[(f32, f32, [f32; 3])], x: f32, y: f32) -> [f32; 3] {
    let (mut sum, mut all) = ([0.0; 3], 0.0);
    for (to_x, to_y, colour) in around {
        let near = 1.0 / ((to_x - x).powi(2) + (to_y - y).powi(2)).max(1.0);
        (0..3).for_each(|c| sum[c] += colour[c] * near);
        all += near;
    }
    if all > 0.0 { sum.map(|c| c / all) } else { [128.0; 3] }
}

/// From nought to one. It looks like chance, and is the same each time, so nothing flickers while the area is dragged. That it can be
/// worked out is fine: it says nothing about what's hidden.
fn chance(a: u32, b: u32) -> f32 {
    let mut x = (u64::from(a) << 32 | u64::from(b)).wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ x >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ x >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((x ^ x >> 31) >> 40) as f32 / (1u64 << 24) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::marks::Style;
    use eframe::egui::pos2;

    fn shot() -> RgbaImage {
        RgbaImage::from_fn(120, 80, |x, y| if (x / 3 + y / 5) % 2 == 0 { Rgba([255; 4]) } else { Rgba([0, 0, 0, 255]) })
    }

    fn mark(tool: Tool, to: (f32, f32)) -> Mark {
        Mark { to: pos2(to.0, to.1), ..Mark::new(tool, pos2(10.0, 10.0), Style::of(tool)) }
    }

    const HIDES: [Tool; 2] = [Tool::Blur, Tool::Pixels];

    #[test]
    fn nothing_of_what_is_hidden_is_in_it() {
        let area = Box2::new(10, 10, 71, 51);
        // All kinds of things below it, see-through ones too.
        let with = |below: &dyn Fn(u32, u32) -> Rgba<u8>| {
            let mut shot = shot();
            (10..71).for_each(|x| (10..51).for_each(|y| shot.put_pixel(x, y, below(x, y))));
            shot
        };
        let shots = [
            shot(),
            with(&|_, _| Rgba([255; 4])),
            with(&|_, _| Rgba([0; 4])),
            with(&|x, y| Rgba([x as u8 * 3, y as u8 * 5, 90, (x * y) as u8])),
            with(&|x, y| Rgba([if chance(x, y) < 0.5 { 0 } else { 255 }, 0, 0, 255])),
        ];
        for tool in HIDES {
            for size in Style::sizes(tool).iter().copied().chain([0.0, 1.0, 500.0]) {
                let all = shots.each_ref().map(|shot| patch(&Mark { style: Style { size, ..Style::of(tool) }, ..mark(tool, (70.0, 50.0)) }, shot).unwrap());
                assert!(all.iter().all(|one| one.0 == area && one.1.dimensions() == (61, 41)));
                assert!(all.iter().all(|one| one.1 == all[0].1), "{tool:?} {size}");
                assert!(all[0].1.pixels().all(|dot| dot[3] == 255), "or it would shine through");
            }
        }
    }

    #[test]
    fn it_can_be_seen_that_something_is_hidden() {
        for ground in [[255; 4], [0x1B, 0x1D, 0x1F, 255], [0, 0, 0, 255], [0x3F, 0x82, 0xEE, 255]] {
            let plain = RgbaImage::from_pixel(200, 80, Rgba(ground));
            for tool in HIDES {
                let (_, part) = patch(&mark(tool, (150.0, 40.0)), &plain).unwrap();
                let light = |dot: &Rgba<u8>| dot.0[..3].iter().map(|c| i32::from(*c)).sum::<i32>();
                let (least, most) = part.pixels().fold((765, 0), |(least, most), dot| (light(dot).min(least), light(dot).max(most)));
                assert!(most - least > 12, "{tool:?} on {ground:?}: {least} to {most}");
            }
        }
    }

    #[test]
    fn its_colours_are_those_around_it() {
        // Dark on the left, light on the right, and something red in the middle that nobody is to know of.
        let shot = RgbaImage::from_fn(300, 100, |x, y| if (60..240).contains(&x) && (25..75).contains(&y) { Rgba([255, 0, 0, 255]) } else if x < 150 { Rgba([20, 20, 20, 255]) } else { Rgba([240, 240, 240, 255]) });
        for tool in HIDES {
            let hide = Mark { to: pos2(250.0, 80.0), ..Mark::new(tool, pos2(50.0, 20.0), Style::of(tool)) };
            let (_, part) = patch(&hide, &shot).unwrap();
            let mean = |from: u32| (0..60).flat_map(|y| (from..from + 40).map(move |x| (x, y))).map(|(x, y)| u32::from(part.get_pixel(x, y)[0])).sum::<u32>() / 2400;
            assert!(mean(0) < 90 && mean(160) > 170, "{tool:?}: {} {}", mean(0), mean(160));
            assert!(part.pixels().all(|dot| dot[0].abs_diff(dot[1]) < 2), "no red");
        }
    }

    #[test]
    fn all_of_a_shot_can_be_hidden() {
        for tool in HIDES {
            let (area, part) = patch(&Mark { from: pos2(-9.0, -9.0), ..mark(tool, (500.0, 500.0)) }, &shot()).unwrap();
            assert_eq!((area, part.dimensions()), (Box2::new(0, 0, 120, 80), (120, 80)));
        }
    }

    #[test]
    fn a_plain_colour_stays_what_it_is() {
        let plain = RgbaImage::from_pixel(60, 60, Rgba([12, 200, 90, 255]));
        for tool in [Tool::Eraser, Tool::Magnify] {
            let (_, part) = patch(&mark(tool, (40.0, 40.0)), &plain).unwrap();
            assert!(part.pixels().all(|dot| *dot == Rgba([12, 200, 90, 255])), "{tool:?}");
        }
    }

    #[test]
    fn beyond_the_edge_there_is_nothing() {
        assert!(patch(&Mark { to: pos2(-5.0, -5.0), ..Mark::new(Tool::Blur, pos2(-20.0, -20.0), Style::of(Tool::Blur)) }, &shot()).is_none());
        let (area, _) = patch(&mark(Tool::Marker, (500.0, 500.0)), &shot()).unwrap();
        assert_eq!(area, Box2::new(10, 10, 120, 80));
        assert!(patch(&mark(Tool::Arrow, (30.0, 30.0)), &shot()).is_none());
    }

    #[test]
    fn the_highlighter_leaves_black_letters_black() {
        let (_, part) = patch(&mark(Tool::Marker, (60.0, 60.0)), &shot()).unwrap();
        assert!(part.pixels().all(|dot| *dot == Rgba([0, 0, 0, 255]) || *dot == Rgba([255, 0xE6, 0, 255])));
    }
}
