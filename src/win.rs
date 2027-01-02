//! The real PC: its screens and windows, the clipboard, keys that work everywhere, and reading what's on a picture.

use crate::{
    cut::{About, Gif, Source},
    film::{Reel, Rolling, Sink, Wanted},
    keys::{Combo, Heard, Job, Listener},
    machine::{Grab, Machine, Pane, PinLook, is_secret, most_zoom, secret_parts},
    marks::Box2,
    names::When,
    reading::{Line, lines},
    share::web::{Answer, Ask},
};
use eframe::egui::{Rect, pos2, vec2};
use image::RgbaImage;
use std::{
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::{Arc, Mutex, mpsc},
    thread::JoinHandle,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::{
        Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
        DataExchange::*,
        LibraryLoader::GetModuleHandleW,
        Memory::*,
        SystemInformation::GetLocalTime,
        Threading::*,
        Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
    },
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

mod edge;
mod film;
mod keys;
mod pins;
mod scroll;
mod web;

#[doc(hidden)]
pub use film::{mp4_sink, mp4_spending};

pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn text(from: &[u16]) -> String {
    String::from_utf16_lossy(&from[..from.iter().position(|c| *c == 0).unwrap_or(from.len())])
}

fn box2(rect: RECT) -> Box2 {
    Box2::new(rect.left, rect.top, rect.right, rect.bottom)
}

/// For as long as it's there, this thread may use the parts of Windows that need it.
struct Com(bool);

impl Com {
    fn new() -> Self {
        Self(unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) } >= 0)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

fn open(what: &str, with: Option<&str>) {
    let with = with.map(wide);
    unsafe { ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(what).as_ptr(), with.as_ref().map_or(null(), |w| w.as_ptr()), null(), SW_SHOWNORMAL) };
}

// ------------------------------------------------------------ the screens

/// The dots of a part of the desktop, blue first, and the pointer on top if it's wanted.
fn dots(at: Box2, pointer: bool) -> Option<Vec<u8>> {
    let (w, h) = (at.wide(), at.high());
    unsafe {
        let screen = GetDC(null_mut());
        let memory = CreateCompatibleDC(screen);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut found = None;
        if !bitmap.is_null() && !bits.is_null() {
            let before = SelectObject(memory, bitmap);
            if BitBlt(memory, 0, 0, w, h, screen, at.left, at.top, SRCCOPY | CAPTUREBLT) != 0 {
                if pointer {
                    draw_pointer(memory, at);
                }
                GdiFlush();
                found = Some(std::slice::from_raw_parts(bits.cast::<u8>(), w as usize * h as usize * 4).to_vec());
            }
            SelectObject(memory, before);
        }
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(null_mut(), screen);
        found
    }
}

unsafe fn draw_pointer(on: HDC, at: Box2) {
    unsafe {
        let mut now: CURSORINFO = std::mem::zeroed();
        now.cbSize = size_of::<CURSORINFO>() as u32;
        if GetCursorInfo(&mut now) == 0 || now.flags != CURSOR_SHOWING {
            return;
        }
        let mut about: ICONINFO = std::mem::zeroed();
        if GetIconInfo(now.hCursor, &mut about) != 0 {
            let (x, y) = (now.ptScreenPos.x - about.xHotspot as i32 - at.left, now.ptScreenPos.y - about.yHotspot as i32 - at.top);
            DrawIconEx(on, x, y, now.hCursor, 0, 0, 0, null_mut(), DI_NORMAL);
            DeleteObject(about.hbmMask);
            DeleteObject(about.hbmColor);
        }
    }
}

fn screens() -> Vec<Box2> {
    unsafe extern "system" fn one(_: HMONITOR, _: HDC, rect: *mut RECT, all: LPARAM) -> i32 {
        unsafe { (*(all as *mut Vec<Box2>)).push(box2(*rect)) };
        1
    }
    let mut all: Vec<Box2> = Vec::new();
    unsafe { EnumDisplayMonitors(null_mut(), null(), Some(one), &raw mut all as LPARAM) };
    // The main one always starts at nought, and is the first.
    all.sort_by_key(|screen| ((screen.left, screen.top) != (0, 0), screen.left, screen.top));
    all
}

