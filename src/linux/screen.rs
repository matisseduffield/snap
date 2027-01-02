//! What's on the screens: its dots, the windows on it and the pointer.

use super::*;
use std::{collections::HashMap, process::Command};
use x11rb::{
    connection::{Connection, RequestConnection},
    protocol::{
        randr::ConnectionExt as _,
        shm::{self, ConnectionExt as _},
        xfixes::ConnectionExt as _,
        xproto::{AtomEnum, ConnectionExt as _, ImageFormat, KeyButMask, MapState},
        xtest::ConnectionExt as _,
    },
    rust_connection::RustConnection,
};

/// A line to the screen. Each thread that needs one for longer has its own.
pub struct X {
    pub line: RustConnection,
    pub root: u32,
    names: Mutex<HashMap<&'static str, u32>>,
    shared: Mutex<Option<Shared>>,
}

/// Memory that the screen writes into by itself, which is many times quicker than sending it.
struct Shared { id: u32, at: *mut u8, size: usize }

unsafe impl Send for Shared {}

impl Drop for Shared {
    fn drop(&mut self) {
        unsafe { libc::shmdt(self.at.cast()) };
    }
}

/// A window and what's known about it.
#[derive(Clone, Debug)]
pub struct Seen { pub id: u32, pub area: Box2, pub app: String, pub own: bool, pub desktop: bool, pub clear: bool }

const NONE: &str = "There’s no screen";

impl X {
    pub fn new() -> Result<Self, String> {
        let (line, screen) = x11rb::connect(None).map_err(|_| NONE)?;
        let root = line.setup().roots[screen].root;
        let _ = line.xfixes_query_version(5, 0).map(|asked| asked.reply());
        Ok(Self { line, root, names: Mutex::default(), shared: Mutex::default() })
    }

    pub fn atom(&self, name: &'static str) -> u32 {
        let mut names = self.names.lock().unwrap_or_else(|broken| broken.into_inner());
        *names.entry(name).or_insert_with(|| self.line.intern_atom(false, name.as_bytes()).ok().and_then(|asked| asked.reply().ok()).map_or(0, |it| it.atom))
    }

    pub fn numbers(&self, window: u32, name: &'static str) -> Vec<u32> {
        let asked = self.line.get_property(false, window, self.atom(name), AtomEnum::ANY, 0, 4096).ok().and_then(|asked| asked.reply().ok());
        asked.and_then(|found| found.value32().map(Iterator::collect)).unwrap_or_default()
    }

    fn words(&self, window: u32, name: u32) -> Vec<u8> {
        self.line.get_property(false, window, name, AtomEnum::ANY, 0, 1024).ok().and_then(|asked| asked.reply().ok()).map(|found| found.value).unwrap_or_default()
    }

    /// The main one is the first.
    pub fn screens(&self) -> Vec<Box2> {
        let Some(found) = self.line.randr_get_monitors(self.root, true).ok().and_then(|asked| asked.reply().ok()) else { return Vec::new() };
        let mut all: Vec<_> = found.monitors.iter().map(|m| (!m.primary, Box2::new(m.x.into(), m.y.into(), i32::from(m.x) + i32::from(m.width), i32::from(m.y) + i32::from(m.height)))).collect();
        all.sort_by_key(|(second, area)| (*second, area.left, area.top));
        all.into_iter().map(|(_, area)| area).collect()
    }

    pub fn pointer(&self) -> Option<((i32, i32), KeyButMask)> {
        let at = self.line.query_pointer(self.root).ok()?.reply().ok()?;
        Some(((at.root_x.into(), at.root_y.into()), at.mask))
    }

    pub fn front(&self) -> Option<u32> {
        self.numbers(self.root, "_NET_ACTIVE_WINDOW").first().copied().filter(|id| *id != 0)
    }

    /// All windows that can be seen, the one on top first.
    pub fn windows(&self) -> Option<Vec<Seen>> {
        let mut all = self.numbers(self.root, "_NET_CLIENT_LIST_STACKING");
        if all.is_empty() {
            all = self.line.query_tree(self.root).ok()?.reply().ok()?.children;
        }
        let here = self.numbers(self.root, "_NET_CURRENT_DESKTOP").first().copied();
        Some(all.into_iter().rev().filter_map(|id| self.seen(id, here)).collect())
    }

