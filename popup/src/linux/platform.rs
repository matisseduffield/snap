//! What this app hears and asks for on Linux. All of the work is in `desk`.

pub use crate::desk::*;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event { Opened { menu: bool }, Shown, Closed, Beside, Middle, Locked, Back, Due }

type Pressed = Arc<dyn Fn(usize) + Send + Sync>;
static PRESSED: Mutex<Option<Pressed>> = Mutex::new(None);

/// Keys that work everywhere, each what's held down and the key, and what they do. Gives the places of those that another program has.
pub fn hear_keys(keys: &[(u32, u32)], pressed: impl Fn(usize) + Send + Sync + 'static) -> Vec<usize> {
    *PRESSED.lock().unwrap() = Some(Arc::new(pressed));
    set_all_keys(&keys.iter().copied().map(Some).collect::<Vec<_>>())
}

fn heard(what: Heard) -> Option<Event> {
    Some(match what {
        Heard::Opened { menu } => Event::Opened { menu },
        Heard::Again => Event::Opened { menu: false },
        Heard::Shown => Event::Shown,
        Heard::Closed => Event::Closed,
        Heard::Beside => Event::Beside,
        Heard::Middle => Event::Middle,
        Heard::Locked => Event::Locked,
        Heard::Back => Event::Back,
        Heard::Due => Event::Due,
        Heard::Keys(at) => {
            let pressed = PRESSED.lock().unwrap().clone();
            if let Some(pressed) = pressed {
                pressed(at);
            }
            return None;
        }
        Heard::Refused(_) | Heard::Quit | Heard::Twice | Heard::Big => return None,
    })
}

pub fn start_shell(window: Window, tell: impl Fn(Event) + Send + Sync + 'static) {
    start(window, move |what| _ = heard(what).map(&tell));
}
