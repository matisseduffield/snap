//! The line around what's being recorded: four thin windows, so that nothing lies over the part itself. Clicks go through them. Nothing
//! keeps a window out of pictures here, so a side that would be on the recording isn't shown.

use super::*;
use std::sync::OnceLock;
use x11rb::{connection::Connection, protocol::xproto::{ConfigureWindowAux, ConnectionExt as _, EventMask, StackMode}};

/// How wide the line is, how round its corners, and how far it stays away from the area.
const LINE: f32 = 3.0;
const ROUND: f32 = 8.0;
const AWAY: i32 = 1;

type Around = Option<(Box2, [u8; 3])>;

pub fn set(around: Around) {
    static TELL: OnceLock<mpsc::Sender<Around>> = OnceLock::new();
    if around.is_none() && TELL.get().is_none() {
        return;
    }
    let _ = TELL.get_or_init(|| {
        let (tell, heard) = mpsc::channel();
        std::thread::spawn(move || live(&heard));
        tell
    }).send(around);
}

fn live(heard: &mpsc::Receiver<Around>) {
    let Ok(x) = X::new() else { return };
    let mut sides: Vec<u32> = Vec::new();
    let Some(kind) = bare::kind(&x) else { return };
    for around in heard {
        sides.drain(..).for_each(|side| _ = x.line.destroy_window(side));
        if let Some((area, colour)) = around {
            let whole = beside(&x, area);
            for part in parts(whole).into_iter().filter(|part| !part.is_empty() && part.meet(area).is_empty()) {
                let Some(side) = bare::make(&x, kind, EventMask::NO_EVENT, "SnapEdge") else { continue };
                bare::let_through(&x, side);
                let _ = x.line.configure_window(side, &ConfigureWindowAux::new().x(part.left).y(part.top).width(part.wide() as u32).height(part.high() as u32).stack_mode(StackMode::ABOVE));
                let mut dots = Vec::with_capacity((part.wide() * part.high() * 4) as usize);
                for (y, x) in (part.top..part.bottom).flat_map(|y| (part.left..part.right).map(move |x| (y, x))) {
                    let there = covers(whole, x, y);
                    let [r, g, b] = colour;
                    dots.extend([b, g, r, 255].map(|c| (f32::from(c) * there).round() as u8));
                }
                bare::paint(&x, kind, side, (part.wide() as u16, part.high() as u16), &dots);
                let _ = x.line.map_window(side);
                sides.push(side);
            }
        }
        let _ = x.line.flush();
    }
}

/// Outside of the area, but never off the screen: around a whole screen it lies on its edge.
fn beside(x: &X, area: Box2) -> Box2 {
    let far = LINE as i32 + AWAY;
    let wanted = Box2::new(area.left - far, area.top - far, area.right + far, area.bottom + far);
    let all = x.screens();
    let first = all.first().copied().unwrap_or(wanted);
    let whole = all.iter().fold(first, |a, b| Box2::new(a.left.min(b.left), a.top.min(b.top), a.right.max(b.right), a.bottom.max(b.bottom)));
    wanted.meet(whole)
}

/// Its four sides, each as thin as the line with the room that stays free, so that none of them is over the area.
fn parts(whole: Box2) -> [Box2; 4] {
    let thin = LINE as i32 + AWAY;
    let (upper, lower) = (whole.top + thin, whole.bottom - thin);
    [
        Box2::new(whole.left, whole.top, whole.right, upper),
        Box2::new(whole.left, lower, whole.right, whole.bottom),
        Box2::new(whole.left, upper, whole.left + thin, lower.max(upper + 1)),
        Box2::new(whole.right - thin, upper, whole.right, lower.max(upper + 1)),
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
