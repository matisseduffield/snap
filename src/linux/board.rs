//! The clipboard: what goes on it, and whether anyone has put something there since. X11 tells of each change, and so do the Wayland
//! desktops that let programs see it. Gnome doesn't, but passes every change on to X11.

use super::{is_wayland, png};
use image::RgbaImage;
use popup::platform::{ImageData, hushed, with_board};
use std::{borrow::Cow, path::Path, sync::Mutex, time::{Duration, Instant}};
use wayland_client::{Connection as Line, Dispatch, EventQueue, Proxy, QueueHandle, event_created_child, globals::{GlobalListContents, registry_queue_init}, protocol::{wl_registry::WlRegistry, wl_seat::WlSeat}};
use wayland_protocols::ext::data_control::v1::client::{ext_data_control_device_v1::{self as ext_device, ExtDataControlDeviceV1}, ext_data_control_manager_v1::ExtDataControlManagerV1, ext_data_control_offer_v1::ExtDataControlOfferV1};
use wayland_protocols_wlr::data_control::v1::client::{zwlr_data_control_device_v1::{self as wlr_device, ZwlrDataControlDeviceV1}, zwlr_data_control_manager_v1::ZwlrDataControlManagerV1, zwlr_data_control_offer_v1::ZwlrDataControlOfferV1};
use wl_clipboard_rs::copy::{MimeSource, MimeType, Options, Source};
use x11rb::{
    CURRENT_TIME,
    connection::{Connection, RequestConnection},
    protocol::{Event, xfixes::{ConnectionExt as _, SelectionEventMask}, xproto::{Atom, AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, PropMode, SelectionNotifyEvent, SelectionRequestEvent, WindowClass}},
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

const TEXTS: [&str; 4] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain", "STRING"];
/// What the desktops' lists of what was copied leave out.
const HUSH: (&str, &[u8]) = ("x-kde-passwordManagerHint", b"secret");

// ------------------------------------------------------------ counting

enum Ear {
    X(RustConnection),
    Way(EventQueue<Heard>),
}

#[derive(Default)]
struct Heard(u32);

static EAR: Mutex<Option<(Ear, Heard)>> = Mutex::new(None);

fn to_x() -> Option<Ear> {
    let (line, screen) = x11rb::connect(None).ok()?;
    let root = line.setup().roots[screen].root;
    line.xfixes_query_version(5, 0).ok()?.reply().ok()?;
    let board = line.intern_atom(false, b"CLIPBOARD").ok()?.reply().ok()?.atom;
    line.xfixes_select_selection_input(root, board, SelectionEventMask::SET_SELECTION_OWNER | SelectionEventMask::SELECTION_WINDOW_DESTROY | SelectionEventMask::SELECTION_CLIENT_CLOSE).ok()?.check().ok()?;
    Some(Ear::X(line))
}

fn to_way() -> Option<Ear> {
    let (globals, queue) = registry_queue_init::<Heard>(&Line::connect_to_env().ok()?).ok()?;
    let handle = queue.handle();
    let seat: WlSeat = globals.bind(&handle, 1..=1, ()).ok()?;
    match globals.bind::<ExtDataControlManagerV1, _, _>(&handle, 1..=1, ()) {
        Ok(manager) => _ = manager.get_data_device(&seat, &handle, ()),
        Err(_) => _ = globals.bind::<ZwlrDataControlManagerV1, _, _>(&handle, 1..=2, ()).ok()?.get_data_device(&seat, &handle, ()),
    }
    Some(Ear::Way(queue))
}

/// Counts every change of the clipboard from the first call on, whoever makes it.
pub fn count() -> u32 {
    if !popup::platform::is_real() {
        return 0;
    }
    let mut ear = EAR.lock().unwrap_or_else(|broken| broken.into_inner());
    if ear.is_none() {
        *ear = is_wayland().then(to_way).flatten().or_else(to_x).map(|ear| (ear, Heard(1)));
    }
    let Some((line, heard)) = &mut *ear else { return 0 };
    // Whatever happened before the answer to this comes before it.
    let fine = match line {
        Ear::X(line) => line.get_input_focus().is_ok_and(|asked| asked.reply().is_ok()) && loop {
            match line.poll_for_event() {
                Ok(Some(Event::XfixesSelectionNotify(_))) => heard.0 += 1,
                Ok(Some(_)) => {}
                Ok(None) => break true,
                Err(_) => break false,
            }
        },
        Ear::Way(queue) => queue.roundtrip(heard).is_ok(),
    };
    let now = heard.0;
    if !fine {
        *ear = None;
    }
    now
}

/// Does it, and waits until it has been counted, so that it's never taken for somebody else's.
fn counted(copy: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    let before = count();
    copy()?;
    let begun = Instant::now();
    while count() == before && begun.elapsed() < Duration::from_millis(400) {
        std::thread::sleep(Duration::from_millis(4));
    }
    Ok(())
}

impl Dispatch<WlRegistry, GlobalListContents> for Heard {
    fn event(_: &mut Self, _: &WlRegistry, _: <WlRegistry as Proxy>::Event, _: &GlobalListContents, _: &Line, _: &QueueHandle<Self>) {}
}

macro_rules! silent { ($($what:ty),*) => { $(impl Dispatch<$what, ()> for Heard {
    fn event(_: &mut Self, _: &$what, _: <$what as Proxy>::Event, _: &(), _: &Line, _: &QueueHandle<Self>) {}
})* } }
silent!(WlSeat, ZwlrDataControlManagerV1, ExtDataControlManagerV1, ZwlrDataControlOfferV1, ExtDataControlOfferV1);

/// Both ways are the same but for their names.
macro_rules! hears { ($device:ty, $events:ident, $offer:ty) => {
    impl Dispatch<$device, ()> for Heard {
        fn event(heard: &mut Self, _: &$device, event: $events::Event, _: &(), _: &Line, _: &QueueHandle<Self>) {
            match event {
                $events::Event::Selection { id } => {
                    heard.0 += 1;
                    // Nobody here wants to know what it is.
                    id.inspect(|offer| offer.destroy());
                }
                $events::Event::PrimarySelection { id } => _ = id.inspect(|offer| offer.destroy()),
                _ => {}
            }
        }
        event_created_child!(Heard, $device, [$events::EVT_DATA_OFFER_OPCODE => ($offer, ())]);
    }
} }
hears!(ZwlrDataControlDeviceV1, wlr_device, ZwlrDataControlOfferV1);
hears!(ExtDataControlDeviceV1, ext_device, ExtDataControlOfferV1);

// ------------------------------------------------------------ copying

pub fn copy_picture(picture: &RgbaImage, quiet: bool) -> Result<(), String> {
    let image = ImageData { width: picture.width() as usize, height: picture.height() as usize, bytes: Cow::Borrowed(picture.as_raw()) };
    counted(|| with_board(|board| hushed(board, quiet).image(image)))
}

/// `quiet` keeps it out of the lists of what was copied.
pub fn copy_words(words: &str, quiet: bool) -> Result<(), String> {
    counted(|| with_board(|board| hushed(board, quiet).text(words)))
}

pub fn copy_file(file: &Path, quiet: bool) -> Result<(), String> {
    counted(|| with_board(|board| hushed(board, quiet).file_list(&[file])))
}

pub fn copy_link(link: &str, picture: Option<&RgbaImage>, quiet: bool, since: &[u32]) -> Result<bool, String> {
    let picture = picture.map(png).transpose()?;
    if !since.contains(&count()) {
        return Ok(false);
    }
    match picture {
        Some(picture) => counted(|| both(link, picture, quiet))?,
        None => copy_words(link, quiet)?,
    }
    Ok(true)
}

/// The picture comes first: some programs take the first that they know.
fn both(link: &str, picture: Vec<u8>, quiet: bool) -> Result<(), String> {
    if !popup::platform::is_real() {
        return Err("There's no clipboard.".into());
    }
    if is_wayland() {
        let one = |bytes: &[u8], mime_type| MimeSource { source: Source::Bytes(bytes.into()), mime_type };
        let mut all = vec![one(&picture, MimeType::Specific("image/png".into())), one(link.as_bytes(), MimeType::Text)];
        if quiet {
            all.push(one(HUSH.1, MimeType::Specific(HUSH.0.into())));
        }
        if Options::new().copy_multi(all).is_ok() {
            return Ok(());
        }
    }
    let mut all = vec![("image/png", picture)];
    all.extend(TEXTS.map(|name| (name, link.as_bytes().to_vec())));
    if quiet {
        all.push((HUSH.0, HUSH.1.to_vec()));
    }
    hold(all).ok_or_else(|| "The clipboard couldn't be reached.".into())
}

/// On X11 whoever copied hands it out to all who ask, until somebody else copies something.
fn hold(all: Vec<(&'static str, Vec<u8>)>) -> Option<()> {
    let (line, screen) = x11rb::connect(None).ok()?;
    let atom = |name: &str| Some(line.intern_atom(false, name.as_bytes()).ok()?.reply().ok()?.atom);
    let (board, targets) = (atom("CLIPBOARD")?, atom("TARGETS")?);
    let all: Vec<(Atom, Vec<u8>)> = all.into_iter().map(|(name, bytes)| Some((atom(name)?, bytes))).collect::<Option<_>>()?;
    let window = line.generate_id().ok()?;
    line.create_window(0, window, line.setup().roots[screen].root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new()).ok()?.check().ok()?;
    line.set_selection_owner(window, board, CURRENT_TIME).ok()?.check().ok()?;
    if line.get_selection_owner(board).ok()?.reply().ok()?.owner != window {
        return None;
    }
    popup::platform::board_is_from(window);
    std::thread::spawn(move || {
        while let Ok(event) = line.wait_for_event() {
            match event {
                Event::SelectionClear(gone) if gone.selection == board => break,
                Event::SelectionRequest(asks) => _ = answer(&line, &asks, targets, &all),
                _ => {}
            }
        }
    });
    Some(())
}

fn answer(line: &RustConnection, asks: &SelectionRequestEvent, targets: Atom, all: &[(Atom, Vec<u8>)]) -> Option<()> {
    // Very old programs leave out where they want it.
    let into = if asks.property == x11rb::NONE { asks.target } else { asks.property };
    let most = line.maximum_request_bytes().saturating_sub(64);
    let went = if asks.target == targets {
        let names: Vec<Atom> = [targets].into_iter().chain(all.iter().map(|(name, _)| *name)).collect();
        line.change_property32(PropMode::REPLACE, asks.requestor, into, AtomEnum::ATOM, &names).ok()?.check().is_ok()
    } else if let Some((name, bytes)) = all.iter().find(|(name, bytes)| *name == asks.target && bytes.len() <= most) {
        line.change_property8(PropMode::REPLACE, asks.requestor, into, *name, bytes).ok()?.check().is_ok()
    } else {
        false
    };
    let said = SelectionNotifyEvent { response_type: 31, sequence: 0, time: asks.time, requestor: asks.requestor, selection: asks.selection, target: asks.target, property: if went { into } else { x11rb::NONE } };
    line.send_event(false, asks.requestor, EventMask::NO_EVENT, said).ok()?;
    line.flush().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On a desktop for tests only, as it takes the clipboard: `SNAP_BOARD=1 cargo test --lib board -- --ignored`, with `xclip` there.
    #[test]
    #[ignore]
    fn picture_and_link_are_copied_as_one_but_never_over_something_newer() {
        popup::platform::call_it("Snap");
        const LINK: &str = "https://example.com/boat";
        let picture = RgbaImage::from_fn(900, 700, |x, y| image::Rgba([(x * y % 251) as u8, (x ^ y) as u8, 90, 255]));
        let there = |kind: &str| {
            let tool = if is_wayland() { ("wl-paste", vec!["-n", "-t", kind]) } else { ("xclip", vec!["-selection", "clipboard", "-o", "-t", kind]) };
            std::process::Command::new(tool.0).args(tool.1).output().ok().filter(|out| out.status.success()).map(|out| out.stdout)
        };
        let words = || there(if is_wayland() { TEXTS[0] } else { TEXTS[1] }).and_then(|bytes| String::from_utf8(bytes).ok()).filter(|words| !words.is_empty());
        let same = || there("image/png").and_then(|bytes| image::load_from_memory(&bytes).ok()).is_some_and(|it| it.to_rgba8() == picture);
        copy_picture(&picture, true).unwrap();
        let first = count();
        assert!(same() && count() == first);
        assert_eq!(copy_link(LINK, Some(&picture), true, &[first]), Ok(true));
        assert!(same() && words().as_deref() == Some(LINK) && there(HUSH.0).as_deref() == Some(HUSH.1));
        assert_eq!(copy_link("no", None, true, &[first]), Ok(false));
        let second = count();
        copy_words("something else", false).unwrap();
        assert_eq!(copy_link(LINK, Some(&picture), true, &[first, second]), Ok(false));
        assert!(words().as_deref() == Some("something else") && !same());
        assert_eq!(copy_link(LINK, None, false, &[count()]), Ok(true));
        assert!(words().as_deref() == Some(LINK) && !same());
    }
}