    fn seen(&self, id: u32, here: Option<u32>) -> Option<Seen> {
        let how = self.line.get_window_attributes(id).ok()?.reply().ok()?;
        let state = self.numbers(id, "_NET_WM_STATE");
        let desk = self.numbers(id, "_NET_WM_DESKTOP").first().copied();
        if how.map_state != MapState::VIEWABLE || state.contains(&self.atom("_NET_WM_STATE_HIDDEN")) || is_away(desk, here) {
            return None;
        }
        let kinds = self.numbers(id, "_NET_WM_WINDOW_TYPE");
        // What's drawn beside a button or the pointer isn't what anyone points at.
        if ["TOOLTIP", "DND", "NOTIFICATION"].into_iter().zip(["_NET_WM_WINDOW_TYPE_TOOLTIP", "_NET_WM_WINDOW_TYPE_DND", "_NET_WM_WINDOW_TYPE_NOTIFICATION"]).any(|(_, name)| kinds.contains(&self.atom(name))) {
            return None;
        }
        let area = self.frame(id).filter(|area| area.wide() > 4 && area.high() > 4)?;
        let class = self.words(id, AtomEnum::WM_CLASS.into());
        let app = class.split(|c| *c == 0).filter(|part| !part.is_empty()).nth(1).or_else(|| class.split(|c| *c == 0).next()).map(|part| String::from_utf8_lossy(part).into_owned()).unwrap_or_default();
        let app = if app.is_empty() { self.program(id) } else { app };
        // Such as `org.gnome.Nautilus`, or `xfce4-terminal`.
        let app = app.rsplit('.').next().unwrap_or_default().to_owned();
        let mut letters = app.chars();
        let app = letters.next().map(|first| first.to_uppercase().collect::<String>() + letters.as_str()).unwrap_or_default();
        let own = self.numbers(id, "_NET_WM_PID").first() == Some(&std::process::id()) && self.program(id) == self.own_program();
        let solid = self.numbers(id, "_NET_WM_WINDOW_OPACITY").first().is_none_or(|solid| *solid >= u32::MAX / 100 * 99);
        let deep = self.line.get_geometry(id).ok()?.reply().ok()?.depth == 32;
        Some(Seen { id, area, app, own, desktop: kinds.contains(&self.atom("_NET_WM_WINDOW_TYPE_DESKTOP")), clear: deep || !solid })
    }

    fn own_program(&self) -> String {
        std::fs::read_to_string("/proc/self/comm").unwrap_or_default().trim().to_owned()
    }

    fn program(&self, id: u32) -> String {
        self.numbers(id, "_NET_WM_PID").first().and_then(|own| std::fs::read_to_string(format!("/proc/{own}/comm")).ok()).unwrap_or_default().trim().to_owned()
    }

    /// Where a window is, with its title and without the shadow that some draw themselves.
    fn frame(&self, id: u32) -> Option<Box2> {
        let size = self.line.get_geometry(id).ok()?.reply().ok()?;
        let at = self.line.translate_coordinates(id, self.root, 0, 0).ok()?.reply().ok()?;
        let (x, y, w, h) = (i32::from(at.dst_x), i32::from(at.dst_y), i32::from(size.width), i32::from(size.height));
        let edges = |name| <[u32; 4]>::try_from(self.numbers(id, name)).unwrap_or_default().map(|n| n.min(400) as i32);
        let ([l, r, t, b], [sl, sr, st, sb]) = (edges("_NET_FRAME_EXTENTS"), edges("_GTK_FRAME_EXTENTS"));
        Some(Box2::new(x - l + sl, y - t + st, x + w + r - sr, y + h + b - sb))
    }

    pub fn title(&self, id: u32) -> String {
        String::from_utf8_lossy(&self.words(id, self.atom("_NET_WM_NAME"))).into_owned()
    }

    fn share(&self, size: usize) -> Option<Shared> {
        self.line.extension_information(shm::X11_EXTENSION_NAME).ok()??;
        unsafe {
            let key = libc::shmget(libc::IPC_PRIVATE, size, libc::IPC_CREAT | 0o600);
            if key < 0 {
                return None;
            }
            let at = libc::shmat(key, std::ptr::null(), 0);
            let id = self.line.generate_id().ok()?;
            let went = at as isize != -1 && self.line.shm_attach(id, key as u32, false).is_ok_and(|asked| asked.check().is_ok());
            // It goes as soon as both have let go of it.
            libc::shmctl(key, libc::IPC_RMID, std::ptr::null_mut());
            went.then_some(Shared { id, at: at.cast(), size })
        }
    }

