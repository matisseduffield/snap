//! The line around what's being recorded: four thin windows, so that nothing lies over the part itself. Clicks go through them, and no
//! picture or recording has them on it.

use super::*;
use std::sync::OnceLock;

const SET: u32 = WM_APP + 1;
/// How wide the line is, how round its corners, and how far it stays away from the area.
const LINE: f32 = 3.0;
const ROUND: f32 = 8.0;
const AWAY: i32 = 1;

type Around = Option<(Box2, [u8; 3])>;
static WANTED: Mutex<Around> = Mutex::new(None);
static THREAD: OnceLock<u32> = OnceLock::new();

pub(super) fn set(around: Around) {
    *WANTED.lock().unwrap_or_else(|broken| broken.into_inner()) = around;
    if around.is_none() && THREAD.get().is_none() {
        return;
    }
    let id = *THREAD.get_or_init(|| {
        let (send, id) = mpsc::channel();
        std::thread::spawn(move || live(&send));
        id.recv().unwrap_or(0)
    });
    unsafe { PostThreadMessageW(id, SET, 0, 0) };
}

fn live(tell: &mpsc::Sender<u32>) {
    unsafe {
        let class = wide("SnapEdge");
        let about = WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: GetModuleHandleW(null()), lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&about);
        let mut message: MSG = std::mem::zeroed();
        PeekMessageW(&mut message, null_mut(), WM_USER, WM_USER, PM_NOREMOVE);
        let _ = tell.send(GetCurrentThreadId());
        let mut sides: Vec<HWND> = Vec::new();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            if !message.hwnd.is_null() || message.message != SET {
                DispatchMessageW(&message);
                continue;
            }
            let Some((area, colour)) = *WANTED.lock().unwrap_or_else(|broken| broken.into_inner()) else {
                sides.drain(..).for_each(|side| _ = DestroyWindow(side));
                continue;
            };
            if sides.is_empty() {
                let how = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
                sides.extend((0..4).map(|_| CreateWindowExW(how, class.as_ptr(), null(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), about.hInstance, null())).filter(|side| !side.is_null()));
                sides.iter().for_each(|side| _ = SetWindowDisplayAffinity(*side, WDA_EXCLUDEFROMCAPTURE));
            }
            let whole = around(area);
            for (side, part) in sides.iter().zip(parts(whole)) {
                paint(*side, whole, part, colour);
                ShowWindow(*side, SW_SHOWNOACTIVATE);
            }
        }
    }
}

/// Outside of the area, but never off the screen: around a whole screen it lies on its edge.
fn around(area: Box2) -> Box2 {
    let far = LINE as i32 + AWAY;
    let wanted = Box2::new(area.left - far, area.top - far, area.right + far, area.bottom + far);
    let all = screens();
    let first = all.first().copied().unwrap_or(wanted);
    let whole = all.iter().fold(first, |a, b| Box2::new(a.left.min(b.left), a.top.min(b.top), a.right.max(b.right), a.bottom.max(b.bottom)));
    wanted.meet(whole)
}

/// Its four sides. The upper and the lower have the corners.
fn parts(whole: Box2) -> [Box2; 4] {
    let high = (ROUND as i32 + 1).min(whole.high() / 2).max(1);
    let wide = (LINE as i32).min(whole.wide() / 2).max(1);
    let (upper, lower) = (whole.top + high, whole.bottom - high);
    [
        Box2::new(whole.left, whole.top, whole.right, upper),
        Box2::new(whole.left, lower, whole.right, whole.bottom),
        Box2::new(whole.left, upper, whole.left + wide, lower.max(upper + 1)),
        Box2::new(whole.right - wide, upper, whole.right, lower.max(upper + 1)),
    ]
}

/// How much of this dot the line covers, from 0 to 1.
fn covers(whole: Box2, x: i32, y: i32) -> f32 {
    let (wide, high) = (whole.wide() as f32 / 2.0, whole.high() as f32 / 2.0);
    let (x, y) = ((x - whole.left) as f32 + 0.5 - wide, (y - whole.top) as f32 + 0.5 - high);
    let (x, y) = (x.abs() - wide + ROUND, y.abs() - high + ROUND);
    let beyond = x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - ROUND;
    (0.5 - beyond).clamp(0.0, 1.0) * (0.5 + beyond + LINE).clamp(0.0, 1.0)
}

unsafe fn paint(window: HWND, whole: Box2, part: Box2, [r, g, b]: [u8; 3]) {
    let size = SIZE { cx: part.wide(), cy: part.high() };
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
                let there = covers(whole, part.left + i as i32 % size.cx, part.top + i as i32 / size.cx);
                *to = [b, g, r, 255].map(|c| (f32::from(c) * there).round() as u8);
            }
            let before = SelectObject(memory, bitmap);
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            UpdateLayeredWindow(window, screen, &POINT { x: part.left, y: part.top }, &size, memory, &POINT { x: 0, y: 0 }, 0, &blend, ULW_ALPHA);
            SelectObject(memory, before);
        }
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(null_mut(), screen);
    }
}
