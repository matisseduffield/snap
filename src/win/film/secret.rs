//! Finds the windows that must not be seen, for every frame. The same as for a shot, only quicker and stricter:
//! names are remembered, windows that can be seen through hide nothing, and what can't be told counts as secret.

use super::*;
use crate::{
    film::hide::Found,
    machine::{SECRET, secret_parts},
};
use std::collections::HashMap;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;

/// Whether the program of each window is one of those. Kept for as long as the window's there.
type Names = HashMap<(isize, u32), bool>;

#[derive(Default)]
pub(super) struct Secrets { names: Names }

struct Looking<'a> { panes: Vec<Pane>, windows: Vec<(isize, Box2)>, before: &'a Names, names: Names, screens: &'a [Box2], front: HWND }

/// The program's name from Windows' list of them, for the few that can't be asked.
fn listed(id: u32) -> Option<String> {
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if all == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut one: PROCESSENTRY32W = std::mem::zeroed();
        one.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(all, &mut one) != 0;
        while more && one.th32ProcessID != id {
            more = Process32NextW(all, &mut one) != 0;
        }
        CloseHandle(all);
        more.then(|| Path::new(&text(&one.szExeFile)).file_stem().unwrap_or_default().to_string_lossy().into_owned())
    }
}

fn is_secret(window: HWND, id: u32) -> bool {
    let name = Some(app(window)).filter(|name| !name.is_empty()).or_else(|| listed(id)).filter(|name| !name.is_empty());
    name.is_none_or(|name| SECRET.contains(&name.to_lowercase().as_str()))
}

unsafe extern "system" fn one(window: HWND, looking: LPARAM) -> i32 {
    let looking = unsafe { &mut *(looking as *mut Looking) };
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
        let Some(area) = frame(window) else { return 1 };
        let key = (window as isize, whose);
        let secret = looking.before.get(&key).copied().unwrap_or_else(|| is_secret(window, whose));
        looking.names.insert(key, secret);
        if secret {
            looking.windows.push((window as isize, area));
            looking.panes.push(Pane { area, app: SECRET[0].into(), ..Default::default() });
            return 1;
        }
        // What's behind one that isn't solid can still be seen.
        let how = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
        let over_all = looking.screens.iter().any(|screen| area.meet(*screen) == *screen);
        let thin = how & (WS_EX_LAYERED | WS_EX_TRANSPARENT) != 0 || over_all && window != looking.front && how & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP) != 0;
        if !thin {
            looking.panes.push(Pane { area, ..Default::default() });
        }
    }
    1
}

impl Secrets {
    /// Those on the screens that `area` is on, by their place on the desktop. Nothing if Windows wouldn't say.
    pub fn find(&mut self, screens: &[Box2], area: Box2) -> Option<Found> {
        let mut looking = Looking { panes: Vec::new(), windows: Vec::new(), before: &self.names, names: Names::new(), screens, front: unsafe { GetForegroundWindow() } };
        let went = unsafe { EnumWindows(Some(one), &raw mut looking as LPARAM) } != 0;
        let Looking { panes, mut windows, names, .. } = looking;
        self.names = names;
        let near: Vec<&Box2> = screens.iter().filter(|screen| !screen.meet(area).is_empty()).collect();
        windows.retain(|(_, window)| near.iter().any(|screen| !screen.meet(*window).is_empty()));
        went.then(|| Found { parts: secret_parts(&panes), windows })
    }
}
