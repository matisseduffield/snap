<p align="center"><img src="docs/banner.webp" alt="Snap: screenshots, videos and GIFs of just the part you want"></p>

<p align="center"><a href="https://github.com/matisseduffield/snap/releases/latest/download/Snap.exe"><img src="docs/download.webp" width="260" alt="Download for Windows"></a><br>
<sub>One small program. No installer, no account. Online only for links and new versions, if you say yes to those.</sub></p>

- **Print Screen,** then drag an area or click a window.
- **Draw on it** first or afterwards: arrows, boxes, text, numbers, blur and more. What you pixelate or blur is really gone, so nobody can work it out again.
- **You choose what happens next:** copied, saved, both, or it asks.
- **Record** a video or a GIF of any part of the screen, with sound if you like, and cut off what you don't need.
- **Scrolling shots** turn a long page into one picture, and any shot can be cropped.
- **Share a link** to a shot, if you like. You choose who keeps it, and it's off until you do.
- **Read the text** in a picture, or pick a colour off the screen.
- **Light.** 6 MB of RAM at rest and one file of 10 MB, written in Rust. ShareX takes 16 MB, and 563 MB on the disk. [How it was measured](https://github.com/matisseduffield/kit/blob/main/docs/notes.md#how-light-they-are)

<p align="center"><img src="docs/moving.webp" width="100%" align="top" alt="Snap moving: drag an area, draw on it, or record it"><img src="docs/taking.webp" width="100%" align="top" alt="Take it: Drag, or click a window"><img src="docs/drawing.webp" width="100%" align="top" alt="Draw on it: Arrows, steps, highlights and blur, before it's even saved"><img src="docs/recording.webp" width="100%" align="top" alt="Record it: A video or a GIF of just that part, with sound if you like"><img src="docs/cutting.webp" width="100%" align="top" alt="Cut it: Drag the ends to what matters. The rest is gone from the file"><img src="docs/cropping.webp" width="100%" align="top" alt="Crop it: What's cut off stays until you're done"></p>

Windows uses Print Screen too. Snap takes it only while it runs, and the keys can be changed in its settings.

Windows may warn the first time, because the program isn't signed: choose **More info**, then **Run anyway**.

**On Linux?** There's a [version for Linux](https://github.com/matisseduffield/snap/releases/tag/linux-v0.10.0) too. It's new: tried on virtual desktops, but not on a real Linux PC yet.

## What's new

[Every version, newest first](CHANGELOG.md).

## Build it yourself

With Rust 1.95 or newer: `cargo build --release`. More in the [notes](docs/notes.md).

## Licence

[MIT](LICENSE). Taking a shot works much like in [ShareX](https://getsharex.com), but none of its code is in here and the two aren't connected. Other people's code is listed in [THIRD-PARTY.txt](THIRD-PARTY.txt).

<br>

<p align="center"><sub><a href="https://taskbar.cc">More small apps for the taskbar</a></sub><br>
<a href="https://github.com/matisseduffield/kit"><img src="https://raw.githubusercontent.com/matisseduffield/kit/main/assets/icon.png" width="48" title="Kit" alt="Kit: gets, updates and backs up all of them"></a>
<a href="https://github.com/matisseduffield/stash"><img src="https://raw.githubusercontent.com/matisseduffield/stash/main/assets/icon.png" width="48" title="Stash" alt="Stash: passwords and codes"></a>
<a href="https://github.com/matisseduffield/charge"><img src="https://raw.githubusercontent.com/matisseduffield/charge/main/assets/icon.png" width="48" title="Charge" alt="Charge: battery levels"></a>
<a href="https://github.com/matisseduffield/mixer"><img src="https://raw.githubusercontent.com/matisseduffield/mixer/main/assets/icon.png" width="48" title="Mixer" alt="Mixer: volume for each app"></a>
<a href="https://github.com/matisseduffield/swap"><img src="https://raw.githubusercontent.com/matisseduffield/swap/main/assets/icon.png" width="48" title="Swap" alt="Swap: Steam accounts"></a>
<a href="https://github.com/matisseduffield/clips"><img src="https://raw.githubusercontent.com/matisseduffield/clips/main/assets/icon.png" width="48" title="Clips" alt="Clips: clipboard history"></a>
<a href="https://github.com/matisseduffield/scenes"><img src="https://raw.githubusercontent.com/matisseduffield/scenes/main/assets/icon.png" width="48" title="Scenes" alt="Scenes: sound, screens and apps"></a>
<a href="https://github.com/matisseduffield/tidy"><img src="https://raw.githubusercontent.com/matisseduffield/tidy/main/assets/icon.png" width="48" title="Tidy" alt="Tidy: drives and startup"></a></p>
