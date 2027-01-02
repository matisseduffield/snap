# Notes on Snap

## Using it

- **Print Screen** starts a shot of an area. **Drag** an area, **click** a window, **Space** for everything, **Tab** to draw first, **Esc** to close.
- **Shift + Print Screen** records a video and **Ctrl + Shift + Print Screen** a GIF. The same key, the icon or **Stop** on the small bar ends it. The scissors on its card cut off the start and the end. It's also on the bar at the top, next to scrolling shots.
- **Click** the icon for the popup: every way to take a shot or record, the last ones, and what happens after a shot. **Right-click** for the menu.
- After a shot a small card shows it, with drawing, copying, reading its text, pinning it on the screen and opening its folder.
- While drawing on a shot that was taken, **C** crops it: **drag** the frame, **Enter** to crop, **Esc** to go back. What's cropped off stays there until you're done, so a crop can be made wider again.
- **Link to share**, in the settings, is off until you choose who keeps the pictures: ImgBB, Catbox or Imgur, or a storage of your own (Cloudflare R2 and others that work like Amazon S3) or any address that takes files. **Test** sends a small made-up picture first. Then the card and the list have a link button, and a switch makes one for each shot. Once it's made, the picture and its link are on the clipboard together: a text box gets the link, a picture program the picture. Many chats take the picture, so the card then has **Copy link** for only the link. **Copy the link, not the picture** leaves the picture out for good. Whatever you copy yourself meanwhile stays. For those two, **Smaller files for links** sends a PNG as a WebP: a shot of a screen stays the same to the last dot, one of a game or a photo looks the same. Anyone with the link can see the picture. **Take it offline** in the list deletes it, or opens the page that does, where the place allows it.
- **Custom** also opens ShareX's custom uploader files (`.sxcu`), if they send a file and want no words typed in between. Nothing in such a file is run, and the page shows where it sends to before you use it.
- Every job can have two keys. They're changed in the settings, under Keys.

## Where things are

- `machine.rs` is the PC as the app sees it, and `win.rs` and `win/` are the real one.
- `src/app` is what's seen: `cover.rs` (taking a shot and drawing on it, with cropping in `cover/crop.rs`), `film.rs` (while it records or scrolls), `card.rs` (after it), `popup_page.rs`, `window.rs`, `settings.rs`.
- `marks.rs` holds what's drawn on a shot, `bake.rs` puts it into the picture, `effects.rs` has blur and the like (Pixelate and Blur are made from what's around them, never from what they cover, so there's nothing to work back), `crop.rs` the frame of a crop.
- `reading.rs` cuts a long picture into parts that Windows can read, and `win.rs` has them read.
- `app/cut.rs` cuts a recording on its card. `cut.rs` keeps the part and shows what's in it, and `win/film/back.rs` takes a video apart. The part is made anew from the first frame on, so nothing of what was cut off is left in the file. The whole one goes to the Recycle Bin once the new file is there, and stays if something else has it open.
- `film.rs` and `win/film.rs` record, `gif.rs` writes GIFs, `scroll.rs` puts a long page together.
- Videos are MP4 files, made by Windows' own encoder (Media Foundation). Nothing else is needed or installed.
- `small` packs a picture for a link with Google's encoder, which needs a C compiler (the one Rust already needs on Windows will do).
- `share` is what's sent to each place to make a link and what comes back, `win/web.rs` sends it, `src/app/link.rs` decides when, and `src/app/settings/places.rs` is its page. Keys are locked with Windows' own data protection, in `places.key` beside the settings. The name of the file isn't sent. Only https is used, except for an address in your own house.
- The signatures in the tests of `share/storage.rs` were made with Amazon's own botocore, with a made-up key and a fixed time, so they check ours against theirs.
- `popup` is shared with the other apps: the icon, placing the popup, movement, colours, lines and fonts.
- Reading text is done by Windows itself, on your PC.
- The window is drawn with Direct3D 11 (`popup/src/run.rs` and `d3d.rs`), and the graphics card is let go of 20 seconds after it went away. With OpenGL the driver of some cards keeps about 50 MB in every program for good. After a change to `popup/shaders/egui.hlsl`: `cargo run -p popup --example shaders`, on Windows. `cargo run --release -p popup --example steps` says what the window costs, without showing it.

