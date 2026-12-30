//! Tries out recording on a real PC, without showing or keeping anything of it.
//! Alone it makes videos of made-up frames and a tone, and reads them back. With `--window` it also opens a small window
//! of its own near the top left of the main screen and records only that, with what the PC plays if there's `--sound`. `--keep` leaves the files in the temporary folder.
//! With `--handles` it only counts what Windows still holds for the program after each of several videos, with nothing on the screen.

#[cfg(windows)]
fn main() {
    std::process::exit(i32::from(!check::all()));
}

#[cfg(not(windows))]
fn main() {
    println!("This only does something on Windows.");
}

#[cfg(windows)]
mod check {
    use snap::{
        film::{Reel, Rolling, Wanted, clock::place, tones},
        machine::Machine,
        marks::Box2,
    };
    use std::{
        collections::BTreeMap,
        path::{Path, PathBuf},
        ptr::{null, null_mut},
        sync::{
            atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
            mpsc,
        },
        time::{Duration, Instant},
    };
    use windows::{
        Win32::Media::MediaFoundation::*,
        core::{GUID, HSTRING, Interface, Result as Done},
    };
    use windows_sys::Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{
            Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
            LibraryLoader::GetModuleHandleW,
            Threading::{GetCurrentProcess, GetProcessHandleCount, GetProcessTimes},
        },
        UI::{HiDpi::*, WindowsAndMessaging::*},
    };

    static WENT: AtomicBool = AtomicBool::new(true);

    fn say(good: bool, what: &str) {
        println!("  {} {what}", if good { "ok  " } else { "FAIL" });
        if !good {
            WENT.store(false, Relaxed);
        }
    }

    pub fn all() -> bool {
        let has = |name: &str| std::env::args().any(|arg| arg == name);
        unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            CoInitializeEx(null(), COINIT_MULTITHREADED as u32);
        }
        if let Err(e) = unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) } {
            println!("Media Foundation isn't there: {e}");
            return false;
        }
        println!("Encoders on the graphics card: {}", cards().unwrap_or_default().join(", "));
        let folder = std::env::temp_dir().join(format!("snap-film-check-{}", std::process::id()));
        if has("--handles") {
            for sound in [false, true] {
                if let Err(why) = handles(&folder, sound) {
                    say(false, &why);
                }
            }
            let _ = std::fs::remove_dir_all(&folder);
            return WENT.load(Relaxed);
        }
        for (wide, high, rate) in [(1280, 720, 30), (642, 362, 60), (322, 242, 15), (2560, 1440, 60)] {
            if let Err(why) = made_up(&folder, wide, high, rate).and_then(|()| cut(&folder, wide, rate)) {
                say(false, &why);
            }
        }
        if has("--window") && let Err(why) = window(&folder) {
            say(false, &why);
        }
        if has("--keep") {
            println!("The files are in {}", folder.display());
        } else {
            let _ = std::fs::remove_dir_all(&folder);
        }
        println!("{}", if WENT.load(Relaxed) { "All went well." } else { "Something went wrong." });
        WENT.load(Relaxed)
    }

    fn cards() -> Done<Vec<String>> {
        let out = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: MFVideoFormat_H264 };
        let (mut found, mut many) = (null_mut::<Option<IMFActivate>>(), 0);
        unsafe {
            MFTEnumEx(MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER, None, Some(&out), &mut found, &mut many)?;
            let mut names = Vec::new();
            for at in 0..many as usize {
                if let Some(one) = found.add(at).read() {
                    let mut name = [0u16; 200];
                    let mut long = 0;
                    let _ = one.GetString(&MFT_FRIENDLY_NAME_Attribute, &mut name, Some(&mut long));
                    names.push(String::from_utf16_lossy(&name[..long as usize]));
                }
            }
            CoTaskMemFree(found.cast());
            Ok(names)
        }
    }

    // ------------------------------------------------------------ made-up frames

    /// The colours of the four quarters, red first: of the first half of the video, and of the second.
    const EARLY: [[u8; 3]; 4] = [[200, 40, 40], [40, 170, 60], [40, 60, 200], [230, 230, 230]];
    const LATE: [[u8; 3]; 4] = [[20, 20, 20], [220, 200, 40], [40, 190, 200], [190, 50, 180]];

    fn quarters(dots: &mut Vec<u8>, wide: u32, high: u32, colours: [[u8; 3]; 4], step: u32) {
        dots.clear();
        // Something that moves across the middle, away from where the colours are looked at.
        let left = step * 7 % (wide - 40);
        for y in 0..high {
            for x in 0..wide {
                let [r, g, b] = colours[usize::from(x >= wide / 2) + 2 * usize::from(y >= high / 2)];
                let moving = x >= left && x < left + 40 && y.abs_diff(high / 2) < 20;
                dots.extend(if moving { [255; 4] } else { [b, g, r, 0] });
            }
        }
    }

    fn made_up(folder: &Path, wide: u32, high: u32, rate: u32) -> Result<(), String> {
        println!("Made-up frames, {wide} x {high} at {rate}:");
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        // It ends in .part, as a real one does while it's made.
        let (part, file) = (folder.join(format!("{wide}.mp4.part")), folder.join(format!("{wide}.mp4")));
        let begun = Instant::now();
        let (mut sink, card) = snap::win::mp4_sink(&part, (wide, high), rate, 70, true)?;
        println!("  begun in {} ms, graphics card {}", begun.elapsed().as_millis(), if card { "allowed" } else { "not used" });
        let frames = rate * 3;
        let (begun, mut dots) = (Instant::now(), Vec::new());
        for at in 0..frames {
            let late = at >= frames / 2;
            // Some frames only come again, as on a screen that's still.
            if !(at % 5 == 4 && sink.again(place(at.into(), rate))?) {
                quarters(&mut dots, wide, high, if late { LATE } else { EARLY }, at);
                sink.frame(&dots, place(at.into(), rate))?;
            }
            let (from, to) = (tones::pairs(place(at.into(), rate)), tones::pairs(place(u64::from(at) + 1, rate)));
            let tone: Vec<i16> = (from..to).flat_map(|at| [((at as f64 * 440.0 * std::f64::consts::TAU / 48_000.0).sin() * 9000.0) as i16; 2]).collect();
            sink.sound(&tone, tones::lasts(from))?;
        }
        sink.finish(Duration::from_secs(3))?;
        println!("  written in {} ms", begun.elapsed().as_millis());
        std::fs::rename(&part, &file).map_err(|e| e.to_string())?;
        let seen = read(&file).map_err(|e| format!("It couldn't be read back: {e}"))?;
        seen.tell(&file);
        say(seen.wide == wide && seen.high >= high && seen.high < high + 16, "its size");
        say(seen.stamps.len() == frames as usize, "no frame is missing");
        say(seen.even(rate), "the frames are evenly spaced");
        say((seen.end - 3.0).abs() < 0.05, "it's three seconds long");
        say((seen.sound - 3.0).abs() < 0.06, "so is its sound");
        say((seen.pitch - 440.0).abs() < 5.0, "the tone has its pitch");
        say(near(&seen.first, &EARLY), "the colours of the first frame");
        say(near(&seen.last, &LATE), "the colours of the last frame");
        Ok(())
    }

    /// The middle of the one before, as the scissors on the card do it.
    fn cut(folder: &Path, wide: u32, rate: u32) -> Result<(), String> {
        println!("The second in the middle of it, cut out:");
        let (file, part) = (folder.join(format!("{wide}.mp4")), folder.join(format!("{wide} cut.mp4")));
        let pc = snap::win::Pc::default();
        let begun = Instant::now();
        let mut source = pc.look_into(&file)?;
        let about = source.about();
        println!("  {about:?}");
        let sink = pc.sink(&part, Reel::Video, about, 70)?;
        snap::cut::keep(&mut *source, sink, Duration::from_secs(1), Duration::from_secs(2), &mut |_| true)?;
        println!("  done in {} ms", begun.elapsed().as_millis());
        let seen = read(&part).map_err(|e| format!("It couldn't be read back: {e}"))?;
        seen.tell(&part);
        say(about.rate == rate && about.sound && seen.wide == wide, "it's like the whole one");
        say(seen.stamps.len().abs_diff(rate as usize) <= 1, "as many frames as there should be");
        say((seen.end - 1.0).abs() < 0.05 && (seen.sound - 1.0).abs() < 0.06, "it's one second long, with its sound");
        say((seen.pitch - 440.0).abs() < 5.0, "the tone has its pitch");
        say(near(&seen.first, &EARLY) && near(&seen.last, &LATE), "it begins and ends with the right colours");
        // What the preview on the card shows.
        let ((order, orders), (tell, shown)) = (mpsc::channel(), mpsc::channel());
        order.send(snap::cut::Order::Peek(Duration::from_millis(500))).map_err(|e| e.to_string())?;
        // It goes on until nobody can ask it for anything more.
        let order = std::cell::RefCell::new(Some(order));
        let begun = Instant::now();
        snap::cut::show(&mut *source, snap::cut::Wish { frame: (760, 560), strip: (220, 120), many: 0 }, &orders, &|seen| {
            if matches!(seen, snap::cut::Seen::Frame(..)) {
                order.take();
            }
            let _ = tell.send(seen);
        });
        println!("  one frame shown after {} ms", begun.elapsed().as_millis());
        let dot = shown.try_iter().find_map(|seen| if let snap::cut::Seen::Frame(picture, _) = seen { Some(picture.get_pixel(picture.width() / 4, picture.height() / 5).0) } else { None });
        say(dot.is_some_and(|dot| dot.iter().zip(EARLY[0]).all(|(is, was)| is.abs_diff(was) <= 14)), "the preview has its colours");
        Ok(())
    }

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtQueryInformationProcess(process: HANDLE, what: i32, out: *mut std::ffi::c_void, room: u32, used: *mut u32) -> i32;
        fn NtQueryObject(object: HANDLE, what: i32, out: *mut std::ffi::c_void, room: u32, used: *mut u32) -> i32;
    }

    /// How many of each kind the program holds: events, threads, files and so on.
    fn kinds() -> BTreeMap<String, usize> {
        let mut found = BTreeMap::new();
        // How many there are, something unused, and then five words for each, its handle first.
        let mut all = vec![0usize; 1 << 16];
        if unsafe { NtQueryInformationProcess(GetCurrentProcess(), 51, all.as_mut_ptr().cast(), (all.len() * size_of::<usize>()) as u32, null_mut()) } < 0 {
            return found;
        }
        for at in 0..all[0].min((all.len() - 2) / 5) {
            // It begins with the name: how long it is in bytes, its room, and where it is.
            let mut about = [0usize; 128];
            if unsafe { NtQueryObject(all[2 + at * 5] as HANDLE, 2, about.as_mut_ptr().cast(), size_of_val(&about) as u32, null_mut()) } >= 0 && about[1] != 0 {
                let name = unsafe { std::slice::from_raw_parts(about[1] as *const u16, (about[0] & 0xFFFF) / 2) };
                *found.entry(String::from_utf16_lossy(name)).or_insert(0) += 1;
            }
        }
        found
    }

    /// The first few videos also load what Windows needs for them, so only the later ones count.
    fn handles(folder: &Path, sound: bool) -> Result<(), String> {
        let held = || {
            let mut many = 0;
            unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut many) };
            many
        };
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        println!("Handles after each video{}:", if sound { ", with sound" } else { "" });
        let (mut dots, mut after, mut before) = (Vec::new(), Vec::new(), BTreeMap::new());
        quarters(&mut dots, 1280, 720, EARLY, 0);
        for at in 0..10 {
            let folder = folder.to_owned();
            let given = std::mem::take(&mut dots);
            // On a thread of its own, as in Snap.
            let done = std::thread::spawn(move || -> Result<Vec<u8>, String> {
                unsafe { CoInitializeEx(null(), COINIT_MULTITHREADED as u32) };
                let made = || -> Result<(), String> {
                    let (mut sink, _) = snap::win::mp4_sink(&folder.join(format!("{at}.mp4.part")), (1280, 720), 30, 70, sound)?;
                    for frame in 0..15 {
                        sink.frame(&given, place(frame, 30))?;
                    }
                    if sound {
                        sink.sound(&vec![0; tones::pairs(Duration::from_millis(500)) as usize * 2], Duration::ZERO)?;
                    }
                    sink.finish(Duration::from_millis(500))
                };
                let went = made();
                unsafe { CoUninitialize() };
                went.map(|()| given)
            });
            dots = done.join().map_err(|_| "A video broke off")??;
            std::thread::sleep(Duration::from_millis(300));
            after.push(held());
            if at == 4 {
                before = kinds();
            }
        }
        println!("  {after:?}");
        let more: Vec<_> = kinds().into_iter().map(|(kind, many)| (many as i64 - before.get(&kind).copied().unwrap_or(0) as i64, kind)).filter(|(more, _)| *more != 0).collect();
        println!("  More by the last five: {more:?}");
        // AMD's own encoder keeps three for each video, a watch on the card's settings (seen with driver 32.0.32031.5009).
        // Nothing Snap can do lets go of them. Windows' own encoder keeps none.
        say(after[9] <= after[4] + 20, &format!("{:.1} more for each of the last five", (f64::from(after[9]) - f64::from(after[4])) / 5.0));
        Ok(())
    }

    fn near(is: &[[u8; 3]; 4], was: &[[u8; 3]; 4]) -> bool {
        is.iter().flatten().zip(was.iter().flatten()).all(|(is, was)| is.abs_diff(*was) <= 14)
    }

    // ------------------------------------------------------------ reading back

    #[derive(Default)]
    struct Seen {
        codec: String,
        wide: u32,
        high: u32,
        rate: f64,
        matrix: u32,
        stamps: Vec<f64>,
        end: f64,
        first: [[u8; 3]; 4],
        last: [[u8; 3]; 4],
        /// Frames whose first quarter has the colour that's only there during the pause.
        paused: usize,
        sound: f64,
        loudest: i32,
        pitch: f64,
    }

    impl Seen {
        fn tell(&self, file: &Path) {
            let gaps: Vec<f64> = self.stamps.windows(2).map(|two| two[1] - two[0]).collect();
            let (least, most) = gaps.iter().fold((f64::MAX, 0f64), |(least, most), gap| (least.min(*gap), most.max(*gap)));
            println!("  {} {} x {}, {:.2} a second, matrix {} (1 is BT.709), {} KB", self.codec, self.wide, self.high, self.rate, self.matrix, std::fs::metadata(file).map_or(0, |about| about.len() / 1024));
            println!("  {} frames from {:.3} to {:.3} s, {:.1} to {:.1} ms apart", self.stamps.len(), self.stamps.first().unwrap_or(&0.0), self.end, least * 1000.0, most * 1000.0);
            println!("  first {:?}\n  last  {:?}", self.first, self.last);
            println!("  sound {:.3} s, loudest {}, about {:.0} Hz", self.sound, self.loudest, self.pitch);
        }

        fn even(&self, rate: u32) -> bool {
            self.stamps.windows(2).all(|two| ((two[1] - two[0]) * f64::from(rate) - 1.0).abs() < 0.1)
        }
    }

    const PAUSED: [u8; 3] = [255, 0, 255];

    fn read(file: &Path) -> Done<Seen> {
        const VIDEO: u32 = 0xFFFF_FFFC;
        const SOUND: u32 = 0xFFFF_FFFD;
        const END: u32 = 2;
        let mut seen = Seen::default();
        unsafe {
            let mut about = None;
            MFCreateAttributes(&mut about, 1)?;
            if let Some(about) = &about {
                about.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
            }
            let reader = MFCreateSourceReaderFromURL(&HSTRING::from(file.as_os_str()), about.as_ref())?;
            let is = reader.GetNativeMediaType(VIDEO, 0)?;
            seen.codec = String::from_utf8_lossy(&is.GetGUID(&MF_MT_SUBTYPE)?.data1.to_le_bytes()).into_owned();
            let rate = is.GetUINT64(&MF_MT_FRAME_RATE)?;
            seen.rate = (rate >> 32) as f64 / (rate as u32).max(1) as f64;
            seen.matrix = is.GetUINT32(&MF_MT_YUV_MATRIX).unwrap_or(0);
            let size = is.GetUINT64(&MF_MT_FRAME_SIZE)?;
            (seen.wide, seen.high) = ((size >> 32) as u32, size as u32);
            let ask = |stream: u32, major: &GUID, sub: &GUID| -> Done<()> {
                let kind = MFCreateMediaType()?;
                kind.SetGUID(&MF_MT_MAJOR_TYPE, major)?;
                kind.SetGUID(&MF_MT_SUBTYPE, sub)?;
                reader.SetCurrentMediaType(stream, None, &kind)
            };
            ask(VIDEO, &MFMediaType_Video, &MFVideoFormat_RGB32)?;
            let heard = ask(SOUND, &MFMediaType_Audio, &MFAudioFormat_PCM).is_ok();
            let next = |stream: u32| -> Done<Option<(i64, Option<IMFSample>)>> {
                let (mut flags, mut at, mut sample) = (0, 0, None);
                reader.ReadSample(stream, 0, None, Some(&mut flags), Some(&mut at), Some(&mut sample))?;
                Ok((flags & END == 0).then_some((at, sample)))
            };
            let row = reader.GetCurrentMediaType(VIDEO)?.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(seen.wide as i32 * 4, |row| row as i32);
            while let Some((at, sample)) = next(VIDEO)? {
                let Some(sample) = sample else { continue };
                let colours = colours(&sample, seen.wide, seen.high, row)?;
                if seen.stamps.is_empty() {
                    seen.first = colours;
                }
                seen.last = colours;
                seen.paused += usize::from(colours[0].iter().zip(PAUSED).all(|(is, was)| is.abs_diff(was) < 40));
                seen.stamps.push(at as f64 / 1e7);
                seen.end = (at + sample.GetSampleDuration().unwrap_or(0)) as f64 / 1e7;
            }
            if heard {
                let kind = reader.GetCurrentMediaType(SOUND)?;
                let (rate, channels) = (kind.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?, kind.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)? as usize);
                let (mut many, mut turns, mut before) = (0usize, 0, 0i16);
                while let Some((_, sample)) = next(SOUND)? {
                    let Some(sample) = sample else { continue };
                    let memory = sample.ConvertToContiguousBuffer()?;
                    let (mut data, mut long) = (null_mut(), 0);
                    memory.Lock(&mut data, None, Some(&mut long))?;
                    let all = std::slice::from_raw_parts(data.cast::<i16>(), long as usize / 2);
                    for one in all.iter().step_by(channels) {
                        turns += i32::from(before < 0 && *one >= 0);
                        before = *one;
                        seen.loudest = seen.loudest.max(i32::from(*one).abs());
                    }
                    many += all.len() / channels;
                    memory.Unlock()?;
                }
                seen.sound = many as f64 / f64::from(rate);
                seen.pitch = f64::from(turns) / seen.sound.max(0.001);
            }
        }
        Ok(seen)
    }

    /// The colours near the four corners.
    /// `row` is how far one row is from the next, for memory that doesn't say so itself. Below nought it's upside down.
    fn colours(sample: &IMFSample, wide: u32, high: u32, row: i32) -> Done<[[u8; 3]; 4]> {
        unsafe {
            let look = |top: *const u8, row: i32| {
                [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(x, y)| {
                    let (x, y) = ([wide / 8, wide - wide / 8][x], [high / 8, high - high / 8][y]);
                    let dot = top.offset(row as isize * y as isize + x as isize * 4);
                    [*dot.add(2), *dot.add(1), *dot]
                })
            };
            let memory = sample.GetBufferByIndex(0)?;
            if let Ok(flat) = memory.cast::<IMF2DBuffer>() {
                let (mut top, mut row) = (null_mut(), 0);
                flat.Lock2D(&mut top, &mut row)?;
                let found = look(top, row);
                flat.Unlock2D()?;
                return Ok(found);
            }
            let (mut data, mut long) = (null_mut(), 0);
            memory.Lock(&mut data, None, Some(&mut long))?;
            // Its rows may be filled up to whole blocks of 16, which only shows in how much there is.
            let full = |many: u32| many.next_multiple_of(16);
            let row = if long == full(wide) * 4 * full(high) { full(wide) as i32 * 4 * row.signum() } else { row };
            let each = row.unsigned_abs();
            let found = (each >= wide * 4 && long >= each * high).then(|| look(if row < 0 { data.add((each * (long / each - 1)) as usize) } else { data }, row));
            memory.Unlock()?;
            found.ok_or_else(|| windows::core::Error::from_hresult(windows::Win32::Foundation::E_UNEXPECTED))
        }
    }

    // ------------------------------------------------------------ a window of its own

    const PLACE: Box2 = Box2::new(1300, 10, 1300 + 642, 10 + 362);
    /// What it shows: the usual, or the colour of the pause.
    static SHOWS: AtomicU32 = AtomicU32::new(0);
    static DRAWN: AtomicU32 = AtomicU32::new(0);

    unsafe extern "system" fn heard(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe {
            match message {
                WM_TIMER => _ = InvalidateRect(window, null(), 0),
                WM_CLOSE => _ = DestroyWindow(window),
                WM_DESTROY => PostQuitMessage(0),
                WM_PAINT => {
                    let mut paint: PAINTSTRUCT = std::mem::zeroed();
                    let on = BeginPaint(window, &mut paint);
                    let step = DRAWN.fetch_add(1, Relaxed) as i32;
                    let paused = SHOWS.load(Relaxed) == 1;
                    let (memory, picture) = (CreateCompatibleDC(on), CreateCompatibleBitmap(on, PLACE.wide(), PLACE.high()));
                    let before = SelectObject(memory, picture);
                    let fill = |rect: RECT, [r, g, b]: [u8; 3]| {
                        let brush = CreateSolidBrush(u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16);
                        FillRect(memory, &rect, brush);
                        DeleteObject(brush);
                    };
                    let (w, h) = (PLACE.wide(), PLACE.high());
                    for at in 0..4 {
                        let (x, y) = (at % 2, at / 2);
                        fill(RECT { left: x * w / 2, top: y * h / 2, right: (x + 1) * w / 2, bottom: (y + 1) * h / 2 }, if paused { PAUSED } else { EARLY[at as usize] });
                    }
                    for (at, colour) in LATE.iter().enumerate() {
                        let x = (step * (3 + at as i32)) % (w - 30);
                        let y = h / 2 - 60 + at as i32 * 30;
                        fill(RECT { left: x, top: y, right: x + 30, bottom: y + 30 }, *colour);
                    }
                    BitBlt(on, 0, 0, w, h, memory, 0, 0, SRCCOPY);
                    SelectObject(memory, before);
                    DeleteObject(picture);
                    DeleteDC(memory);
                    EndPaint(window, &paint);
                }
                _ => return DefWindowProcW(window, message, w, l),
            }
            0
        }
    }

    fn show(tell: &mpsc::Sender<isize>) {
        let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<_>>();
        unsafe {
            let (class, title) = (wide("SnapFilmCheck"), wide("Snap film check"));
            let about = WNDCLASSW { lpfnWndProc: Some(heard), hInstance: GetModuleHandleW(null()), lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
            RegisterClassW(&about);
            let window = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class.as_ptr(), title.as_ptr(), WS_POPUP, PLACE.left, PLACE.top, PLACE.wide(), PLACE.high(), null_mut(), null_mut(), GetModuleHandleW(null()), null());
            if !window.is_null() {
                ShowWindow(window, SW_SHOWNOACTIVATE);
                SetTimer(window, 1, 10, None);
            }
            let _ = tell.send(window as isize);
            let mut message: MSG = std::mem::zeroed();
            while !window.is_null() && GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
                DispatchMessageW(&message);
            }
        }
    }

    /// Whether nothing else lies on it, so that nothing else can get into the file.
    fn alone(window: isize) -> bool {
        (0..=8).all(|x| {
            (0..=6).all(|y| {
                let at = POINT { x: PLACE.left + (PLACE.wide() - 1) * x / 8, y: PLACE.top + (PLACE.high() - 1) * y / 6 };
                unsafe { WindowFromPoint(at) as isize == window }
            })
        })
    }

    /// Seconds that all threads of this program worked for.
    fn worked() -> f64 {
        let mut times: [FILETIME; 4] = unsafe { std::mem::zeroed() };
        let [made, gone, kernel, user] = &mut times;
        unsafe { GetProcessTimes(GetCurrentProcess(), made, gone, kernel, user) };
        [times[2], times[3]].iter().map(|time| (u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)) as f64 / 1e7).sum()
    }

    fn window(folder: &Path) -> Result<(), String> {
        let (tell, there) = mpsc::channel();
        let showing = std::thread::spawn(move || show(&tell));
        let window = there.recv().ok().filter(|window| *window != 0).ok_or("The window didn't open")?;
        std::thread::sleep(Duration::from_millis(700));
        let went = filmed(folder, window);
        unsafe { PostMessageW(window as HWND, WM_CLOSE, 0, 0) };
        let _ = showing.join();
        went
    }

    fn filmed(folder: &Path, window: isize) -> Result<(), String> {
        let wanted = |name: &str, reel: Reel, scale: u32| Wanted { reel, area: PLACE, rate: 60, scale, quality: 70, pointer: false, clicks: false, sound: reel == Reel::Video && hears(), mic: false, hide_secrets: true, wait: Duration::ZERO, to: folder.join(name) };
        for (name, scale) in [("window.mp4", 100), ("smaller.mp4", 50)] {
            println!("The window, at {scale} percent:");
            if !alone(window) {
                return Err("Something lies on top of the window, so it isn't recorded".into());
            }
            let wanted = wanted(name, Reel::Video, scale);
            let begun = Instant::now();
            let mut rolling = begin(&wanted)?;
            println!("  begun in {} ms", begun.elapsed().as_millis());
            let (before, began) = (worked(), Instant::now());
            wait(window, 2000)?;
            rolling.pause(true);
            SHOWS.store(1, Relaxed);
            let stood = rolling.long();
            wait(window, 1000)?;
            say(rolling.long() == stood, "the time stands still in a pause");
            SHOWS.store(0, Relaxed);
            wait(window, 200)?;
            rolling.pause(false);
            wait(window, 2000)?;
            let (used, took) = (worked() - before, began.elapsed().as_secs_f64());
            if let Some(why) = rolling.wrong() {
                say(false, &format!("it stopped by itself: {why}"));
            }
            let begun = Instant::now();
            let made = rolling.stop()?;
            println!("  stopped in {} ms. {:.0}% of one processor core, with the window's own drawing", begun.elapsed().as_millis(), used / took * 100.0);
            println!("  {} x {}, {:.3} s, {} KB, but: {:?}", made.wide, made.high, made.long.as_secs_f64(), made.bytes / 1024, made.but);
            let seen = read(&made.file).map_err(|e| format!("It couldn't be read back: {e}"))?;
            seen.tell(&made.file);
            let long = made.long.as_secs_f64();
            println!("  {} of {} frames", seen.stamps.len(), (long * 60.0).round());
            say((long - 4.0).abs() < 0.15, "it's about four seconds long");
            say((seen.end - long).abs() < 0.05, "the video is as long as it says");
            say(!hears() || (seen.sound - seen.end).abs() < 0.06, "the sound is as long as the video");
            say(seen.stamps.len() as f64 > long * 60.0 * 0.9, "nearly all frames are there");
            say(seen.paused == 0, "nothing of the pause is on it");
            say(near(&seen.first, &EARLY) && near(&seen.last, &EARLY), "the colours are right");
            say((made.first.width(), made.first.height()) == (made.wide, made.high) && !part(&wanted.to).exists(), "its first frame is there, and nothing half done");
        }
        println!("One that's thrown away:");
        let wanted = wanted("gone.mp4", Reel::Video, 100);
        let rolling = begin(&wanted)?;
        wait(window, 400)?;
        let begun = Instant::now();
        drop(rolling);
        println!("  gone in {} ms", begun.elapsed().as_millis());
        say(!wanted.to.exists() && !part(&wanted.to).exists(), "no file is left");
        Ok(())
    }

    /// Whether what the PC plays may be in it as well.
    fn hears() -> bool {
        std::env::args().any(|arg| arg == "--sound")
    }

    fn part(file: &Path) -> PathBuf {
        PathBuf::from(format!("{}.part", file.display()))
    }

    fn begin(wanted: &Wanted) -> Result<Box<dyn Rolling>, String> {
        snap::win::Pc::default().film(wanted.clone())
    }

    /// Gives up as soon as something else gets on top: that's nobody's to record.
    fn wait(window: isize, ms: u64) -> Result<(), String> {
        let until = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < until {
            if !alone(window) {
                return Err("Something got on top of the window, so the recording was thrown away".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    }
}
