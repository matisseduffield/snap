//! Keys that work everywhere, and waiting for the next one that's pressed.

use super::*;
use std::{sync::atomic::{AtomicU32, Ordering::SeqCst}, time::Instant};
use x11rb::{
    connection::Connection,
    protocol::{
        Event,
        xproto::{ConnectionExt as _, GrabMode, GrabStatus, KeyButMask},
    },
};

/// Goes up each time, so that only the newest one waits.
static ASKING: AtomicU32 = AtomicU32::new(0);

pub fn stop_asking() {
    ASKING.fetch_add(1, SeqCst);
}

pub fn listen(all: &[(Job, Combo)], tell: Arc<dyn Fn(Job) + Send + Sync>) -> Vec<(Job, Heard)> {
    let jobs: Vec<Job> = all.iter().map(|(job, _)| *job).collect();
    let keys: Vec<(u32, u32)> = all.iter().map(|(_, combo)| {
        let held = [(combo.alt, 1), (combo.ctrl, 2), (combo.shift, 4), (combo.win, 8)];
        (held.into_iter().filter(|(on, _)| *on).map(|(_, one)| one).sum(), combo.key.into())
    }).collect();
    let pressed = jobs.clone();
    let taken = popup::platform::hear_keys(&keys, move |at| _ = pressed.get(at).map(|job| tell(*job)));
    jobs.into_iter().enumerate().map(|(at, job)| (job, if taken.contains(&at) { Heard::Taken } else { Heard::Ours })).collect()
}

/// The next key anyone presses, which nobody else gets. None for Escape, or after a while.
pub fn next() -> Option<Combo> {
    const LONG: Duration = Duration::from_secs(10);
    let own = ASKING.fetch_add(1, SeqCst) + 1;
    let x = X::new().ok()?;
    let (first, last) = (x.line.setup().min_keycode, x.line.setup().max_keycode);
    let map = x.line.get_keyboard_mapping(first, last - first + 1).ok()?.reply().ok()?;
    let many = usize::from(map.keysyms_per_keycode.max(1));
    let began = Instant::now();
    // The click that asked for it may hold the keyboard for a moment.
    while x.line.grab_keyboard(true, x.root, x11rb::CURRENT_TIME, GrabMode::ASYNC, GrabMode::ASYNC).ok()?.reply().ok()?.status != GrabStatus::SUCCESS {
        if began.elapsed() > Duration::from_secs(1) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    // The grab ends with the line to the screen.
    while began.elapsed() < LONG && ASKING.load(SeqCst) == own {
        let Ok(Some(event)) = x.line.poll_for_event() else {
            std::thread::sleep(Duration::from_millis(10));
            continue;
        };
        let Event::KeyPress(key) = event else { continue };
        let signs = map.keysyms.chunks(many).nth(usize::from(key.detail.saturating_sub(first))).unwrap_or_default();
        let Some(found) = signs.iter().take(2).find_map(|sign| numbered(*sign)) else { continue };
        if found == 0x1B {
            return None;
        }
        let holds = |mask: KeyButMask| u16::from(key.state) & u16::from(mask) != 0;
        return Some(Combo { ctrl: holds(KeyButMask::CONTROL), shift: holds(KeyButMask::SHIFT), alt: holds(KeyButMask::MOD1), win: holds(KeyButMask::MOD4), key: found });
    }
    None
}

/// The number Windows has for a key, by what X11 calls it. None for those that are held with another.
fn numbered(sign: u32) -> Option<u16> {
    (1..=0xFE).find(|key| popup::platform::plain(*key) == Some(sign) || (0x61..=0x7A).contains(&(sign + 0x20)) && popup::platform::plain(*key) == Some(sign + 0x20)).map(|key| key as u16)
}

#[cfg(test)]
mod tests {
    use super::numbered;

    #[test]
    fn keys_have_the_same_numbers_as_on_windows() {
        assert_eq!([0xFF61, 0x61, 0x41, 0x31, 0xFFBE, 0xFF1B].map(numbered), [Some(0x2C), Some(0x41), Some(0x41), Some(0x31), Some(0x70), Some(0x1B)]);
        // Shift alone is no key yet.
        assert_eq!(numbered(0xFFE1), None);
    }
}