/// Where it really is, without the shadow's room that Windows counts to it.
fn frame(window: HWND) -> Option<Box2> {
    unsafe {
        let mut rect: RECT = std::mem::zeroed();
        let size = size_of::<RECT>() as u32;
        if DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS as u32, (&raw mut rect).cast(), size) != 0 && GetWindowRect(window, &mut rect) == 0 {
            return None;
        }
        Some(box2(rect)).filter(|area| area.wide() > 4 && area.high() > 4)
    }
}

fn class(window: HWND) -> String {
    let mut name = [0u16; 128];
    unsafe { GetClassNameW(window, name.as_mut_ptr(), 128) };
    text(&name)
}

/// The name of the program it belongs to, without its ending.
fn app(window: HWND) -> String {
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(window, &mut id);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if process.is_null() {
            return String::new();
        }
        let (mut path, mut long) = ([0u16; 1024], 1024);
        let there = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut long);
        CloseHandle(process);
        if there == 0 {
            return String::new();
        }
        let stem = Path::new(&text(&path)).file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
        let mut letters = stem.chars();
        letters.next().map(|first| first.to_uppercase().collect::<String>() + letters.as_str()).unwrap_or_default()
    }
}

fn is_own(window: HWND) -> bool {
    let mut whose = 0;
    unsafe {
        GetWindowThreadProcessId(window, &mut whose);
        whose == GetCurrentProcessId()
    }
}

fn is_desktop(window: HWND) -> bool {
    matches!(class(window).as_str(), "Progman" | "WorkerW")
}

/// Every window that can be seen, the one in front first, each with its parts.
fn panes(screens: &[Box2]) -> Vec<Pane> {
    struct Looking<'a> { all: Vec<Pane>, screens: &'a [Box2], front: HWND }
    unsafe extern "system" fn part(window: HWND, all: LPARAM) -> i32 {
        let (all, of) = unsafe { &mut *(all as *mut (Vec<Pane>, Box2)) };
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        if unsafe { IsWindowVisible(window) != 0 && GetWindowRect(window, &mut rect) != 0 } {
            let area = box2(rect).meet(*of);
            if area.wide() > 8 && area.high() > 8 && area != *of {
                all.push(Pane { area, part: true, ..Default::default() });
            }
        }
        i32::from(all.len() < 400)
    }
    unsafe extern "system" fn one(window: HWND, all: LPARAM) -> i32 {
        let looking = unsafe { &mut *(all as *mut Looking) };
        unsafe {
            if IsWindowVisible(window) == 0 || IsIconic(window) != 0 {
                return 1;
            }
            let mut cloaked = 0u32;
            DwmGetWindowAttribute(window, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), 4);
            let mut whose = 0;
            GetWindowThreadProcessId(window, &mut whose);
            if cloaked != 0 || whose == GetCurrentProcessId() {
                return 1;
            }
            let how = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
            let Some(area) = frame(window) else { return 1 };
            // Something see-through that lies over a whole screen isn't what anyone points at. Some taskbars and overlays do that.
            let over_all = looking.screens.iter().any(|screen| area.meet(*screen) == *screen);
            let sheet = how & WS_EX_TRANSPARENT != 0 || over_all && window != looking.front && !is_desktop(window) && how & (WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP) != 0;
            if sheet {
                return 1;
            }
            let mut title = [0u16; 256];
            GetWindowTextW(window, title.as_mut_ptr(), 256);
            let title = if is_desktop(window) { String::new() } else { text(&title) };
            looking.all.push(Pane { area, title, app: if is_desktop(window) { "Desktop".into() } else { app(window) }, part: false });
            let mut parts = (Vec::<Pane>::new(), area);
            if !is_desktop(window) {
                EnumChildWindows(window, Some(part), &raw mut parts as LPARAM);
            }
            looking.all.append(&mut parts.0);
        }
        1
    }
    let mut looking = Looking { all: Vec::new(), screens, front: unsafe { GetForegroundWindow() } };
    unsafe { EnumWindows(Some(one), &raw mut looking as LPARAM) };
    looking.all
}

/// Whether what's behind it may be seen through it.
fn see_through(window: HWND) -> bool {
    unsafe {
        let how = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
        let (mut key, mut solid, mut which) = (0, 0u8, 0);
        let mut whole = || GetLayeredWindowAttributes(window, &mut key, &mut solid, &mut which) != 0 && which == LWA_ALPHA && solid == 255;
        how & WS_EX_TRANSPARENT != 0 || how & WS_EX_LAYERED != 0 && !whole()
    }
}

