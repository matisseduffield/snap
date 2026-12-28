//! What a scrolling shot needs of the screen.

use super::*;

/// The picture of a part of the desktop, without the pointer.
pub(super) fn dots(area: Box2, hide_secrets: bool) -> Result<RgbaImage, String> {
    let secrets = || if hide_secrets { secrets(&screens()) } else { Vec::new() };
    // Before and after, as one may open or move right then.
    let mut hidden = secrets();
    let mut dots = super::dots(area, false).ok_or("The screen can’t be read right now")?;
    dots.chunks_exact_mut(4).for_each(|dot| (dot[0], dot[2], dot[3]) = (dot[2], dot[0], 255));
    hidden.extend(secrets());
    let mut picture = RgbaImage::from_raw(area.wide() as u32, area.high() as u32, dots).ok_or("The screen can’t be read right now")?;
    hide(&mut picture, area, &hidden);
    Ok(picture)
}

/// Turns the wheel over that dot, one notch at a time as some programs count turns and not how far each went. Down is more than 0.
/// Nothing is clicked. A program that runs as administrator doesn't get it, unless Snap does too.
pub(super) fn wheel(at: (i32, i32), notches: i32) {
    if notches == 0 {
        return;
    }
    let turn = if notches > 0 { -(WHEEL_DELTA as i32) } else { WHEEL_DELTA as i32 };
    unsafe {
        let mut now = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut now) == 0 || (now.x, now.y) != at {
            SetCursorPos(at.0, at.1);
        }
        // Windows can be set to give the wheel to the window that has the keyboard. Then the one at that place is told by hand.
        let mut goes = MOUSEWHEEL_ROUTING_MOUSE_POS;
        SystemParametersInfoW(SPI_GETMOUSEWHEELROUTING, 0, (&raw mut goes).cast(), 0);
        if goes != MOUSEWHEEL_ROUTING_MOUSE_POS {
            let window = WindowFromPoint(POINT { x: at.0, y: at.1 });
            for _ in 0..notches.unsigned_abs() {
                PostMessageW(window, WM_MOUSEWHEEL, ((turn as u32) << 16) as usize, ((at.1 as u32) << 16 | at.0 as u32 & 0xffff) as LPARAM);
            }
            return;
        }
        let one = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { mouseData: turn as u32, dwFlags: MOUSEEVENTF_WHEEL, ..std::mem::zeroed() } } };
        let all = vec![one; notches.unsigned_abs() as usize];
        SendInput(all.len() as u32, all.as_ptr(), size_of::<INPUT>() as i32);
    }
}