    /// Blue, green, red and one more for each dot of this part, which has to be on the desktop.
    pub fn dots(&self, at: Box2, into: &mut Vec<u8>) -> Result<(), String> {
        const NO: &str = "The screen can’t be read right now";
        let whole = self.line.get_geometry(self.root).ok().and_then(|asked| asked.reply().ok()).ok_or(NO)?;
        let inside = at.meet(Box2::new(0, 0, whole.width.into(), whole.height.into()));
        let (w, h) = (at.wide() as usize, at.high() as usize);
        into.clear();
        into.resize(w * h * 4, 0);
        if inside.is_empty() {
            return Ok(());
        }
        let size = inside.wide() as usize * inside.high() as usize * 4;
        let mut shared = self.shared.lock().unwrap_or_else(|broken| broken.into_inner());
        if shared.as_ref().is_none_or(|had| had.size < size) {
            if let Some(old) = shared.take() {
                let _ = self.line.shm_detach(old.id);
            }
            *shared = self.share(size);
        }
        let (x, y, wide, high) = (inside.left as i16, inside.top as i16, inside.wide() as u16, inside.high() as u16);
        let quick = shared.as_ref().filter(|to| self.line.shm_get_image(self.root, x, y, wide, high, !0, ImageFormat::Z_PIXMAP.into(), to.id, 0).is_ok_and(|asked| asked.reply().is_ok()));
        let slow;
        let from: &[u8] = match quick {
            Some(to) => unsafe { std::slice::from_raw_parts(to.at, size) },
            None => {
                slow = self.line.get_image(ImageFormat::Z_PIXMAP, self.root, x, y, wide, high, !0).ok().and_then(|asked| asked.reply().ok()).ok_or(NO)?.data;
                &slow
            }
        };
        let row = inside.wide() as usize * 4;
        if from.len() < size {
            return Err("This screen shows too few colours for that".into());
        }
        if inside == at {
            into.copy_from_slice(&from[..size]);
        } else {
            let (left, top) = ((inside.left - at.left) as usize * 4, (inside.top - at.top) as usize);
            for (line, from) in from[..size].chunks_exact(row).enumerate() {
                let start = (top + line) * w * 4 + left;
                into[start..start + row].copy_from_slice(from);
            }
        }
        Ok(())
    }

    /// Draws the pointer over dots of this part of the desktop.
    pub fn draw_pointer(&self, dots: &mut [u8], at: Box2) {
        let Some(now) = self.line.xfixes_get_cursor_image().ok().and_then(|asked| asked.reply().ok()) else { return };
        let (x, y) = (i32::from(now.x) - i32::from(now.xhot) - at.left, i32::from(now.y) - i32::from(now.yhot) - at.top);
        for (i, dot) in now.cursor_image.iter().enumerate() {
            let (x, y) = (x + i as i32 % i32::from(now.width), y + i as i32 / i32::from(now.width));
            if (0..at.wide()).contains(&x) && (0..at.high()).contains(&y) {
                let to = &mut dots[(y * at.wide() + x) as usize * 4..][..4];
                let [b, g, r, a] = dot.to_le_bytes();
                // It comes dimmed already.
                for (to, from) in to.iter_mut().zip([b, g, r]) {
                    *to = (u32::from(from) + u32::from(*to) * (255 - u32::from(a)) / 255).min(255) as u8;
                }
            }
        }
    }

    pub fn move_pointer(&self, (x, y): (i32, i32)) {
        let _ = self.line.warp_pointer(x11rb::NONE, self.root, 0, 0, 0, 0, x as i16, y as i16).map(|asked| asked.check());
    }

    /// Turns the wheel, one notch at a time. Down is more than 0.
    pub fn wheel(&self, at: (i32, i32), notches: i32) {
        if self.pointer().is_none_or(|(now, _)| now != at) {
            self.move_pointer(at);
        }
        let button = if notches > 0 { 5 } else { 4 };
        for _ in 0..notches.unsigned_abs() {
            for what in [x11rb::protocol::xproto::BUTTON_PRESS_EVENT, x11rb::protocol::xproto::BUTTON_RELEASE_EVENT] {
                let _ = self.line.xtest_fake_input(what, button, x11rb::CURRENT_TIME, self.root, 0, 0, 0);
            }
        }
        let _ = self.line.flush();
    }

    /// Whether anyone puts see-through windows together. Without that a shadow is a black frame.
    pub fn blends(&self) -> bool {
        self.line.get_selection_owner(self.atom("_NET_WM_CM_S0")).ok().and_then(|asked| asked.reply().ok()).is_some_and(|who| who.owner != 0)
    }
}