/// Where Stash and Swap can be seen right now. Only what surely covers them counts as being in front of them.
fn secrets(screens: &[Box2]) -> Vec<Box2> {
    struct Looking<'a> { all: Vec<Pane>, screens: &'a [Box2], front: HWND }
    unsafe extern "system" fn one(window: HWND, all: LPARAM) -> i32 {
        let looking = unsafe { &mut *(all as *mut Looking) };
        let mut cloaked = 0u32;
        unsafe { DwmGetWindowAttribute(window, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), 4) };
        if unsafe { IsWindowVisible(window) == 0 || IsIconic(window) != 0 } || cloaked != 0 || is_own(window) {
            return 1;
        }
        let Some(area) = frame(window) else { return 1 };
        let app = app(window);
        // Some taskbars and overlays lie over a whole screen, and nearly all of them is clear.
        let how = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } as u32;
        let sheet = window != looking.front && how & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP) != 0 && looking.screens.iter().any(|screen| area.meet(*screen) == *screen);
        if is_secret(&app) || !sheet && !see_through(window) {
            looking.all.push(Pane { area, app, ..Default::default() });
        }
        1
    }
    let mut looking = Looking { all: Vec::new(), screens, front: unsafe { GetForegroundWindow() } };
    unsafe { EnumWindows(Some(one), &raw mut looking as LPARAM) };
    secret_parts(&looking.all)
}

/// Paints over these parts of the desktop on a picture of this much of it.
fn hide(picture: &mut RgbaImage, of: Box2, parts: &[Box2]) {
    for part in parts {
        let part = part.meet(of).moved(-of.left, -of.top);
        for y in part.top..part.bottom {
            for x in part.left..part.right {
                picture.put_pixel(x as u32, y as u32, image::Rgba([0x20, 0x23, 0x25, 255]));
            }
        }
    }
}

fn grab(pointer: bool, hide_secrets: bool) -> Result<Grab, String> {
    let all = screens();
    let first = *all.first().ok_or("There’s no screen")?;
    let whole = all.iter().fold(first, |a, b| Box2::new(a.left.min(b.left), a.top.min(b.top), a.right.max(b.right), a.bottom.max(b.bottom)));
    // A pin or the popup isn't what anyone means by the window in front.
    let front = Some(unsafe { GetForegroundWindow() }).filter(|front| !is_own(*front)).unwrap_or(null_mut());
    // Asked before the picture is taken, as a window may move in between either way and this is the slower one.
    let mut panes = panes(&all);
    // Before and after, as one may open or move right then.
    let mut hidden = if hide_secrets { secrets(&all) } else { Vec::new() };
    let mut bytes = dots(whole, pointer).ok_or("Windows wouldn’t let that be shot")?;
    if hide_secrets {
        hidden.extend(secrets(&all));
    }
    let mut at = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut at) };
    let fills = (!front.is_null() && !is_desktop(front)).then(|| frame(front)).flatten();
    let framed = unsafe { GetWindowLongPtrW(front, GWL_STYLE) } as u32 & WS_CAPTION == WS_CAPTION;
    let game = !framed && fills.is_some_and(|area| all.iter().any(|screen| area.meet(*screen) == *screen));

    let move_it = |area: Box2| area.moved(-whole.left, -whole.top);
    for pane in &mut panes {
        pane.area = move_it(pane.area);
    }
    for dot in bytes.chunks_exact_mut(4) {
        dot.swap(0, 2);
        dot[3] = 255;
    }
    let mut picture = RgbaImage::from_raw(whole.wide() as u32, whole.high() as u32, bytes).ok_or("Windows gave half a picture")?;
    hide(&mut picture, whole, &hidden);
    let front = fills.map(move_it);
    Ok(Grab { picture, origin: (whole.left, whole.top), screens: all.into_iter().map(move_it).collect(), panes, front, pointer: (at.x - whole.left, at.y - whole.top), game })
}

// ------------------------------------------------------------ the clipboard

/// What Snap put there last: its own number for it, and how often the clipboard had changed by then.
static LAST: Mutex<(u64, u32)> = Mutex::new((0, 0));

