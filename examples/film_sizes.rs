//! How big videos get on this PC and how close they stay to what was recorded, for each way to spend the bits. Every frame is made up,
//! nothing is shown or recorded, and the files are gone afterwards. Takes a few minutes. With a folder behind it, a piece of one frame of
//! each is put there as a picture, to look at them side by side.

#[cfg(windows)]
fn main() {
    if let Err(why) = sizes::all() {
        println!("Something went wrong: {why}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    println!("This only does something on Windows.");
}

#[cfg(windows)]
mod sizes {
    use snap::film::{
        clock::place,
        dots::{Spend, finest, nv12},
    };
    use std::{path::Path, ptr::null_mut, time::{Duration, Instant}};
    use windows::{
        Win32::{Media::MediaFoundation::*, System::Com::{COINIT_MULTITHREADED, CoInitializeEx}},
        core::{HSTRING, Interface, Result as Done},
    };

    const WIDE: usize = 2560;
    const HIGH: usize = 1440;
    const RATE: u32 = 30;
    const FRAMES: usize = 150;

    /// Made-up chance, the same each time.
    struct Dice(u32);

    impl Dice {
        fn next(&mut self) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            self.0
        }
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Shows { Rest, Scroll, Game }

    /// A long page of something like small text, or a big coloured landscape.
    struct Stage { shows: Shows, wide: usize, dots: Vec<u32>, dice: Dice }

    impl Stage {
        fn new(shows: Shows) -> Self {
            let mut dice = Dice(7);
            if shows == Shows::Game {
                let (wide, high) = (3200, 1800);
                let mut sums = vec![[110.0f32; 3]; wide * high];
                for (step, strong) in [(400, 70.0), (80, 60.0), (16, 35.0), (4, 18.0)] {
                    let (across, down) = (wide / step + 2, high / step + 2);
                    let grid: Vec<[f32; 3]> = (0..across * down).map(|_| [0; 3].map(|_: i32| (dice.next() % 256) as f32 / 128.0 - 1.0)).collect();
                    for (at, sum) in sums.iter_mut().enumerate() {
                        let (x, y) = (at % wide, at / wide);
                        let (part, row) = ((x % step) as f32 / step as f32, (y % step) as f32 / step as f32);
                        let corner = y / step * across + x / step;
                        for (one, sum) in sum.iter_mut().enumerate() {
                            let mix = |at: usize| grid[at][one] * (1.0 - part) + grid[at + 1][one] * part;
                            *sum += strong * (mix(corner) * (1.0 - row) + mix(corner + across) * row);
                        }
                    }
                }
                let dots = sums.iter().map(|sum| sum.iter().fold(0, |all, one| all << 8 | one.clamp(0.0, 255.0) as u32)).collect();
                return Self { shows, wide, dots, dice };
            }
            let high = if shows == Shows::Rest { HIGH } else { HIGH + FRAMES * 22 };
            let mut dots = vec![0xFFFFFF; WIDE * high];
            for line in 0..high / 26 {
                let mut x = 60;
                while x < WIDE - 700 {
                    // A letter: a few strokes, softened at one side as real ones are.
                    let shape = dice.next();
                    if shape % 6 == 0 {
                        x += 7;
                        continue;
                    }
                    for y in 0..14 {
                        for across in 0..8 {
                            let on = match across { 0 => shape & 64 != 0, 7 => shape & 128 != 0, _ => y == 0 && shape & 256 != 0 || y == 7 && shape & 512 != 0 || y == 13 && shape & 1024 != 0 };
                            if on {
                                let at = (line * 26 + y + 4) * WIDE + x + across;
                                (dots[at], dots[at + 1]) = (0x1E1E28, 0x9A9AA0);
                            }
                        }
                    }
                    x += 11;
                }
                // Pictures beside it.
                if line % 20 < 9 {
                    for y in line * 26..line * 26 + 26 {
                        for x in WIDE - 600..WIDE - 80 {
                            dots[y * WIDE + x] = ((x * 255 / WIDE) as u32) << 16 | ((y / 2 % 256) as u32) << 8 | 0x90 + (dice.next() & 7);
                        }
                    }
                }
            }
            Self { shows, wide: WIDE, dots, dice }
        }

        fn frame(&mut self, at: usize, out: &mut Vec<u8>) {
            out.clear();
            let turn = at as f32;
            let (left, top) = match self.shows {
                Shows::Rest => (0, 0),
                Shows::Scroll => (0, at * 22),
                Shows::Game => ((320.0 + 300.0 * (turn / 22.0).sin()) as usize, (180.0 + 170.0 * (turn / 17.0).cos()) as usize),
            };
            for y in 0..HIGH {
                let row = &self.dots[(top + y) * self.wide + left..][..WIDE];
                if self.shows == Shows::Game {
                    // Its own grain in every frame, which is the hardest there is.
                    out.extend(row.iter().flat_map(|dot| {
                        let add = self.dice.next();
                        [0, 8, 16, 24].map(|by| ((dot >> by & 255) as i32 + (add >> by & 7) as i32 - 3).clamp(0, 255) as u8)
                    }));
                } else {
                    out.extend(row.iter().flat_map(|dot| dot.to_le_bytes()));
                }
            }
            if self.shows == Shows::Rest && at % 30 < 15 {
                for y in 300..324 {
                    out[(y * WIDE + 300) * 4..][..8].fill(0);
                }
            }
        }
    }

    pub fn all() -> Result<(), String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_LITE).map_err(|e| e.to_string())?;
        }
        let folder = std::env::temp_dir().join(format!("snap-film-sizes-{}", std::process::id()));
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        println!("{WIDE} x {HIGH}, {RATE} a second, {} s each. Closeness: 1 is every dot as it was, first all frames that were looked at, then the worst.", FRAMES as u32 / RATE);
        let ways = [(70, Spend::All), (70, Spend::Floor(21)), (70, Spend::Floor(finest(70))), (70, Spend::Floor(25)), (70, Spend::Even(23)), (70, Spend::Even(26)), (40, Spend::All), (40, Spend::Floor(finest(40))), (95, Spend::All), (95, Spend::Floor(finest(95)))];
        let look = std::env::args().nth(1).map(std::path::PathBuf::from);
        if let Some(look) = &look {
            std::fs::create_dir_all(look).map_err(|e| e.to_string())?;
        }
        for (shows, name) in [(Shows::Rest, "A page that rests"), (Shows::Scroll, "A page that scrolls"), (Shows::Game, "Like a game")] {
            println!("{name}:");
            let stage = Stage::new(shows);
            for (quality, spend) in ways {
                let file = folder.join("one.mp4");
                let picture = look.as_ref().map(|look| look.join(format!("{name}, {quality} {spend:?}.png")));
                match one(&stage, &file, quality, spend, picture.as_deref()) {
                    Ok(said) => println!("  quality {quality:3} {:<11} {said}", format!("{spend:?}")),
                    Err(why) => println!("  quality {quality:3} {spend:?} failed: {why}"),
                }
                let _ = std::fs::remove_file(&file);
            }
        }
        let _ = std::fs::remove_dir_all(&folder);
        Ok(())
    }

    fn one(stage: &Stage, file: &Path, quality: u32, spend: Spend, picture: Option<&Path>) -> Result<String, String> {
        let again = || Stage { shows: stage.shows, wide: stage.wide, dots: stage.dots.clone(), dice: Dice(99) };
        let mut dots = Vec::with_capacity(WIDE * HIGH * 4);
        let (mut sink, card, heeds) = snap::win::mp4_spending(file, (WIDE as u32, HIGH as u32), RATE, quality, false, spend)?;
        let (mut now, since) = (again(), Instant::now());
        for at in 0..FRAMES {
            now.frame(at, &mut dots);
            sink.frame(&dots, place(at as u64, RATE))?;
        }
        sink.finish(Duration::from_secs(FRAMES as u64 / u64::from(RATE)))?;
        let took = since.elapsed().as_millis();
        let big = std::fs::metadata(file).map_or(0, |about| about.len()) / 1024;
        let (mean, worst, many) = close(file, again(), picture).map_err(|e| format!("{big} KB, but it can't be read back: {e}"))?;
        Ok(format!("{big:6} KB, {:5.1} Mbit/s, close {mean:.4} {worst:.4}, {many} frames, {took} ms, card {card}, heeds {heeds}", big as f64 * 8.0 * f64::from(RATE) / 1024.0 / FRAMES as f64))
    }

    /// How alike the brightness of the frames is (SSIM on squares of 8), of every tenth frame: the mean, the worst, and how many frames there are.
    fn close(file: &Path, mut stage: Stage, picture: Option<&Path>) -> Done<(f64, f64, usize)> {
        const VIDEO: u32 = 0xFFFF_FFFC;
        let (mut dots, mut was) = (Vec::new(), vec![0; WIDE * HIGH * 3 / 2]);
        let (mut sum, mut worst, mut looked, mut many) = (0.0, 1f64, 0, 0);
        unsafe {
            let reader = MFCreateSourceReaderFromURL(&HSTRING::from(file.as_os_str()), None)?;
            let kind = MFCreateMediaType()?;
            kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            kind.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
            reader.SetCurrentMediaType(VIDEO, None, &kind)?;
            loop {
                let (mut flags, mut sample) = (0, None);
                reader.ReadSample(VIDEO, 0, None, Some(&mut flags), None, Some(&mut sample))?;
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    break;
                }
                let Some(sample) = sample else { continue };
                // Each frame has to be made, or the chance in it would be another.
                stage.frame(many, &mut dots);
                if many % 10 == 5 {
                    nv12(&dots, WIDE, HIGH, &mut was);
                    let flat: IMF2DBuffer = sample.GetBufferByIndex(0)?.cast()?;
                    let (mut top, mut row) = (null_mut(), 0);
                    flat.Lock2D(&mut top, &mut row)?;
                    let alike = alike(&was, |x, y| *top.offset(row as isize * y as isize + x as isize));
                    if many == 75 && let Some(picture) = picture {
                        let dot = |x: usize, y: usize| i32::from(*top.offset(row as isize * y as isize + x as isize));
                        piece(picture, |x, y| [dot(x, y), dot(x & !1, HIGH + y / 2), dot(x | 1, HIGH + y / 2)]);
                        // The same as it was, once for all of them.
                        let is = |x: usize, y: usize| i32::from(was[y * WIDE + x]);
                        piece(&picture.with_file_name(format!("{}, as it was.png", if stage.shows == Shows::Rest { "A page that rests" } else if stage.shows == Shows::Scroll { "A page that scrolls" } else { "Like a game" })), |x, y| [is(x, y), is(x & !1, HIGH + y / 2), is(x | 1, HIGH + y / 2)]);
                    }
                    flat.Unlock2D()?;
                    (sum, worst, looked) = (sum + alike, worst.min(alike), looked + 1);
                }
                many += 1;
            }
        }
        Ok((sum / f64::from(looked.max(1)), worst, many))
    }

    fn piece(file: &Path, dot: impl Fn(usize, usize) -> [i32; 3]) {
        let picture = image::RgbImage::from_fn(700, 420, |x, y| {
            let [bright, blue, red] = dot(x as usize + 1500, y as usize + 200).map(f64::from);
            let (bright, blue, red) = ((bright - 16.0) * 1.1644, blue - 128.0, red - 128.0);
            image::Rgb([bright + 1.7927 * red, bright - 0.2132 * blue - 0.5329 * red, bright + 2.1124 * blue].map(|one| one.round().clamp(0.0, 255.0) as u8))
        });
        let _ = picture.save(file);
    }

    fn alike(was: &[u8], is: impl Fn(usize, usize) -> u8) -> f64 {
        let (mut sum, mut many) = (0.0, 0);
        for top in (0..HIGH - 7).step_by(8) {
            for left in (0..WIDE - 7).step_by(8) {
                let (mut a, mut b, mut aa, mut bb, mut ab) = (0i64, 0i64, 0i64, 0i64, 0i64);
                for y in top..top + 8 {
                    for x in left..left + 8 {
                        let (one, two) = (i64::from(was[y * WIDE + x]), i64::from(is(x, y)));
                        (a, b, aa, bb, ab) = (a + one, b + two, aa + one * one, bb + two * two, ab + one * two);
                    }
                }
                let (ma, mb) = (a as f64 / 64.0, b as f64 / 64.0);
                let (va, vb, both) = (aa as f64 / 64.0 - ma * ma, bb as f64 / 64.0 - mb * mb, ab as f64 / 64.0 - ma * mb);
                sum += (2.0 * ma * mb + 6.5025) * (2.0 * both + 58.5225) / ((ma * ma + mb * mb + 6.5025) * (va + vb + 58.5225));
                many += 1;
            }
        }
        sum / f64::from(many)
    }
}
