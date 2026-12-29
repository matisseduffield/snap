//! Makes a picture as small as it gets without anyone seeing it, for links. The file on the disk stays as it is.

use image::RgbaImage;
use libwebp_sys as lib;

/// A WebP can't be wider or higher.
const MOST: u32 = 16_383;

/// How a picture is packed.
#[derive(Clone, Copy)]
enum How {
    /// Every dot stays the same.
    Exact,
    /// As a good camera would.
    Fine,
}

/// A WebP of it, or none if it's too big for one or there's no memory for it. A shot of a screen stays the same to the last dot. One of a game
/// or a photo takes many times the room that way, and goes the way of photos if that at least halves it.
pub fn webp(picture: &RgbaImage) -> Option<Vec<u8>> {
    let exact = pack(picture, How::Exact)?;
    let dots = picture.width() as usize * picture.height() as usize;
    if exact.len() > dots * 4 / 5
        && let Some(fine) = pack(picture, How::Fine)
        && fine.len() * 2 < exact.len()
    {
        return Some(fine);
    }
    Some(exact)
}

fn pack(picture: &RgbaImage, how: How) -> Option<Vec<u8>> {
    let (wide, high) = picture.dimensions();
    if wide == 0 || high == 0 || wide > MOST || high > MOST {
        return None;
    }
    // Safe: both are set up by the library before they're used, the picture is only read while it's borrowed here, its size is the one it
    // says, and what the library made is given back to it whichever way this ends.
    unsafe {
        let mut config = std::mem::zeroed::<lib::WebPConfig>();
        let version = lib::WEBP_ENCODER_ABI_VERSION as _;
        if lib::WebPConfigInitInternal(&mut config, lib::WebPPreset::WEBP_PRESET_DEFAULT, 90.0, version) == 0 {
            return None;
        }
        config.thread_level = 1;
        match how {
            How::Exact if lib::WebPConfigLosslessPreset(&mut config, 6) == 0 => return None,
            // Also what's under see-through dots.
            How::Exact => config.exact = 1,
            How::Fine => (config.method, config.use_sharp_yuv) = (6, 1),
        }
        let mut work = std::mem::zeroed::<lib::WebPPicture>();
        if lib::WebPPictureInitInternal(&mut work, version) == 0 {
            return None;
        }
        let mut made = std::mem::zeroed::<lib::WebPMemoryWriter>();
        lib::WebPMemoryWriterInit(&mut made);
        (work.use_argb, work.width, work.height) = (1, wide as _, high as _);
        work.writer = Some(lib::WebPMemoryWrite);
        work.custom_ptr = (&raw mut made).cast();
        let done = lib::WebPPictureImportRGBA(&mut work, picture.as_raw().as_ptr(), (wide * 4) as _) != 0 && lib::WebPEncode(&config, &mut work) != 0;
        let bytes = (done && !made.mem.is_null()).then(|| std::slice::from_raw_parts(made.mem, made.size).to_vec());
        lib::WebPPictureFree(&mut work);
        lib::WebPMemoryWriterClear(&mut made);
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn read(bytes: &[u8]) -> RgbaImage {
        image::load_from_memory_with_format(bytes, image::ImageFormat::WebP).unwrap().to_rgba8()
    }

    #[test]
    fn a_shot_of_a_screen_stays_the_same_to_the_last_dot() {
        for clear in [false, true] {
            let shot = RgbaImage::from_fn(1280, 720, |x, y| {
                let on = (x / 7 + y / 11) % 5 == 0 && x % 7 < 4;
                Rgba([if on { 240 } else { 22 }, if on { 200 } else { 24 }, (x / 40 * 8) as u8, if clear && x < 90 { (y % 256) as u8 } else { 255 }])
            });
            let small = webp(&shot).unwrap();
            assert!(small.len() < 60_000, "{}", small.len());
            assert!(read(&small) == shot);
        }
    }

    #[test]
    fn a_photo_goes_the_way_of_photos_and_looks_the_same() {
        let mut seed = 1_u32;
        let photo = RgbaImage::from_fn(640, 480, |x, y| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let grain = |at: u32| (seed >> at & 7) as u8;
            let light = 90.0 + 60.0 * (x as f32 / 71.0).sin() * (y as f32 / 53.0).cos();
            Rgba([light as u8 + grain(20), (light * 0.8) as u8 + grain(24), (light * 0.6) as u8 + grain(28), 255])
        });
        let (small, exact) = (webp(&photo).unwrap(), pack(&photo, How::Exact).unwrap());
        assert!(small.len() * 2 < exact.len());
        let off: u64 = read(&small).iter().zip(photo.iter()).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
        assert!(off / photo.len() as u64 <= 4, "{}", off / photo.len() as u64);
    }

    #[test]
    fn what_a_webp_cannot_hold_stays_as_it_is() {
        assert!(webp(&RgbaImage::new(16_384, 2)).is_none() && webp(&RgbaImage::new(0, 0)).is_none());
        assert!(webp(&RgbaImage::new(16_383, 2)).is_some() && webp(&RgbaImage::new(1, 1)).is_some());
    }
}