/// Whether the clipboard, which is open, is still as it was at one of these counts. Windows may count once more when it makes another
/// format of a picture for somebody, so Snap's own copies are also known by their number.
unsafe fn still_there(since: &[u32]) -> bool {
    let (mine, then) = *LAST.lock().unwrap();
    let now = unsafe { GetClipboardSequenceNumber() };
    now != 0 && since.contains(&now) || mine != 0 && since.contains(&then) && unsafe { number_there() } == Some(mine)
}

unsafe fn number_there() -> Option<u64> {
    unsafe {
        let memory = GetClipboardData(format(OWN));
        if memory.is_null() || GlobalSize(memory) < 8 {
            return None;
        }
        let from = GlobalLock(memory).cast::<u64>();
        let number = (!from.is_null()).then(|| from.read_unaligned());
        GlobalUnlock(memory);
        number
    }
}

const OWN: &str = "Snap copy";

fn put(what: &[(u32, Vec<u8>)]) -> Result<(), String> {
    put_if(what, None).map(|_| ())
}

/// Fills the clipboard with all of these at once: the number of each format, and its bytes. With `since` only if nothing else was copied
/// after that, or else it says false.
fn put_if(what: &[(u32, Vec<u8>)], since: Option<&[u32]>) -> Result<bool, String> {
    const BUSY: &str = "Something else is using the clipboard";
    unsafe {
        // It belongs to a window, or some programs aren't told that it changed.
        let owner = CreateWindowExW(0, wide("STATIC").as_ptr(), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), GetModuleHandleW(null()), null());
        let opened = (0..20).any(|_| {
            OpenClipboard(owner) != 0 || {
                std::thread::sleep(Duration::from_millis(15));
                false
            }
        });
        if !opened {
            DestroyWindow(owner);
            return Err(BUSY.into());
        }
        // Nobody else can change it while it's open.
        if since.is_some_and(|since| !still_there(since)) {
            CloseClipboard();
            DestroyWindow(owner);
            return Ok(false);
        }
        EmptyClipboard();
        let mut went = true;
        // Another Snap, or the same one started again, has other numbers.
        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |time| time.as_nanos() as u64);
        let number = time ^ u64::from(std::process::id()) << 48;
        for (format, bytes) in what.iter().chain(&[(format(OWN), number.to_le_bytes().to_vec())]) {
            let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1));
            let to = if memory.is_null() { null_mut() } else { GlobalLock(memory) };
            if to.is_null() {
                went = false;
                continue;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), to.cast(), bytes.len());
            GlobalUnlock(memory);
            if SetClipboardData(*format, memory).is_null() {
                GlobalFree(memory);
                went = false;
            }
        }
        CloseClipboard();
        *LAST.lock().unwrap() = (number, GetClipboardSequenceNumber());
        DestroyWindow(owner);
        if went { Ok(true) } else { Err("Couldn’t copy that".into()) }
    }
}

fn format(name: &str) -> u32 {
    unsafe { RegisterClipboardFormatW(wide(name).as_ptr()) }
}

pub(crate) fn copy_picture(picture: &RgbaImage, quiet: bool) -> Result<(), String> {
    let mut what = of_picture(picture)?;
    if quiet {
        what.extend(hush());
    }
    put(&what)
}

/// The picture comes first: programs that go by the order, such as Word, take what they know that's nearest to the top.
fn copy_link(link: &str, picture: Option<&RgbaImage>, quiet: bool, since: &[u32]) -> Result<bool, String> {
    let mut what = picture.map_or(Ok(Vec::new()), of_picture)?;
    what.push(of_words(link));
    if quiet {
        what.extend(hush());
    }
    put_if(&what, Some(since))
}

fn of_words(words: &str) -> (u32, Vec<u8>) {
    const CF_UNICODETEXT: u32 = 13;
    let words = words.replace("\r\n", "\n").replace('\n', "\r\n");
    (CF_UNICODETEXT, wide(&words).iter().flat_map(|c| c.to_le_bytes()).collect())
}

