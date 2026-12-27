//! Keys that work everywhere. Windows is asked for them first; only what another program already has is taken before that one gets it.
//! Print Screen is always taken that way: Windows says yes to it, and then gives it to its own Snipping Tool all the same.

use super::*;
use std::cell::RefCell;

/// How it's held while a key goes down.
fn holding(key: u16) -> Combo {
    Combo { ctrl: held(VK_CONTROL), shift: held(VK_SHIFT), alt: held(VK_MENU), win: held(VK_LWIN) || held(VK_RWIN), key }
}

fn only_held(key: u16) -> bool {
    matches!(key, VK_CONTROL | VK_SHIFT | VK_MENU | VK_LWIN | VK_RWIN | VK_LCONTROL | VK_RCONTROL | VK_LSHIFT | VK_RSHIFT | VK_LMENU | VK_RMENU)
}

/// What the hook on this thread looks out for.
enum Wanted {
    /// These, by their place in the list. The second is the key that's down, so that it only counts once.
    Some(Vec<(usize, Combo)>, Option<u16>),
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
        let key = unsafe { (*(about as *const KBDLLHOOKSTRUCT)).vkCode } as u16;
        let down = matches!(what as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let ours = WANTED.with_borrow_mut(|wanted| match wanted {
            Wanted::Some(all, pressed) => {
                if !down {
                    // Its end belongs to whoever got its beginning.
                    return *pressed == Some(key) && pressed.take().is_some();
                }
                let Some((at, _)) = all.iter().find(|(_, combo)| combo.key == key && *combo == holding(key)) else { return false };
                if pressed.replace(key) != Some(key) {
                    unsafe { PostThreadMessageW(GetCurrentThreadId(), PRESSED, *at, 0) };
                }
                true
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
            if !(before_others && combo.key == VK_SNAPSHOT) && RegisterHotKey(null_mut(), at as i32 + 1, with, combo.key.into()) != 0 {
                heard.push((*job, Heard::Ours));
            } else {
                others.push((at, *combo));
                heard.push((*job, Heard::Taken));
            }
        }
        let mut hook = null_mut();
        if before_others && !others.is_empty() {
            let theirs: Vec<usize> = others.iter().map(|(at, _)| *at).collect();
            WANTED.set(Wanted::Some(others, None));
            hook = hooked();
            if !hook.is_null() {
                theirs.into_iter().for_each(|at| heard[at].1 = if all[at].1.key == VK_SNAPSHOT { Heard::Ours } else { Heard::Before });
            }
        }
        let _ = answer.send((GetCurrentThreadId(), heard));
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            let at = match message.message {
                WM_HOTKEY => message.wParam.wrapping_sub(1),
                PRESSED => message.wParam,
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

/// The next key anyone presses, which nobody else gets. None for Escape, or after a while.
pub fn next() -> Option<Combo> {
    const LONG: u32 = 10_000;
    unsafe {
        WANTED.set(Wanted::Any(None));
        let hook = hooked();
        if hook.is_null() {
            return None;
        }
        let timer = SetTimer(null_mut(), 0, LONG, None);
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 && !matches!(message.message, PRESSED | WM_TIMER) {}
        KillTimer(null_mut(), timer);
        UnhookWindowsHookEx(hook);
        WANTED.with_borrow(|wanted| if let Wanted::Any(found) = wanted { found.flatten() } else { None })
    }
}
