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
    // What's just outside counts for a blur too, or its edge would look cut off.
    let far = if mark.tool == Tool::Blur { mark.style.size.ceil() as i32 * 2 } else { 0 };
    (!area.is_empty()).then(|| Box2::new(area.left - far, area.top - far, area.right + far, area.bottom + far).meet(whole))
}

/// The part of the shot that an effect covers, already changed, and where it goes. None if there's nothing of it on the shot.
pub fn patch(mark: &Mark, shot: &RgbaImage) -> Option<(Box2, RgbaImage)> {
    let whole = Box2::new(0, 0, shot.width() as i32, shot.height() as i32);
    let area = Box2::between(mark.from, mark.to).meet(whole);
    if area.is_empty() {
        return None;
    }
    let cut = |area: Box2| imageops::crop_imm(shot, area.left as u32, area.top as u32, area.wide() as u32, area.high() as u32).to_image();
    let size = mark.style.size;
    let done = match mark.tool {
        Tool::Blur => {
            let wider = looks_at(mark, shot)?;
            let soft = blur(cut(wider), (size / 2.0).max(1.0) as usize);
            imageops::crop_imm(&soft, (area.left - wider.left) as u32, (area.top - wider.top) as u32, area.wide() as u32, area.high() as u32).to_image()
        }
        Tool::Pixels => blocks(cut(area), size.max(2.0) as u32),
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

fn blocks(mut part: RgbaImage, size: u32) -> RgbaImage {
    let (wide, high) = part.dimensions();
    for top in (0..high).step_by(size as usize) {
        for left in (0..wide).step_by(size as usize) {
            let (right, bottom) = ((left + size).min(wide), (top + size).min(high));
            let mut sum = [0u32; 4];
            for y in top..bottom {
                for x in left..right {
                    (0..4).for_each(|c| sum[c] += u32::from(part.get_pixel(x, y)[c]));
                }
            }
            let many = (right - left) * (bottom - top);
            let colour = Rgba(sum.map(|c| (c / many) as u8));
            for y in top..bottom {
                for x in left..right {
                    part.put_pixel(x, y, colour);
                }
            }
        }
    }
    part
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

    #[test]
    fn what_is_hidden_cannot_be_read_any_more() {
        for tool in [Tool::Blur, Tool::Pixels] {
            let (area, part) = patch(&mark(tool, (70.0, 50.0)), &shot()).unwrap();
            assert_eq!((area, part.dimensions()), (Box2::new(10, 10, 71, 51), (61, 41)));
            // Black and white have become shades of grey.
            assert!(part.pixels().all(|dot| (50..206).contains(&dot[0]) && dot[3] == 255), "{tool:?}");
        }
    }

    #[test]
    fn a_plain_colour_stays_what_it_is() {
        let plain = RgbaImage::from_pixel(60, 60, Rgba([12, 200, 90, 255]));
        for tool in [Tool::Blur, Tool::Pixels, Tool::Eraser, Tool::Magnify] {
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