fn of_picture(picture: &RgbaImage) -> Result<Vec<(u32, Vec<u8>)>, String> {
    use image::ImageEncoder;
    const CF_DIB: u32 = 8;
    let (w, h) = picture.dimensions();
    let mut png = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new_with_quality(&mut png, image::codecs::png::CompressionType::Fast, image::codecs::png::FilterType::Adaptive);
    encoder.write_image(picture.as_raw(), w, h, image::ExtendedColorType::Rgba8).map_err(|e| e.to_string())?;
    // From the bottom up, three bytes a dot, each line a multiple of four long: what even the oldest programs can read.
    let line = (w as usize * 3).next_multiple_of(4);
    let mut dib = Vec::with_capacity(40 + line * h as usize);
    for part in [40u32, w, h] {
        dib.extend(part.to_le_bytes());
    }
    dib.extend([1, 0, 24, 0]);
    dib.extend([0u32, (line * h as usize) as u32, 0, 0, 0, 0].iter().flat_map(|part| part.to_le_bytes()));
    for row in picture.rows().rev() {
        let start = dib.len();
        for dot in row {
            let on_white = |c: u8| ((u16::from(c) * u16::from(dot[3]) + 255 * (255 - u16::from(dot[3]))) / 255) as u8;
            dib.extend([on_white(dot[2]), on_white(dot[1]), on_white(dot[0])]);
        }
        dib.resize(start + line, 0);
    }
    Ok(vec![(format("PNG"), png), (CF_DIB, dib)])
}

/// The file as Explorer copies it: where it is, after a head that says how that's written.
fn copy_file(file: &Path, quiet: bool) -> Result<(), String> {
    const CF_HDROP: u32 = 15;
    let mut list: Vec<u8> = [20u32, 0, 0, 0, 1].into_iter().flat_map(u32::to_le_bytes).collect();
    list.extend(file.as_os_str().encode_wide().chain([0, 0]).flat_map(u16::to_le_bytes));
    let mut all = vec![(CF_HDROP, list)];
    if quiet {
        all.extend(hush());
    }
    put(&all)
}

/// What tells programs that watch the clipboard to leave this one alone.
fn hush() -> [(u32, Vec<u8>); 2] {
    ["ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory"].map(|name| (format(name), vec![0; 4]))
}

fn copy_words(words: &str, quiet: bool) -> Result<(), String> {
    let mut what = vec![of_words(words)];
    if quiet {
        what.extend(hush());
    }
    put(&what)
}

// ------------------------------------------------------------ reading

/// What Windows can read on a picture, line by line. All of it happens on this PC.
fn read(picture: &RgbaImage) -> Result<Vec<String>, String> {
    use windows::{
        Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
        Media::Ocr::OcrEngine,
        Storage::Streams::DataWriter,
    };
    const NONE: &str = "Windows has no language to read with";
    let most = OcrEngine::MaxImageDimension().map_err(|_| NONE)?.min(8000);
    let read = |part: &RgbaImage| -> windows::core::Result<Vec<Line>> {
        let bytes: Vec<u8> = part.pixels().flat_map(|dot| [dot[2], dot[1], dot[0], 255]).collect();
        let writer = DataWriter::new()?;
        writer.WriteBytes(&bytes)?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&writer.DetachBuffer()?, BitmapPixelFormat::Bgra8, part.width() as i32, part.height() as i32)?;
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
        let result = engine.RecognizeAsync(&bitmap)?.join()?;
        let line = |line: windows::Media::Ocr::OcrLine| {
            let mut area = Rect::NOTHING;
            for word in line.Words()? {
                let at = word.BoundingRect()?;
                area = area.union(Rect::from_min_size(pos2(at.X, at.Y), vec2(at.Width, at.Height)));
            }
            Ok(Line { words: line.Text()?.to_string(), area })
        };
        result.Lines()?.into_iter().map(line).collect()
    };
    lines(picture, most, read).map_err(|_| NONE.into())
}

// ------------------------------------------------------------ asking for a place

/// What somebody is asked for.
#[derive(Clone, Copy)]
enum Wants<'a> {
    Folder,
    New,
    /// One that's there: what it's called, and its ending.
    Old(&'a str, &'a str),
}