/// Whether a window is on another desktop than the one that's seen. Gnome on Wayland doesn't always say which one that is, and then it may
/// be here: taken for away, Stash would be on the picture.
fn is_away(desk: Option<u32>, here: Option<u32>) -> bool {
    desk.zip(here).is_some_and(|(desk, here)| desk != u32::MAX && desk != here)
}

/// Whether this is Wayland, where the windows of others can't be read through X11.
pub fn is_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var("XDG_SESSION_TYPE").is_ok_and(|kind| kind == "wayland")
}

/// Everything at once, from whoever draws the screen there. It may ask first.
fn by_portal() -> Result<RgbaImage, String> {
    const NO: &str = "Your desktop wouldn’t let that be shot";
    let file = popup::around::shot().ok_or(NO)?;
    let picture = image::open(&file).map_err(|_| NO)?.into_rgba8();
    let _ = std::fs::remove_file(&file);
    Ok(picture)
}

pub fn hide(picture: &mut RgbaImage, of: Box2, parts: &[Box2]) {
    for part in parts {
        let part = part.meet(of).moved(-of.left, -of.top);
        for y in part.top..part.bottom {
            for x in part.left..part.right {
                picture.put_pixel(x as u32, y as u32, image::Rgba([0x20, 0x23, 0x25, 255]));
            }
        }
    }
}

/// The parts of the windows that no picture may have on it. What can be seen through doesn't hide them.
pub fn secrets(x: &X) -> Vec<Box2> {
    let panes: Vec<Pane> = x.windows().unwrap_or_default().into_iter().filter(|one| !one.own && (is_secret(&one.app) || !one.clear && !one.desktop)).map(|one| Pane { area: one.area, app: one.app, ..Default::default() }).collect();
    secret_parts(&panes)
}

fn whole(all: &[Box2]) -> Result<Box2, String> {
    let first = *all.first().ok_or(NONE)?;
    Ok(all.iter().fold(first, |a, b| Box2::new(a.left.min(b.left), a.top.min(b.top), a.right.max(b.right), a.bottom.max(b.bottom))))
}

fn picture(x: &X, at: Box2, pointer: bool) -> Result<RgbaImage, String> {
    let mut dots = Vec::new();
    x.dots(at, &mut dots)?;
    if pointer {
        x.draw_pointer(&mut dots, at);
    }
    dots.chunks_exact_mut(4).for_each(|dot| (dot[0], dot[2], dot[3]) = (dot[2], dot[0], 255));
    RgbaImage::from_raw(at.wide() as u32, at.high() as u32, dots).ok_or("The screen gave half a picture".into())
}

pub fn grab(x: &X, pointer: bool, hide_secrets: bool) -> Result<Grab, String> {
    let all = x.screens();
    let whole = whole(&all)?;
    let windows = x.windows().unwrap_or_default();
    // Before and after, as one may open or move right then.
    let mut hidden = if hide_secrets { secrets(x) } else { Vec::new() };
    let mut picture = if is_wayland() {
        let shot = by_portal()?;
        // Where everything's bigger it can have other dots than X11 counts.
        if shot.dimensions() == (whole.wide() as u32, whole.high() as u32) { shot } else { image::imageops::resize(&shot, whole.wide() as u32, whole.high() as u32, image::imageops::FilterType::CatmullRom) }
    } else {
        picture(x, whole, pointer)?
    };
    if hide_secrets {
        hidden.extend(secrets(x));
    }
    hide(&mut picture, whole, &hidden);
    let at = x.pointer().map_or((0, 0), |(at, _)| at);
    let move_it = |area: Box2| area.moved(-whole.left, -whole.top);
    let front = x.front().and_then(|front| windows.iter().find(|one| one.id == front && !one.own && !one.desktop)).cloned();
    let bare = front.as_ref().is_some_and(|front| x.numbers(front.id, "_NET_WM_STATE").contains(&x.atom("_NET_WM_STATE_FULLSCREEN")));
    let panes = windows.into_iter().filter(|one| !one.own).map(|one| Pane { area: move_it(one.area), title: if one.desktop { String::new() } else { x.title(one.id) }, app: if one.desktop { "Desktop".into() } else { one.app }, part: false }).collect();
    let fills = front.map(|front| front.area);
    let game = bare && fills.is_some_and(|area| all.iter().any(|screen| area.meet(*screen) == *screen));
    Ok(Grab { picture, origin: (whole.left, whole.top), screens: all.into_iter().map(move_it).collect(), panes, front: fills.map(move_it), pointer: (at.0 - whole.left, at.1 - whole.top), game })
}

