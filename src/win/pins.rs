//! Shots that stay on top of everything, each in a small window of its own. They're moved, made bigger and put away the way ShareX's are.

use super::*;
use std::{cell::RefCell, collections::HashMap, sync::OnceLock};
use windows_sys::Win32::System::SystemInformation::GetTickCount64;

const ADD: u32 = WM_APP + 1;
const CLEAR: u32 = WM_APP + 2;
/// How wide the edge is, and how far its shadow goes.
const EDGE: i32 = 2;
const SHADOW: i32 = 14;
const SMALL: f32 = 110.0;
const BLUE: [u8; 3] = [0x3F, 0x82, 0xEE];

/// How long one takes to come and to go, in milliseconds.
const FADE: u64 = 140;
const FADING: usize = 1;

struct Pin {
    picture: RgbaImage,
    look: PinLook,
    scale: f32,
    solid: u32,
    small: bool,
    /// What the wheel turned that isn't a whole notch yet: a touchpad sends many small bits.
    turned: i32,
    /// When it began to come, or to go.
    since: u64,
    goes: bool,
}

impl Pin {
    /// How many whole notches the wheel has turned with this bit.
    fn turn(&mut self, bit: i32) -> i32 {
        let whole;
        (whole, self.turned) = gathered(self.turned, bit);
        whole
    }

    /// How much of it is there, from 0 to 1.
    fn there(&self) -> f32 {
        let gone = if self.look.still { 1.0 } else { (unsafe { GetTickCount64() }.saturating_sub(self.since) as f32 / FADE as f32).min(1.0) };
        let gone = 1.0 - (1.0 - gone).powi(3);
        if self.goes { 1.0 - gone } else { gone }
    }

    fn blend(&self) -> BLENDFUNCTION {
        BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: (self.solid as f32 * 2.55 * self.there()).round() as u8, AlphaFormat: AC_SRC_ALPHA as u8 }
    }
}

/// The whole notches in what was kept and this bit more, and what's left. Turning back starts again.
fn gathered(kept: i32, bit: i32) -> (i32, i32) {
    let sum = bit + if kept.signum() == -bit.signum() { 0 } else { kept };
    (sum / 120, sum % 120)
}

type New = (RgbaImage, (i32, i32), PinLook);
static NEW: Mutex<Vec<New>> = Mutex::new(Vec::new());
/// The thread that all of them live on, once there was one.
static THREAD: OnceLock<u32> = OnceLock::new();

thread_local! {
    static PINS: RefCell<HashMap<isize, Pin>> = RefCell::default();
}

/// How many there are, for the other threads.
pub static MANY: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn count(pins: &HashMap<isize, Pin>) {
    MANY.store(pins.len(), std::sync::atomic::Ordering::Relaxed);
}

pub fn add(picture: RgbaImage, at: (i32, i32), look: PinLook) {
    if picture.width() == 0 || picture.height() == 0 {
        return;
    }
    NEW.lock().unwrap().push((picture, at, look));
    let id = *THREAD.get_or_init(|| {
        let (send, id) = mpsc::channel();
        std::thread::spawn(move || live(&send));
        id.recv().unwrap_or(0)
    });
    unsafe { PostThreadMessageW(id, ADD, 0, 0) };
}

pub fn clear() {
    if let Some(id) = THREAD.get() {
        unsafe { PostThreadMessageW(*id, CLEAR, 0, 0) };
    }
}

fn live(tell: &mpsc::Sender<u32>) {
    unsafe {
        let class = wide("SnapPin");
        let about = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(heard), hInstance: GetModuleHandleW(null()), hCursor: LoadCursorW(null_mut(), IDC_SIZEALL), lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&about);
        let mut message: MSG = std::mem::zeroed();
        PeekMessageW(&mut message, null_mut(), WM_USER, WM_USER, PM_NOREMOVE);
        let _ = tell.send(GetCurrentThreadId());
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            match message.message {
                ADD if message.hwnd.is_null() => {
                    let new = std::mem::take(&mut *NEW.lock().unwrap());
                    for (picture, at, look) in new {
                        show(picture, at, look, &class);
                    }
                }
                CLEAR if message.hwnd.is_null() => {
                    let all: Vec<isize> = PINS.with_borrow(|pins| pins.keys().copied().collect());
                    for window in all {
                        go(window as HWND);
                    }
                }
                _ => _ = DispatchMessageW(&message),
            }
        }
    }
}