## Building

Rust 1.95 or newer: `cargo build --release`. The program is `target\release\snap.exe`. `cargo test --workspace` runs the tests, also on Linux.

`SNAP_PICTURES=<folder> SNAP_DESK=<a 1920x1080 png> cargo test pictures -- --ignored` draws every page without a window, on a made-up desktop.

`cargo test the_real_clipboard -- --ignored`, on Windows, tries the real clipboard, and replaces what's on it.

`cargo run --example upload_here` is a small place for pictures on your own PC, to try links without sending anything anywhere.

`SNAP_FILM=<video> cargo test read_back_from -- --ignored` reads a video from elsewhere, what it has to be like is said there. That also works under Wine with GStreamer.

Up to 0.5.5 each frame told by itself when Windows was done with it (`MFCreateTrackedSample`). Now and then that ended the whole program while a video was written: 4 of 24 runs of `film_check` on one PC, in Windows' own `mfmp4srcsnk.dll`. Since 0.6.0 the writer is asked how far it is instead (`one_more` in `mp4.rs`).

On Windows, `cargo run --example film_check` records and cuts without showing anything and says what came of it. With `-- --window` it opens a small window of its own and records that. `-- --handles` counts what's left open after each video.
`cargo run --release --example film_sizes` tells how big videos of made-up frames get and how close they stay to them, for each way to spend the bits.

In the moving picture on the page, the app's own code drew its windows, with made-up content. The desktop, pointer and captions were drawn around them, and some waits are shorter than in real life. It isn't a recording of a screen.

## What's new

`CHANGELOG.md` has every version, newest first. It's written once and used three times: About shows the line below the newest heading,
GitHub's release has the whole entry, and `update.txt` gets its short lines from it.

- The heading is `## 0.0.0 · 1 January 2027`, and the line below it says the main thing in at most 60 characters, without markdown.
- Then what someone notices, a line each, about five at most. New things first.
- Small faults aren't listed one by one: "Bug fixes and improvements" covers them. One gets its own line only if people ran into it, or have to do something.

## New versions

A card above the popup asks once how someone wants them: automatically, only to be told, or not at all. Until there's an answer, and after a
no, GitHub is never asked for anything. The About page has a switch for each, and resetting the settings brings the card back. Someone who
answered in Kit isn't asked again here, and a copy from the Microsoft Store has neither card nor switches. With either switch on it asks
GitHub right away and then once a day, for one small text beside the newest release, `update.txt`. GitHub sees the name Snap and an
address, as with any download, and nothing else.

- `renew/` does the work and has no window code: looking, getting, checking, putting in place. `popup/src/notice.rs` is what's seen: a
  dot on the icon, a badge on the popup's corner, the page it opens, a line in the menu, and the card and switch on the About page.
  Both are the same in every app.
- With "Update automatically" on, a new version is got and put in place by itself, but only while nothing of it can be seen, and not over a
  game or a film. Without internet it tries again later without a word. A version that didn't start isn't tried a second time by itself.
  Kit leaves an app that's running and does this alone, so the two never do it at once.
- Leaving the badge alone changes nothing. **Later** hides it for that version; the menu and the About page still have the update. The
  badge comes back with the next version.
