# Notes on Snap

## Using it

- **Print Screen** starts a shot of an area. **Drag** an area, **click** a window, **Space** for everything, **Tab** to draw first, **Esc** to close.
- **Click** the icon for the popup: area, window, screen or text, the last shots, and what happens after a shot. **Right-click** for the menu.
- After a shot a small card shows it, with drawing, copying, reading its text, pinning it on the screen and opening its folder.
- Every job can have two keys. They're changed in the settings, under Keys.

## Where things are

- `machine.rs` is the PC as the app sees it, and `win.rs` and `win/` are the real one.
- `src/app` is what's seen: `cover.rs` (taking a shot), `card.rs` (after it), `popup_page.rs`, `window.rs`, `settings.rs`.
- `marks.rs` holds what's drawn on a shot, `bake.rs` puts it into the picture, `effects.rs` has blur and the like.
- `popup` is shared with the other apps: the icon, placing the popup, movement, colours, lines and fonts.
- Reading text is done by Windows itself, on your PC.

## Building

Rust 1.95 or newer: `cargo build --release`. The program is `target\release\snap.exe`. `cargo test --workspace` runs the tests, also on Linux.

`SNAP_PICTURES=<folder> SNAP_DESK=<a 1920x1080 png> cargo test pictures -- --ignored` draws every page without a window, on a made-up desktop.