/// Windows' own dialog for that.
fn ask(wants: Wants, start: &Path) -> Option<PathBuf> {
    use windows::{
        Win32::{
            System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
            UI::Shell::{Common::COMDLG_FILTERSPEC, *},
        },
        core::{HSTRING, w},
    };
    let _com = Com::new();
    let ask = || -> windows::core::Result<PathBuf> {
        unsafe {
            let place = |path: &Path| SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(path.as_os_str()), None);
            let (folder, new) = (matches!(wants, Wants::Folder), matches!(wants, Wants::New));
            let dialog: IFileDialog = if !new {
                CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?.into()
            } else {
                CoCreateInstance::<_, IFileSaveDialog>(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?.into()
            };
            let how = dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR;
            dialog.SetOptions(if folder { how | FOS_PICKFOLDERS } else if new { how | FOS_OVERWRITEPROMPT } else { how | FOS_FILEMUSTEXIST })?;
            // Where that isn't there yet, the nearest that is.
            if let Some(near) = start.ancestors().skip(usize::from(new)).find(|near| near.is_dir()).and_then(|near| place(near).ok()) {
                dialog.SetFolder(&near)?;
            }
            if let Wants::Old(says, ending) = wants {
                let (name, all) = (HSTRING::from(says), HSTRING::from(format!("*.{ending}")));
                dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: windows::core::PCWSTR(name.as_ptr()), pszSpec: windows::core::PCWSTR(all.as_ptr()) }])?;
                dialog.SetTitle(&name)?;
            } else if new {
                let ending = start.extension().unwrap_or_default().to_string_lossy().into_owned();
                let (name, all) = (HSTRING::from(ending.to_uppercase()), HSTRING::from(format!("*.{ending}")));
                dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: windows::core::PCWSTR(name.as_ptr()), pszSpec: windows::core::PCWSTR(all.as_ptr()) }])?;
                dialog.SetFileName(&HSTRING::from(start.file_name().unwrap_or_default()))?;
                dialog.SetDefaultExtension(&HSTRING::from(ending))?;
                dialog.SetTitle(w!("Save the shot"))?;
            } else {
                dialog.SetTitle(w!("Where shots go"))?;
            }
            dialog.Show(None)?;
            let chosen = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = chosen.to_string().map(PathBuf::from).map_err(|_| windows::core::Error::empty());
            windows::Win32::System::Com::CoTaskMemFree(Some(chosen.0.cast()));
            path
        }
    };
    ask().ok()
}

fn when(at: &SYSTEMTIME) -> When {
    When { year: at.wYear.into(), month: at.wMonth.into(), day: at.wDay.into(), hour: at.wHour.into(), minute: at.wMinute.into(), second: at.wSecond.into() }
}

// ------------------------------------------------------------ all of it together

#[derive(Default)]
pub struct Pc {
    /// The thread that hears the keys, and its number for telling it to stop.
    hearing: Mutex<Option<(u32, JoinHandle<()>)>>,
}

impl Machine for Pc {
    fn grab(&self, pointer: bool, hide_secrets: bool) -> Result<Grab, String> {
        grab(pointer, hide_secrets)
    }

    fn copy_picture(&self, picture: &RgbaImage, quiet: bool) -> Result<(), String> {
        copy_picture(picture, quiet)
    }

    fn copy_words(&self, words: &str, quiet: bool) -> Result<(), String> {
        copy_words(words, quiet)
    }

    fn copy_link(&self, link: &str, picture: Option<&RgbaImage>, quiet: bool, since: &[u32]) -> Result<bool, String> {
        copy_link(link, picture, quiet, since)
    }

    fn copies(&self) -> u32 {
        unsafe { GetClipboardSequenceNumber() }
    }

    fn read(&self, picture: &RgbaImage) -> Result<Vec<String>, String> {
        read(picture)
    }

    fn pin(&self, picture: RgbaImage, at: (i32, i32), look: PinLook) {
        pins::add(picture, at, look);
    }

    fn unpin_all(&self) {
        pins::clear();
    }

    fn has_pins(&self) -> bool {
        pins::MANY.load(std::sync::atomic::Ordering::Relaxed) > 0
    }

    fn show(&self, file: &Path) {
        let path = file.to_string_lossy().replace('/', "\\");
        open("explorer.exe", Some(&format!("/select,\"{path}\"")));
    }

    fn open(&self, file: &Path) {
        open(&file.to_string_lossy().replace('/', "\\"), None);
    }

    fn browse(&self, url: &str) {
        if url.starts_with("https://") {
            open(url, None);
        }
    }