- `update.txt` says the version, the size and the SHA-256 of the program, and is signed (ECDSA, P-256, by Windows' own code). The public
  half of the key is `KEYS` in `renew/src/lib.rs`. The other half is only on the PC that makes the releases, where Windows doesn't give
  it out. Another app's text, an older version, or a text or program with one bit changed is refused before anything is run. Windows'
  virus scanner sees it too.
- The new program is put beside the old one, the settings are copied to `previous`, and the two change names. Forgotten keys and a forgotten list go from there too. If the new one doesn't say
  within a minute that it has started, the old one and its files come back. Otherwise the old one stays as `Snap (previous).exe`.

A release, on the PC with the key:

1. The tag `v0.5.0` makes GitHub test, build and put up a draft, which nobody else sees. The build's log has the SHA-256 of `Snap.exe`.
2. Download `Snap.exe` from the draft and compare: `Get-FileHash Snap.exe` has to say the same as the log.
3. Sign it with the tool there, which writes `update.txt`, and upload that to the draft.
4. Only then publish the draft as the latest release. Apps look at the latest one only, and one without `update.txt` tells nobody anything.

`cargo test -p renew --features renew/trial` runs the whole of it with programs that take each other's place. With that feature
`RENEW_FROM` and `RENEW_KEY` say whom to ask and which key counts; the real program doesn't have it.

## The links in About

Below the version are the app's page on taskbar.cc, its source code and an address to write to (`popup/src/links.rs`, the same file in every app).
The app itself doesn't go online for them: a press hands the address to the browser, or to whatever someone writes mail with. As not every
PC has that, the button then shows the address for a few seconds.

The row below them says what the newest version brought: the first line of `CHANGELOG.md`, which is built into the program. A press
opens the whole list on GitHub. A test holds that the list starts with the version in `Cargo.toml`. While a new version waits, its card
has that place.

## Linux

- `popup/src/linux` is the part all the apps share (the icon, the window, keys, the clipboard, the keyring), and `src/linux.rs` is this app's own. Windows' code is as it was: everything else sits behind `cfg`. Words that differ go through `here(windows, linux)`, and the tests see those of Windows.
- The window goes through X11, also on Wayland: only there may a program put its popup beside the bar. Started once more, the app opens its popup, so any desktop can put it on a key.
- Keys are locked with the desktop's keyring (Secret Service). Without one nothing secret is written.
- `linux/pack.py` makes the `.deb` and the `.tar.gz`, `linux/try.sh` installs one and starts it, and `linux/THIRD-PARTY.txt` lists what's built into the program there.
- A release has a tag of its own, `linux-v` and the version, and is never marked as the latest: that's where the apps on Windows look for theirs. GitHub makes a draft with the text in `linux/news.md`. The link in the README goes to that release, so it changes along.

### New versions on Linux

The card, the switches and the code are the same as on Windows, and so is the key. What's different is in `renew/src/linux`:

- The signed text is in this repository: `linux/new/deb.txt` for the package and `linux/new/tar.txt` for the archive. It's only put there
  once the release is public. Without it nobody is told anything.
- Each text names what it's for, "Snap for Linux" or "Snap for Linux, deb", so none of them goes for the other, for another app or for Windows.
- Unpacked somewhere you may write, Snap swaps its own program, as on Windows. The old one stays beside it as `snap (previous)`.
- The `.deb` is the system's. It brings a small program, `renew-snap`, which the system runs as its administrator through `pkexec`. That
  one trusts nothing it's handed: it checks the signature and the sum once more, takes only this app's package and nothing older than
  what's there, and lets `apt-get` install it. As it can do nothing else, whoever sits at the computer isn't asked for a password
  (`allow_active` in the rule that `linux/pack.py` writes). Anyone else is.
- A copy that came some other way, such as a package somebody else made, has neither card nor switches.
- By itself it only happens while nothing of Snap can be seen, nothing fills the screen, and what was copied here last isn't needed anymore.

A release for Linux: the draft's two files are compared with the build's log and signed, each for its own name:
`sign "Snap for Linux" 0.10.1 Snap-0.10.1-linux.tar.gz` and `sign "Snap for Linux, deb" 0.10.1 Snap-0.10.1.deb`. Publish the release, never as the
latest, and only then commit the two texts to `linux/new`.
