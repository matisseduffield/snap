//! Small windows that nobody looks after but Snap: pins, and the line around what's recorded. What's drawn in them can be see-through.

use super::*;
use x11rb::{
    COPY_DEPTH_FROM_PARENT,
    connection::{Connection, RequestConnection},
    protocol::{
        shape::{self, ConnectionExt as _},
        xproto::{ColormapAlloc, ConnectionExt as _, CreateGCAux, CreateWindowAux, EventMask, ImageFormat, PropMode, VisualClass, WindowClass},
    },
    wrapper::ConnectionExt as _,
};

/// How its dots are kept, for windows that can be seen through.
#[derive(Clone, Copy)]
pub struct Kind { depth: u8, visual: u32, colours: u32 }

pub fn kind(x: &X) -> Option<Kind> {
    let root = x.line.setup().roots.iter().find(|root| root.root == x.root)?;
    let clear = root.allowed_depths.iter().filter(|kind| kind.depth == 32).flat_map(|kind| &kind.visuals).find(|kind| kind.class == VisualClass::TRUE_COLOR);
    let (depth, visual) = clear.filter(|_| x.blends()).map_or((root.root_depth, root.root_visual), |kind| (32, kind.visual_id));
    let colours = x.line.generate_id().ok()?;
    x.line.create_colormap(ColormapAlloc::NONE, colours, x.root, visual).ok()?;
    Some(Kind { depth, visual, colours })
}

/// One that lies over everything and that no bar lists. It isn't shown yet.
pub fn make(x: &X, kind: Kind, hears: EventMask, name: &str) -> Option<u32> {
    let id = x.line.generate_id().ok()?;
    let how = CreateWindowAux::new().override_redirect(1).border_pixel(0).background_pixel(0).colormap(kind.colours).event_mask(hears);
    x.line.create_window(if kind.depth == 0 { COPY_DEPTH_FROM_PARENT } else { kind.depth }, id, x.root, 0, 0, 1, 1, 0, WindowClass::INPUT_OUTPUT, kind.visual, &how).ok()?.check().ok()?;
    let _ = x.line.change_property8(PropMode::REPLACE, id, x11rb::protocol::xproto::AtomEnum::WM_CLASS, x11rb::protocol::xproto::AtomEnum::STRING, format!("{name}\0{name}\0").as_bytes());
    let _ = x.line.change_property32(PropMode::REPLACE, id, x.atom("_NET_WM_PID"), x11rb::protocol::xproto::AtomEnum::CARDINAL, &[std::process::id()]);
    Some(id)
}

/// Clicks go through it.
pub fn let_through(x: &X, id: u32) {
    let _ = x.line.shape_rectangles(shape::SO::SET, shape::SK::INPUT, x11rb::protocol::xproto::ClipOrdering::UNSORTED, id, 0, 0, &[]);
}

/// Only these parts of it are there, where nothing can be see-through.
pub fn only(x: &X, id: u32, parts: &[x11rb::protocol::xproto::Rectangle]) {
    let _ = x.line.shape_rectangles(shape::SO::SET, shape::SK::BOUNDING, x11rb::protocol::xproto::ClipOrdering::UNSORTED, id, 0, 0, parts);
}

/// Blue, green, red and how solid for each dot, already dimmed by that. They stay there by themselves: they become what's behind it.
pub fn paint(x: &X, kind: Kind, id: u32, (wide, high): (u16, u16), dots: &[u8]) -> Option<()> {
    let (sheet, pen) = (x.line.generate_id().ok()?, x.line.generate_id().ok()?);
    x.line.create_pixmap(kind.depth, sheet, id, wide, high).ok()?;
    x.line.create_gc(pen, sheet, &CreateGCAux::new()).ok()?;
    let row = usize::from(wide) * 4;
    let most = ((x.line.maximum_request_bytes().saturating_sub(64) / row).max(1)).min(high.into());
    for (at, part) in dots.chunks(row * most).enumerate() {
        x.line.put_image(ImageFormat::Z_PIXMAP, sheet, pen, wide, (part.len() / row) as u16, 0, (at * most) as i16, 0, kind.depth, part).ok()?;
    }
    x.line.change_window_attributes(id, &x11rb::protocol::xproto::ChangeWindowAttributesAux::new().background_pixmap(sheet)).ok()?;
    x.line.clear_area(false, id, 0, 0, 0, 0).ok()?;
    x.line.free_gc(pen).ok()?;
    x.line.free_pixmap(sheet).ok()?;
    x.line.flush().ok()
}

/// How solid all of it is, from 0 to 1.
pub fn solid(x: &X, id: u32, much: f32) {
    let _ = x.line.change_property32(PropMode::REPLACE, id, x.atom("_NET_WM_WINDOW_OPACITY"), x11rb::protocol::xproto::AtomEnum::CARDINAL, &[(f64::from(much.clamp(0.0, 1.0)) * f64::from(u32::MAX)) as u32]);
    let _ = x.line.flush();
}
