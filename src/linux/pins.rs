//! Shots that stay on top of everything, each in a small window of its own. They're moved, made bigger and put away as on Windows.

use super::*;
use std::{
    collections::HashMap,
    sync::{OnceLock, atomic::{AtomicUsize, Ordering::Relaxed}},
    time::Instant,
};
use x11rb::{
    connection::Connection,
    protocol::{
        Event,
        xproto::{ConfigureWindowAux, ConnectionExt as _, EventMask, InputFocus, KeyButMask, StackMode},
    },
};

const EDGE: i32 = 2;
const SHADOW: i32 = 14;
const SMALL: f32 = 110.0;
const BLUE: [u8; 3] = [0x3F, 0x82, 0xEE];
const FADE: Duration = Duration::from_millis(140);
const TWICE: u32 = 400;

struct Pin {
    picture: RgbaImage,
    look: PinLook,
    scale: f32,
    solid: u32,
    small: bool,
    at: (i32, i32),
    size: (i32, i32),
    since: Instant,
    goes: bool,
    fades: bool,
    /// Where it's held, and the last time it was pressed.
    held: Option<(i32, i32)>,
    pressed: u32,
}

impl Pin {
    fn room(&self) -> i32 {
        i32::from(self.look.shadow) * SHADOW + i32::from(self.look.edge) * EDGE
    }

    /// How much of it is there, from 0 to 1.
    fn there(&self) -> f32 {
        let gone = if self.look.still { 1.0 } else { (self.since.elapsed().as_secs_f32() / FADE.as_secs_f32()).min(1.0) };
        let gone = 1.0 - (1.0 - gone).powi(3);
        (if self.goes { 1.0 - gone } else { gone }) * self.solid as f32 / 100.0
    }
}

enum Say { Add(RgbaImage, (i32, i32), PinLook), Clear }

static TELL: OnceLock<mpsc::Sender<Say>> = OnceLock::new();
/// How many there are, for the other threads.
pub static MANY: AtomicUsize = AtomicUsize::new(0);

pub fn add(picture: RgbaImage, at: (i32, i32), look: PinLook) {
    if picture.width() == 0 || picture.height() == 0 {
        return;
    }
    let _ = TELL.get_or_init(|| {
        let (tell, heard) = mpsc::channel();
        std::thread::spawn(move || live(&heard));
        tell
    }).send(Say::Add(picture, at, look));
}

pub fn clear() {
    if let Some(tell) = TELL.get() {
        let _ = tell.send(Say::Clear);
    }
}

fn live(heard: &mpsc::Receiver<Say>) {
    let Ok(x) = X::new() else { return };
    let Some(kind) = bare::kind(&x) else { return };
    let blends = x.blends();
    let mut pins: HashMap<u32, Pin> = HashMap::new();
    loop {
        // With none there it sleeps until there's one. Otherwise it looks often while something moves, and rarely while nothing does.
        let busy = pins.values().any(|pin| pin.fades || pin.held.is_some());
        let said = if pins.is_empty() { heard.recv().ok() } else { heard.recv_timeout(Duration::from_millis(if busy { 8 } else { 30 })).ok() };
        match said {
            Some(Say::Add(picture, at, look)) => _ = show(&x, kind, &mut pins, picture, at, PinLook { shadow: look.shadow && blends, ..look }),
            Some(Say::Clear) => pins.values_mut().for_each(go),
            None if pins.is_empty() => return,
            None => {}
        }
        while let Ok(Some(event)) = x.line.poll_for_event() {
            happened(&x, kind, &mut pins, &event);
        }
        pins.retain(|id, pin| {
            if !pin.fades {
                return true;
            }
            bare::solid(&x, *id, pin.there());
            pin.fades = !pin.look.still && pin.since.elapsed() < FADE;
            let over = pin.goes && !pin.fades;
            if over {
                let _ = x.line.destroy_window(*id);
                let _ = x.line.flush();
            }
            !over
        });
        MANY.store(pins.len(), Relaxed);
    }
}

fn show(x: &X, kind: bare::Kind, pins: &mut HashMap<u32, Pin>, picture: RgbaImage, at: (i32, i32), look: PinLook) -> Option<()> {
    let hears = EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::BUTTON_MOTION | EventMask::KEY_PRESS;
    let id = bare::make(x, kind, hears, "SnapPin")?;
    let mut pin = Pin { look, scale: 1.0, solid: look.solid.clamp(10, 100), small: false, at, size: (0, 0), since: Instant::now(), goes: false, fades: true, held: None, pressed: 0, picture };
    // Right on top of where it was shot, as long as that's on a screen.
    let all = x.screens();
    let screen = all.iter().find(|screen| screen.holds(at.0, at.1)).or(all.first()).copied()?;
    let (wide, high) = (pin.picture.width() as i32, pin.picture.height() as i32);
    pin.at = (at.0.min(screen.right - wide).max(screen.left) - pin.room(), at.1.min(screen.bottom - high).max(screen.top) - pin.room());
    paint(x, kind, id, &mut pin, false)?;
    bare::solid(x, id, pin.there());
    x.line.map_window(id).ok()?;
    x.line.flush().ok()?;
    pins.insert(id, pin);
    Some(())
}