/// The picture of a part of the desktop, without the pointer.
pub fn part(x: &X, area: Box2, hide_secrets: bool) -> Result<RgbaImage, String> {
    let mut hidden = if hide_secrets { secrets(x) } else { Vec::new() };
    let mut picture = picture(x, area, false)?;
    if hide_secrets {
        hidden.extend(secrets(x));
    }
    hide(&mut picture, area, &hidden);
    Ok(picture)
}

/// Reads what's on a picture with Tesseract, which most desktops have ready to install.
pub fn read(picture: &RgbaImage) -> Result<Vec<String>, String> {
    const NONE: &str = "Install “tesseract-ocr” to copy text";
    let program = popup::around::find_program("tesseract").ok_or(NONE)?;
    let said = Command::new(&program).arg("--list-langs").output().map_err(|_| NONE)?;
    let all = String::from_utf8_lossy(&said.stdout).into_owned();
    let langs: Vec<&str> = all.lines().map(str::trim).filter(|lang| !lang.is_empty() && !lang.contains([' ', ':', '/']) && *lang != "osd").collect();
    if langs.is_empty() {
        return Err("Tesseract has no language to read with".into());
    }
    let langs = langs.join("+");
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|broken| broken.into_inner());
    lines(picture, 8000, |part| -> Result<Vec<Line>, String> {
        let png = png(part)?;
        // With more threads than one it's many times slower on most computers.
        let mut child = Command::new(&program).args(["-", "-", "-l", &langs, "--psm", "3", "tsv"]).env("OMP_THREAD_LIMIT", "1").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| NONE)?;
        let mut to = child.stdin.take().ok_or(NONE)?;
        std::thread::spawn(move || to.write_all(&png));
        let said = child.wait_with_output().map_err(|_| NONE)?;
        Ok(from_table(&String::from_utf8_lossy(&said.stdout)))
    })
}

/// The lines in Tesseract's table: a row for every word, with where it is and how sure that one is.
fn from_table(table: &str) -> Vec<Line> {
    let mut all: Vec<([u32; 3], Line)> = Vec::new();
    for row in table.lines().skip(1) {
        let cells: Vec<&str> = row.split('\t').collect();
        let [_, _, block, paragraph, line, _, x, y, w, h, sure, words] = cells[..] else { continue };
        let number = |cell: &str| cell.parse::<f32>().unwrap_or_default();
        if words.trim().is_empty() || number(sure) < 40.0 {
            continue;
        }
        let which = [block, paragraph, line].map(|cell| cell.parse().unwrap_or_default());
        let area = Rect::from_min_size(pos2(number(x), number(y)), vec2(number(w), number(h)));
        match all.last_mut().filter(|(last, _)| *last == which) {
            Some((_, line)) => (line.words, line.area) = (format!("{} {}", line.words, words.trim()), line.area.union(area)),
            None => all.push((which, Line { words: words.trim().into(), area })),
        }
    }
    all.into_iter().map(|(_, line)| line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_counts_as_here_unless_its_surely_on_another_desktop() {
        for (desk, here, away) in [(Some(0), Some(0), false), (Some(1), Some(0), true), (Some(u32::MAX), Some(0), false), (Some(0), None, false), (None, Some(0), false), (None, None, false)] {
            assert_eq!(is_away(desk, here), away, "{desk:?} {here:?}");
        }
    }

    #[test]
    fn words_become_lines_again() {
        let table = "level\tpage\tblock\tpar\tline\tword\tleft\ttop\twidth\theight\tconf\ttext\n\
            5\t1\t1\t1\t1\t1\t10\t10\t40\t12\t96.5\tHello\n5\t1\t1\t1\t1\t2\t55\t10\t40\t12\t91\tthere\n\
            4\t1\t1\t1\t2\t0\t10\t30\t80\t12\t-1\t\n5\t1\t1\t1\t2\t1\t10\t30\t40\t12\t90\tAgain\n5\t1\t1\t1\t2\t2\t60\t30\t9\t12\t4\t~|\n";
        let found = from_table(table);
        assert_eq!(found.iter().map(|line| line.words.as_str()).collect::<Vec<_>>(), ["Hello there", "Again"]);
        assert_eq!(found[0].area, Rect::from_min_max(pos2(10.0, 10.0), pos2(95.0, 22.0)));
    }
}