fn show(picture: RgbaImage, at: (i32, i32), look: PinLook, class: &[u16]) {
    unsafe {
        let window = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW, class.as_ptr(), null(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), GetModuleHandleW(null()), null());
        if window.is_null() {
            return;
        }
        let room = if look.shadow { SHADOW } else { 0 } + if look.edge { EDGE } else { 0 };
        // Right on top of where it was shot, as long as that's on a screen.
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(MonitorFromPoint(POINT { x: at.0, y: at.1 }, MONITOR_DEFAULTTONEAREST), &mut info);
        let place = |at: i32, size: u32, from: i32, to: i32| at.min(to - size as i32).max(from);
        let x = place(at.0, picture.width(), info.rcMonitor.left, info.rcMonitor.right) - room;
        let y = place(at.1, picture.height(), info.rcMonitor.top, info.rcMonitor.bottom) - room;
        let pin = Pin { picture, look, scale: 1.0, solid: look.solid.clamp(10, 100), small: false, turned: 0, since: GetTickCount64(), goes: false };
        paint(window, &pin, Some((x, y)));
        PINS.with_borrow_mut(|pins| {
            pins.insert(window as isize, pin);
            count(pins);
        });
        ShowWindow(window, SW_SHOWNOACTIVATE);
        SetTimer(window, FADING, 10, None);
    }
}

/// Fades away, and is gone after that.
fn go(window: HWND) {
    PINS.with_borrow_mut(|pins| {
        if let Some(pin) = pins.get_mut(&(window as isize)).filter(|pin| !pin.goes) {
            (pin.since, pin.goes) = (unsafe { GetTickCount64() }, true);
        }
    });
    unsafe { SetTimer(window, FADING, 10, None) };
}

/// The next step of coming or going. Only how solid it is changes, so nothing is drawn again.
fn fade(window: HWND) {
    let over = PINS.with_borrow(|pins| {
        let pin = pins.get(&(window as isize))?;
        if unsafe { UpdateLayeredWindow(window, null_mut(), null(), null(), null_mut(), null(), 0, &pin.blend(), ULW_ALPHA) } == 0 {
            paint(window, pin, None);
        }
        Some((pin.look.still || unsafe { GetTickCount64() }.saturating_sub(pin.since) >= FADE).then_some(pin.goes))
    });
    unsafe {
        match over {
            Some(None) => {}
            Some(Some(true)) => _ = DestroyWindow(window),
            _ => _ = KillTimer(window, FADING),
        }
    }
}

/// How far from the edge of the picture this dot is, for the shadow. Nought inside.
fn beyond(at: i32, size: i32) -> f32 {
    (-at).max(at - size + 1).max(0) as f32
}

/// Draws it anew, in the middle of where it was unless it has a new place.
fn paint(window: HWND, pin: &Pin, at: Option<(i32, i32)>) {
    let (wide, high) = pin.picture.dimensions();
    let scale = if pin.small { (SMALL / wide.max(high) as f32).min(1.0) } else { pin.scale };
    let less = |many: u32| ((many as f32 * scale).round() as u32).max(8);
    let scaled;
    let picture = if scale == 1.0 {
        &pin.picture
    } else {
        scaled = image::imageops::resize(&pin.picture, less(wide), less(high), image::imageops::FilterType::Triangle);
        &scaled
    };
    let edge = if pin.look.edge { EDGE } else { 0 };
    let room = edge + if pin.look.shadow { SHADOW } else { 0 };
    let (inner, size) = ((picture.width() as i32, picture.height() as i32), SIZE { cx: picture.width() as i32 + 2 * room, cy: picture.height() as i32 + 2 * room });
    unsafe {
        let screen = GetDC(null_mut());
        let memory = CreateCompatibleDC(screen);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size.cx, biHeight: -size.cy, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !bitmap.is_null() && !bits.is_null() {
            let dots = std::slice::from_raw_parts_mut(bits.cast::<[u8; 4]>(), size.cx as usize * size.cy as usize);
            for (i, to) in dots.iter_mut().enumerate() {
                let (x, y) = (i as i32 % size.cx - room, i as i32 / size.cx - room);
                *to = if x >= 0 && y >= 0 && x < inner.0 && y < inner.1 {
                    let [r, g, b, a] = picture.get_pixel(x as u32, y as u32).0;
                    let dim = |c: u8| (u16::from(c) * u16::from(a) / 255) as u8;
                    [dim(b), dim(g), dim(r), a]
                } else if x >= -edge && y >= -edge && x < inner.0 + edge && y < inner.1 + edge {
                    [BLUE[2], BLUE[1], BLUE[0], 255]
                } else {
                    let far = beyond(x + edge, inner.0 + 2 * edge).hypot(beyond(y + edge, inner.1 + 2 * edge)) / SHADOW as f32;
                    [0, 0, 0, (86.0 * (1.0 - far).max(0.0).powi(2)) as u8]
                };
            }
            let before = SelectObject(memory, bitmap);
            let mut now: RECT = std::mem::zeroed();
            GetWindowRect(window, &mut now);
            let (x, y) = at.unwrap_or(((now.left + now.right - size.cx) / 2, (now.top + now.bottom - size.cy) / 2));
            UpdateLayeredWindow(window, screen, &POINT { x, y }, &size, memory, &POINT { x: 0, y: 0 }, 0, &pin.blend(), ULW_ALPHA);
            SelectObject(memory, before);
        }
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(null_mut(), screen);
    }
}

