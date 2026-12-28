//! Keys that work everywhere. Windows is asked for them first; only what another program already has is taken before that one gets it.
//! Print Screen is always taken that way: Windows says yes to it, and then gives it to its own Snipping Tool all the same.

use super::*;
use std::{
    cell::RefCell,
    sync::atomic::{AtomicU32, Ordering::SeqCst},
};

/// How it's held while a key goes down.
fn holding(key: u16) -> Combo {
    Combo { ctrl: held(VK_CONTROL), shift: held(VK_SHIFT), alt: held(VK_MENU), win: held(VK_LWIN) || held(VK_RWIN), key }
}

fn only_held(key: u16) -> bool {
    matches!(key, VK_CONTROL | VK_SHIFT | VK_MENU | VK_LWIN | VK_RWIN | VK_LCONTROL | VK_RCONTROL | VK_LSHIFT | VK_RSHIFT | VK_LMENU | VK_RMENU)
}

/// What the hook on this thread looks out for.
enum Wanted {
    Some(Listener),
    /// Any, once.
    Any(Option<Option<Combo>>),
}

thread_local! {
    static WANTED: RefCell<Wanted> = const { RefCell::new(Wanted::Any(None)) };
}

const PRESSED: u32 = WM_APP + 1;

/// Runs whenever a key is pressed anywhere, so it does next to nothing. It looks for a few keys and keeps none.
unsafe extern "system" fn hook(code: i32, what: WPARAM, about: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let (key, at) = unsafe { ((*(about as *const KBDLLHOOKSTRUCT)).vkCode as u16, (*(about as *const KBDLLHOOKSTRUCT)).time) };
        let down = matches!(what as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let ours = WANTED.with_borrow_mut(|wanted| match wanted {
            Wanted::Some(listener) => {
                if !down {
                    return listener.released(key);
                }
                let (job, ours) = listener.pressed(key, at, || holding(key));
                if let Some(job) = job {
                    unsafe { PostThreadMessageW(GetCurrentThreadId(), PRESSED, job, 0) };
                }
                ours
            }
            Wanted::Any(found) => {
                if only_held(key) || !down {
                    return false;
                }
                if found.is_none() {
                    *found = Some((key != VK_ESCAPE).then(|| holding(key)));
                    unsafe { PostThreadMessageW(GetCurrentThreadId(), PRESSED, 0, 0) };
                }
                true
            }
        });
        if ours {
            return 1;
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, what, about) }
}

/// Alt or Win was held, and nobody else saw the key that came with it. Let go now, it would open a menu in the window in front, or
/// Start. A key that means nothing in between keeps it from that.
fn cover_up() {
    const NOTHING: u16 = 0xE8;
    let press = |flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: NOTHING, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
    unsafe { SendInput(2, [press(0), press(KEYEVENTF_KEYUP)].as_ptr(), size_of::<INPUT>() as i32) };
}

fn hooked() -> HHOOK {
    unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), GetModuleHandleW(null()), 0) }
}

/// Runs until it's told to quit. How it went with each key goes to `answer` first.
pub fn listen(all: &[(Job, Combo)], before_others: bool, tell: &dyn Fn(Job), answer: &mpsc::Sender<(u32, Vec<(Job, Heard)>)>) {
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        // This makes the queue that the others write to.
        PeekMessageW(&mut message, null_mut(), WM_USER, WM_USER, PM_NOREMOVE);
        let mut heard = Vec::new();
        let mut others = Vec::new();
        for (at, (job, combo)) in all.iter().enumerate() {
            let with = [(combo.ctrl, MOD_CONTROL), (combo.shift, MOD_SHIFT), (combo.alt, MOD_ALT), (combo.win, MOD_WIN)].into_iter().filter(|(on, _)| *on).fold(MOD_NOREPEAT, |all, (_, key)| all | key);
            let ours = RegisterHotKey(null_mut(), at as i32 + 1, with, combo.key.into()) != 0;
            // Print Screen both ways: over a window of an administrator Windows only gives it to whoever asked. Where the hook gets it
            // first, nothing comes of the other.
            if !ours || before_others && combo.key == VK_SNAPSHOT {
                others.push((at, *combo));
            }
            heard.push((*job, if ours { Heard::Ours } else { Heard::Taken }));
        }
        let mut hook = null_mut();
        if before_others && !others.is_empty() {
            let theirs: Vec<usize> = others.iter().map(|(at, _)| *at).collect();
            WANTED.set(Wanted::Some(Listener::new(others)));
            hook = hooked();
            if !hook.is_null() {
                theirs.into_iter().for_each(|at| heard[at].1 = if all[at].1.key == VK_SNAPSHOT { Heard::Ours } else { Heard::Before });
            }
        }
        let _ = answer.send((GetCurrentThreadId(), heard));
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            let at = match message.message {
                WM_HOTKEY => message.wParam.wrapping_sub(1),
                PRESSED => {
                    if all.get(message.wParam).is_some_and(|(_, combo)| combo.alt || combo.win) {
                        cover_up();
                    }
                    message.wParam
                }
                _ => continue,
            };
            if let Some((job, _)) = all.get(at) {
                tell(*job);
            }
        }
        for at in 0..all.len() {
            UnregisterHotKey(null_mut(), at as i32 + 1);
        }
        if !hook.is_null() {
            UnhookWindowsHookEx(hook);
        }
    }
}

/// The thread that waits for the next key, if there's one.
static ASKING: AtomicU32 = AtomicU32::new(0);

/// Nobody wants to know the next key any more, so whoever is in front gets it.
pub fn stop_asking() {
    let id = ASKING.swap(0, SeqCst);
    if id != 0 {
        unsafe { PostThreadMessageW(id, WM_QUIT, 0, 0) };
    }
}

/// The next key anyone presses, which nobody else gets. None for Escape, or after a while.
pub fn next() -> Option<Combo> {
    const LONG: u32 = 10_000;
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        PeekMessageW(&mut message, null_mut(), WM_USER, WM_USER, PM_NOREMOVE);
        ASKING.store(GetCurrentThreadId(), SeqCst);
        WANTED.set(Wanted::Any(None));
        let hook = hooked();
        if hook.is_null() {
            return None;
        }
        let timer = SetTimer(null_mut(), 0, LONG, None);
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 && !matches!(message.message, PRESSED | WM_TIMER) {}
        KillTimer(null_mut(), timer);
        UnhookWindowsHookEx(hook);
        let _ = ASKING.compare_exchange(GetCurrentThreadId(), 0, SeqCst, SeqCst);
        WANTED.with_borrow(|wanted| if let Wanted::Any(found) = wanted { found.flatten() } else { None })
    }
}