fn go(pin: &mut Pin) {
    if !pin.goes {
        (pin.since, pin.goes, pin.fades) = (Instant::now(), true, true);
    }
}

/// How far from the edge of the picture this dot is, for the shadow. Nought inside.
fn beyond(at: i32, size: i32) -> f32 {
    (-at).max(at - size + 1).max(0) as f32
}

/// Draws it anew, in the middle of where it was.
fn paint(x: &X, kind: bare::Kind, id: u32, pin: &mut Pin, stays: bool) -> Option<()> {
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
    let (edge, room) = (if pin.look.edge { EDGE } else { 0 }, pin.room());
    let inner = (picture.width() as i32, picture.height() as i32);
    let size = (inner.0 + 2 * room, inner.1 + 2 * room);
    let mut dots = Vec::with_capacity((size.0 * size.1 * 4) as usize);
    for (y, x) in (-room..size.1 - room).flat_map(|y| (-room..size.0 - room).map(move |x| (y, x))) {
        dots.extend(if x >= 0 && y >= 0 && x < inner.0 && y < inner.1 {
            let [r, g, b, a] = picture.get_pixel(x as u32, y as u32).0;
            let dim = |c: u8| (u16::from(c) * u16::from(a) / 255) as u8;
            [dim(b), dim(g), dim(r), a]
        } else if x >= -edge && y >= -edge && x < inner.0 + edge && y < inner.1 + edge {
            [BLUE[2], BLUE[1], BLUE[0], 255]
        } else {
            let far = beyond(x + edge, inner.0 + 2 * edge).hypot(beyond(y + edge, inner.1 + 2 * edge)) / SHADOW as f32;
            [0, 0, 0, (86.0 * (1.0 - far).max(0.0).powi(2)) as u8]
        });
    }
    if stays {
        pin.at = (pin.at.0 + (pin.size.0 - size.0) / 2, pin.at.1 + (pin.size.1 - size.1) / 2);
    }
    pin.size = size;
    x.line.configure_window(id, &ConfigureWindowAux::new().x(pin.at.0).y(pin.at.1).width(size.0 as u32).height(size.1 as u32).stack_mode(StackMode::ABOVE)).ok()?;
    bare::paint(x, kind, id, (size.0 as u16, size.1 as u16), &dots)
}

fn happened(x: &X, kind: bare::Kind, pins: &mut HashMap<u32, Pin>, event: &Event) {
    let id = match event {
        Event::ButtonPress(it) | Event::ButtonRelease(it) => it.event,
        Event::MotionNotify(it) => it.event,
        Event::KeyPress(it) => it.event,
        _ => return,
    };
    let Some(pin) = pins.get_mut(&id) else { return };
    let mut anew = false;
    match event {
        Event::ButtonPress(it) => match it.detail {
            1 => {
                let _ = x.line.set_input_focus(InputFocus::PARENT, id, x11rb::CURRENT_TIME);
                let _ = x.line.configure_window(id, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
                let _ = x.line.flush();
                if it.time.wrapping_sub(pin.pressed) < TWICE {
                    (pin.small, pin.pressed, anew) = (!pin.small, 0, true);
                } else {
                    (pin.held, pin.pressed) = (Some((i32::from(it.root_x) - pin.at.0, i32::from(it.root_y) - pin.at.1)), it.time);
                }
            }
            2 => (pin.scale, pin.small, pin.solid, anew) = (1.0, false, pin.look.solid.clamp(10, 100), true),
            wheel @ (4 | 5) => {
                let more = wheel == 4;
                if u16::from(it.state) & u16::from(KeyButMask::CONTROL) != 0 {
                    pin.solid = if more { (pin.solid + 10).min(100) } else { pin.solid.saturating_sub(10).max(10) };
                    bare::solid(x, id, pin.there());
                } else {
                    let step = pin.look.step as f32 / 100.0;
                    (pin.small, pin.scale, anew) = (false, (pin.scale + if more { step } else { -step }).clamp(0.1, most_zoom(pin.picture.dimensions())), true);
                }
            }
            _ => {}
        },
        Event::MotionNotify(it) => {
            if let Some(held) = pin.held {
                pin.at = (i32::from(it.root_x) - held.0, i32::from(it.root_y) - held.1);
                let _ = x.line.configure_window(id, &ConfigureWindowAux::new().x(pin.at.0).y(pin.at.1));
                let _ = x.line.flush();
            }
        }
        Event::ButtonRelease(it) => match it.detail {
            1 => pin.held = None,
            3 => go(pin),
            _ => {}
        },
        Event::KeyPress(it) => {
            let sign = x.line.get_keyboard_mapping(it.detail, 1).ok().and_then(|asked| asked.reply().ok()).and_then(|map| map.keysyms.first().copied());
            match sign {
                Some(0xFF1B) => go(pin),
                Some(0x63) if u16::from(it.state) & u16::from(KeyButMask::CONTROL) != 0 => {
                    let (picture, quiet) = (pin.picture.clone(), pin.look.quiet);
                    std::thread::spawn(move || super::board::copy_picture(&picture, quiet));
                }
                _ => {}
            }
        }
        _ => {}
    }
    if anew {
        let _ = paint(x, kind, id, pin, true);
        bare::solid(x, id, pin.there());
    }
}