unsafe extern "system" fn heard(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let change = |change: &dyn Fn(&mut Pin)| {
        PINS.with_borrow_mut(|pins| {
            if let Some(pin) = pins.get_mut(&(window as isize)) {
                change(pin);
                paint(window, pin, None);
            }
        });
    };
    unsafe {
        match message {
            WM_LBUTTONDOWN => {
                // Windows moves it as if it was held by its title.
                SetFocus(window);
                ReleaseCapture();
                SendMessageW(window, WM_NCLBUTTONDOWN, HTCAPTION as WPARAM, 0);
            }
            WM_LBUTTONDBLCLK | WM_NCLBUTTONDBLCLK => change(&|pin| pin.small = !pin.small),
            WM_MBUTTONUP => change(&|pin| (pin.scale, pin.small, pin.solid) = (1.0, false, pin.look.solid.clamp(10, 100))),
            WM_MOUSEWHEEL => {
                let bit = i32::from((w >> 16) as i16);
                let notches = PINS.with_borrow_mut(|pins| pins.get_mut(&(window as isize)).map_or(0, |pin| pin.turn(bit)));
                if notches == 0 {
                    return 0;
                }
                let more = notches > 0;
                let step = pins_step(window);
                if w & 8 != 0 {
                    change(&|pin| pin.solid = if more { (pin.solid + 10).min(100) } else { pin.solid.saturating_sub(10).max(10) });
                } else {
                    change(&|pin| (pin.small, pin.scale) = (false, (pin.scale + if more { step } else { -step }).clamp(0.1, most_zoom(pin.picture.dimensions()))));
                }
            }
            WM_TIMER if w == FADING => fade(window),
            // One that came while this was being dragged wasn't heard.
            WM_EXITSIZEMOVE => _ = PostThreadMessageW(GetCurrentThreadId(), ADD, 0, 0),
            // Its screen may be gone, and then nobody could reach it any more.
            WM_DISPLAYCHANGE if MonitorFromWindow(window, MONITOR_DEFAULTTONULL).is_null() => {
                let mut info: MONITORINFO = std::mem::zeroed();
                info.cbSize = size_of::<MONITORINFO>() as u32;
                GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut info);
                SetWindowPos(window, null_mut(), info.rcWork.left, info.rcWork.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
            WM_RBUTTONUP => go(window),
            WM_KEYDOWN if w == usize::from(VK_ESCAPE) => go(window),
            WM_KEYDOWN if w == usize::from(b'C') && held(VK_CONTROL) => {
                let picture = PINS.with_borrow(|pins| pins.get(&(window as isize)).map(|pin| (pin.picture.clone(), pin.look.quiet)));
                if let Some((picture, quiet)) = picture {
                    std::thread::spawn(move || copy_picture(&picture, quiet));
                }
            }
            WM_DESTROY => PINS.with_borrow_mut(|pins| {
                pins.remove(&(window as isize));
                count(pins);
            }),
            _ => return DefWindowProcW(window, message, w, l),
        }
    }
    0
}

fn pins_step(window: HWND) -> f32 {
    PINS.with_borrow(|pins| pins.get(&(window as isize)).map_or(0.1, |pin| pin.look.step as f32 / 100.0))
}

#[cfg(test)]
mod tests {
    use super::gathered;

    #[test]
    fn a_touchpad_turns_a_pin_no_faster_than_a_mouse() {
        let through = |bits: &[i32]| bits.iter().fold((0, 0), |(all, kept), bit| {
            let (whole, kept) = gathered(kept, *bit);
            (all + whole, kept)
        });
        assert_eq!(through(&[120]), (1, 0));
        assert_eq!(through(&[-240]), (-2, 0));
        assert_eq!(through(&[7; 40]), (2, 40));
        // Turning back starts again.
        assert_eq!(through(&[100, -30, -90]), (-1, 0));
    }
}
