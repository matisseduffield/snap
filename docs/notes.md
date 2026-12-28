# Notes on Snap

## Using it

- **Print Screen** starts a shot of an area. **Drag** an area, **click** a window, **Space** for everything, **Tab** to draw first, **Esc** to close.
- **Shift + Print Screen** records a video and **Ctrl + Shift + Print Screen** a GIF. The same key, the icon or **Stop** on the small bar ends it. It's also on the bar at the top, next to scrolling shots.
- **Click** the icon for the popup: every way to take a shot or record, the last ones, and what happens after a shot. **Right-click** for the menu.
- After a shot a small card shows it, with drawing, copying, reading its text, pinning it on the screen and opening its folder.
- While drawing on a shot that was taken, **C** crops it: **drag** the frame, **Enter** to crop, **Esc** to go back. What's cropped off stays there until you're done, so a crop can be made wider again.
- Every job can have two keys. They're changed in the settings, under Keys.

## Where things are

- `machine.rs` is the PC as the app sees it, and `win.rs` and `win/` are the real one.
- `src/app` is what's seen: `cover.rs` (taking a shot and drawing on it, with cropping in `cover/crop.rs`), `film.rs` (while it records or scrolls), `card.rs` (after it), `popup_page.rs`, `window.rs`, `settings.rs`.
- `marks.rs` holds what's drawn on a shot, `bake.rs` puts it into the picture, `effects.rs` has blur and the like, `crop.rs` the frame of a crop.
- `film.rs` and `win/film.rs` record, `gif.rs` writes GIFs, `scroll.rs` puts a long page together.
- Videos are MP4 files, made by Windows' own encoder (Media Foundation). Nothing else is needed or installed.
- `popup` is shared with the other apps: the icon, placing the popup, movement, colours, lines and fonts.
- Reading text is done by Windows itself, on your PC.

## Building

Rust 1.95 or newer: `cargo build --release`. The program is `target\release\snap.exe`. `cargo test --workspace` runs the tests, also on Linux.

`SNAP_PICTURES=<folder> SNAP_DESK=<a 1920x1080 png> cargo test pictures -- --ignored` draws every page without a window, on a made-up desktop.

On Windows, `cargo run --example film_check` records without showing anything and says what came of it. With `-- --window` it opens a small window of its own and records that.

In the moving picture on the page, the app's own code drew its windows, with made-up content. The desktop, pointer and captions were drawn around them, and some waits are shorter than in real life. It isn't a recording of a screen.
