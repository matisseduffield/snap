//! Reading a picture that may be longer than what can be read at once: in parts, and each line only once.

use eframe::egui::{Pos2, Rect, pos2, vec2};
use image::{RgbaImage, imageops};

/// Something that was read, and where it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Line { pub words: String, pub area: Rect }

/// One part begins this many dots before the last one ends, so that a line that's cut in half on one is whole on the other.
const TWICE: u32 = 200;

/// All lines from the top to the bottom. `read` gets pictures that are no longer than `most` on any side, and small letters twice as big,
/// as those are read better.
pub fn lines<E>(picture: &RgbaImage, most: u32, mut read: impl FnMut(&RgbaImage) -> Result<Vec<Line>, E>) -> Result<Vec<String>, E> {
    let (wide, high) = picture.dimensions();
    let scale = 2.0f32.min(most as f32 / wide.max(1) as f32);
    let step = ((most as f32 / scale) as u32).max(2 * TWICE);
    let mut all: Vec<Line> = Vec::new();
    let mut top = 0;
    loop {
        let bottom = high.min(top + step);
        let less = |many: u32| ((many as f32 * scale) as u32).clamp(40, most);
        let part = imageops::crop_imm(picture, 0, top, wide, bottom - top);
        let part = imageops::resize(&*part, less(wide), less(bottom - top), imageops::FilterType::Triangle);
        // Back to the dots of the whole picture.
        let by = vec2(wide as f32 / part.width() as f32, (bottom - top) as f32 / part.height() as f32);
        let place = |at: Pos2| pos2(at.x * by.x, at.y * by.y + top as f32);
        let found = read(&part)?.into_iter().map(|line| Line { area: Rect::from_min_max(place(line.area.min), place(line.area.max)), ..line });
        // In the middle of what's on both, one part takes over from the other. A line right there may be a little higher on one of them.
        let half = (TWICE / 2) as f32;
        let from = if top == 0 { f32::MIN } else { top as f32 + half };
        let to = if bottom == high { f32::MAX } else { bottom as f32 - half };
        let new: Vec<Line> = found.filter(|line| line.area.center().y + line.area.height() / 2.0 >= from && line.area.center().y < to && !all.iter().any(|had| had.area.contains(line.area.center()))).collect();
        all.extend(new);
        if bottom == high {
            return Ok(all.into_iter().map(|line| line.words).collect());
        }
        top = bottom - TWICE;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    /// Lines of ten blocks each, light or dark, that say a number, every 37 dots.
    fn page(high: u32) -> RgbaImage {
        RgbaImage::from_fn(200, high, |x, y| {
            let (number, down) = (y / 37, y % 37);
            let light = (10..24).contains(&down) && (x < 20 || x < 180 && number >> (x / 16 - 1).min(9) & 1 == 1);
            Rgba(if light { [255; 4] } else { [0, 0, 0, 255] })
        })
    }

    /// Reads those if they're twice as big. One that isn't all there says something else.
    fn read(part: &RgbaImage) -> Result<Vec<Line>, String> {
        let light = |x: u32, y: u32| part.get_pixel(x * 2, y)[0] > 128;
        let (mut found, mut from) = (Vec::new(), None);
        for y in 0..=part.height() {
            match (from, y < part.height() && light(4, y)) {
                (None, true) => from = Some(y),
                (Some(top), false) => {
                    let whole = y - top == 28;
                    let number: u32 = (0..10).map(|bit| u32::from(light(16 * (bit + 1) + 8, (top + y) / 2)) << bit).sum();
                    found.push(Line { words: if whole { number.to_string() } else { "half".into() }, area: Rect::from_min_max(pos2(0.0, top as f32), pos2(360.0, y as f32)) });
                    from = None;
                }
                _ => {}
            }
        }
        Ok(found)
    }

    #[test]
    fn a_long_picture_is_read_as_well_as_a_short_one() {
        for high in [37 * 3, 4000, 4001, 9000, 20_000] {
            let mut most = 0;
            let found = lines(&page(high), 8000, |part| {
                most = part.height().max(most);
                read(part)
            });
            // The last one may end in the middle.
            let whole = (high + 13) / 37;
            assert_eq!(found.unwrap()[..whole as usize], (0..whole).map(|number| number.to_string()).collect::<Vec<_>>(), "{high}");
            assert!(most <= 8000);
        }
        assert_eq!(lines(&page(9000), 8000, |_| Err("no")), Err("no"));
    }

    #[test]
    fn a_line_where_two_parts_meet_is_there_once_wherever_it_is() {
        let page = page(4800);
        for by in (0..37).step_by(3) {
            let moved = imageops::crop_imm(&page, 0, by, 200, 4800 - by).to_image();
            let found = lines(&moved, 8000, read).unwrap();
            let numbers: Vec<u32> = found.iter().filter_map(|words| words.parse().ok()).collect();
            assert!(numbers.windows(2).all(|two| two[1] == two[0] + 1) && numbers.len() >= 128, "{by}: {found:?}");
            assert!(found[1..found.len() - 1].iter().all(|words| words != "half"));
        }
    }

    #[test]
    fn a_picture_wider_than_that_is_made_smaller() {
        let mut sizes = Vec::new();
        lines(&RgbaImage::new(16_000, 400), 8000, |part| {
            sizes.push(part.dimensions());
            Ok::<_, String>(Vec::new())
        }).unwrap();
        assert_eq!(sizes, [(8000, 200)]);
    }
}