    fn send(&self, what: &Ask, sent: &dyn Fn(u32)) -> Result<Answer, String> {
        web::send(what, sent)
    }

    fn pick_file(&self, says: &str, ending: &str) -> Option<PathBuf> {
        ask(Wants::Old(says, ending), &std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join("Downloads")).unwrap_or_default())
    }

    fn lock(&self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        web::lock(bytes)
    }

    fn unlock(&self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        web::unlock(bytes)
    }

    fn ask_file(&self, usual: &Path) -> Option<PathBuf> {
        ask(Wants::New, usual)
    }

    fn ask_folder(&self, now: &Path) -> Option<PathBuf> {
        ask(Wants::Folder, now)
    }

    /// If it doesn't fit there, Windows asks before deleting it for good.
    fn bin(&self, file: &Path) -> Result<(), String> {
        if !file.is_absolute() || !file.is_file() {
            return Err("That file isn’t there".into());
        }
        let _com = Com::new();
        // Backslashes only, and two noughts at the end: it's a list.
        let from: Vec<u16> = file.as_os_str().encode_wide().map(|l| if l == u16::from(b'/') { u16::from(b'\\') } else { l }).chain([0, 0]).collect();
        let mut order: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
        order.wFunc = FO_DELETE;
        order.pFrom = from.as_ptr();
        order.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT | FOF_WANTNUKEWARNING) as u16;
        let answer = unsafe { SHFileOperationW(&mut order) };
        if answer == 0 && order.fAnyOperationsAborted == 0 { Ok(()) } else { Err("Windows wouldn’t move that".into()) }
    }

    fn pictures(&self) -> PathBuf {
        unsafe {
            let mut path = null_mut();
            let found = SHGetKnownFolderPath(&FOLDERID_Pictures, 0, null_mut(), &mut path) == 0;
            let folder = found.then(|| {
                let long = (0..).take_while(|at| *path.add(*at) != 0).count();
                PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(path, long)))
            });
            CoTaskMemFree(path.cast());
            folder.or_else(|| std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join("Pictures"))).unwrap_or_default()
        }
    }

    fn when(&self) -> When {
        let mut now = unsafe { std::mem::zeroed() };
        unsafe { GetLocalTime(&mut now) };
        when(&now)
    }

    fn local(&self, unix: u64) -> When {
        // Windows counts from 1601, in steps of a ten millionth of a second.
        let since = (unix + 11_644_473_600) * 10_000_000;
        let from = FILETIME { dwLowDateTime: since as u32, dwHighDateTime: (since >> 32) as u32 };
        unsafe {
            let (mut there, mut here) = (std::mem::zeroed(), std::mem::zeroed());
            FileTimeToSystemTime(&from, &mut there);
            SystemTimeToTzSpecificLocalTime(null(), &there, &mut here);
            when(&here)
        }
    }

    fn hear(&self, all: Vec<(Job, Combo)>, before_others: bool, tell: Arc<dyn Fn(Job) + Send + Sync>) -> Vec<(Job, Heard)> {
        keys::stop_asking();
        let mut hearing = self.hearing.lock().unwrap();
        if let Some((id, thread)) = hearing.take() {
            unsafe { PostThreadMessageW(id, WM_QUIT, 0, 0) };
            let _ = thread.join();
        }
        if all.is_empty() {
            return Vec::new();
        }
        let (send, answer) = mpsc::channel();
        let thread = std::thread::spawn(move || keys::listen(&all, before_others, &*tell, &send));
        let Ok((id, heard)) = answer.recv() else { return Vec::new() };
        *hearing = Some((id, thread));
        heard
    }

    fn next_key(&self) -> Option<Combo> {
        std::thread::spawn(keys::next).join().ok().flatten()
    }

    fn copy_file(&self, file: &Path, quiet: bool) -> Result<(), String> {
        copy_file(file, quiet)
    }

    fn edge(&self, around: Option<(Box2, [u8; 3])>) {
        edge::set(around);
    }

    fn film(&self, wanted: Wanted) -> Result<Box<dyn Rolling>, String> {
        film::start(wanted)
    }

    fn look_into(&self, file: &Path) -> Result<Box<dyn Source>, String> {
        if file.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("gif")) { Ok(Box::new(Gif::open(file)?)) } else { Ok(Box::new(film::back::Back::open(file)?)) }
    }

    fn sink(&self, file: &Path, reel: Reel, about: About, quality: u32) -> Result<Box<dyn Sink>, String> {
        match reel {
            Reel::Video => film::mp4_sink(file, (about.wide, about.high), about.rate, quality, about.sound).map(|(sink, _)| sink),
            Reel::Gif => Ok(Box::new(crate::gif::GifSink::new(file, about.wide, about.high, 100)?)),
        }
    }

    fn dots(&self, area: Box2, hide_secrets: bool) -> Result<RgbaImage, String> {
        scroll::dots(area, hide_secrets)
    }

    fn wheel(&self, at: (i32, i32), notches: i32) {
        scroll::wheel(at, notches);
    }

    fn starts_along(&self) -> bool {
        popup::platform::starts_with_windows()
    }

    fn start_along(&self, on: bool) -> Result<(), String> {
        popup::platform::set_starts_with_windows(on)
    }

    fn move_pointer(&self, x: i32, y: i32) {
        unsafe { SetCursorPos(x, y) };
    }

    fn pointer(&self) -> (i32, i32) {
        let mut at = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut at) };
        (at.x, at.y)
    }
}

/// Whether one of these is held down.
fn held(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(key.into()) < 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn there(number: u32) -> Option<Vec<u8>> {
        unsafe {
            while OpenClipboard(null_mut()) == 0 {
                std::thread::sleep(Duration::from_millis(5));
            }
            let memory = GetClipboardData(number);
            let bytes = (!memory.is_null()).then(|| {
                let bytes = std::slice::from_raw_parts(GlobalLock(memory).cast::<u8>(), GlobalSize(memory)).to_vec();
                GlobalUnlock(memory);
                bytes
            });
            CloseClipboard();
            bytes
        }
    }

    fn words() -> Option<String> {
        let bytes = there(13)?;
        let wide: Vec<u16> = bytes.chunks_exact(2).map(|two| u16::from_le_bytes([two[0], two[1]])).take_while(|one| *one != 0).collect();
        Some(String::from_utf16(&wide).unwrap())
    }

    /// `cargo test the_real_clipboard -- --ignored`
    #[test]
    #[ignore = "it takes over what's on the clipboard"]
    fn the_real_clipboard() {
        // All of it stays out of Clips.
        const LINK: &str = "https://i.example/lighthouse.webp";
        let picture = RgbaImage::from_fn(30, 20, |x, y| image::Rgba([x as u8 * 8, y as u8 * 12, 90, 255]));
        let same = || there(format("PNG")).is_some_and(|png| image::load_from_memory(&png).unwrap().to_rgba8() == picture);
        let count = || unsafe { GetClipboardSequenceNumber() };
        copy_picture(&picture, true).unwrap();
        let first = count();
        assert!(same() && words().is_none());
        // Somebody looks at it in another form, which Windows then makes.
        unsafe {
            while OpenClipboard(null_mut()) == 0 {}
            assert!(!GetClipboardData(2).is_null());
            CloseClipboard();
        }
        assert_eq!(copy_link(LINK, Some(&picture), true, &[first]), Ok(true));
        assert!(same() && words().as_deref() == Some(LINK) && there(8).is_some());
        // In the order in which they were put there.
        let order: Vec<u32> = unsafe {
            while OpenClipboard(null_mut()) == 0 {}
            let all = std::iter::successors(Some(EnumClipboardFormats(0)), |last| Some(EnumClipboardFormats(*last))).take_while(|one| *one != 0).collect();
            CloseClipboard();
            all
        };
        assert_eq!(order[..3], [format("PNG"), 8, 13]);
        // That one is too old by now, and so is any after somebody copied something.
        assert_eq!(copy_link("no", None, true, &[first]), Ok(false));
        let second = count();
        copy_words("something else", true).unwrap();
        assert_eq!(copy_link(LINK, Some(&picture), true, &[first, second]), Ok(false));
        assert!(words().as_deref() == Some("something else") && !same());
        // Only the link.
        assert_eq!(copy_link(LINK, None, true, &[count()]), Ok(true));
        assert!(words().as_deref() == Some(LINK) && !same() && there(format("ExcludeClipboardContentFromMonitorProcessing")).is_some());
    }
}
