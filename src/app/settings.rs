//! The pages with the settings.

use super::*;
use popup_page::{WAYS, job_look};
use snap::{
    names::{Naming, Sub},
    prefs::{CardClick, Code, Corner, HELP_ALWAYS, HELP_FIRST, IconClick},
};
use panes::Panes;
use window::{EDGE, Section, TOP, nothing, rolled, search_field, title};

mod panes;
mod places;

/// Other words somebody may look for, as few call a setting what it's called here.
fn also(words: &str) -> &'static str {
    match words {
        "Where it goes" => "destination clipboard folder ask output save copy",
        "Draw on it first" => "edit editor annotate mark",
        "Ask where to save" => "save as dialog place",
        "Pin it on top" => "stick float always",
        "Copy its text" => "ocr read words",
        "Copy where it’s saved" => "path address location",
        "Show it in its folder" => "open explorer",
        "Show a small card" => "toast notification popup preview message",
        "Card stays" => "toast notification time duration long seconds",
        "Corner of the card" => "card place position side toast",
        "A click on the card" => "card mouse press toast",
        "Bigger card" => "toast large size",
        "Card during games and films" => "full screen fullscreen notification",
        "Edge around pins" => "border line frame",
        "How solid pins are" => "see through transparent opacity",
        "Wheel makes a pin bigger by" => "mouse scroll zoom resize",
        "Take it when I let go" => "quick capture enter confirm fast",
        "Pick a window by pointing at it" => "detect snap hover",
        "Wait before a shot" => "delay timer countdown seconds",
        "Cover Stash and Swap" => "private password secret black",
        "Magnifying glass" | "Square magnifying glass" | "Dots in the glass" => "magnifier zoom loupe lens pixels",
        "Lines across the screen" => "crosshair cross guide",
        "Position and size" => "info coordinates pixels width height label",
        "Darken the rest" => "dim shade opacity",
        "Pointer in the shot" => "cursor mouse arrow",
        "Bar at the top" => "toolbar tools buttons",
        "Names on the bar" => "tooltips toolbar tips",
        "Short help at the bottom" => "hints tips keys",
        "Stay on one screen" => "monitor display multi",
        "Fixed size" => "resolution exact pixels 1920 x 1080 1280 x 720 1080 x 1080",
        "Number steps with" => "numbers letters",
        "Tool colours and sizes" => "reset draw style default",
        "Where links are made" => "upload share online imgur imgbb catbox cloudflare s3 storage key account custom sharex sxcu",
        "Make a link for each shot" => "upload share online automatically url",
        "Copy the link, not the picture" => "url clipboard upload share",
        "Smaller files for links" => "compress webp size space upload share",
        "Links last" => "expire delete online days upload share",
        "Folder" => "path location place where saved save",
        "Folders inside it" => "subfolder sort date",
        "Named after" => "file name rename pattern",
        "Saved as" => "format type file picture",
        "Quality of a JPG" => "compression jpeg size",
        "Big ones become a JPG" => "file size limit jpeg megabytes over",
        "Size of the picture" => "scale smaller resize",
        "Start with Windows" | "Start when I sign in" => "startup boot sign in automatically",
        "What the PC plays" => "sound audio system speakers desktop",
        "Microphone" => "voice talk audio input",
        "Frames a second" => "fps rate smooth video recording",
        "Quality" => "bitrate compression size video recording",
        "Pointer in recordings" => "cursor mouse arrow video gif",
        "Ring around each click" => "mouse highlight clicks video gif",
        "Wait before recording" => "delay timer countdown seconds",
        "Size of a video" | "Size of a GIF" => "scale smaller resize resolution",
        "Stop by itself after" => "limit length duration minutes maximum",
        "Frames a second in a GIF" => "fps rate smooth",
        "Quality of a GIF" => "colours compression size",
        "Go to the top first" => "scrolling page long start",
        "Stop at a height of" => "scrolling page long limit maximum pixels",
        "A click on the icon" => "tray taskbar mouse",
        "Copies also go to Clips" => "clipboard history private",
        "Sounds" => "volume mute noise audio",
        "Volume" => "sounds loud quiet audio",
        "Shutter when a shot is taken" => "sounds camera click audio",
        "Find shots by their text" => "search ocr read",
        "Copy text as one line" => "ocr line breaks join",
        "Colours as" => "hex rgb hsl code pick",
        "Animations" => "motion movement still",
        "Forget the list, keep the files" => "clear history delete",
        "Reset settings" => "default restore start over",
        "Snap comes first if another app has a key" => "shortcut hotkey sharex conflict",
        _ => "",
    }
}

/// The rows of a group.
struct Rows<'s, 'a> {
    rows: &'s mut panes::Rows<'a>,
    /// What's looked for. Then only the rows with all of these words are there.
    seek: &'s [String],
    /// There's nothing to choose while something else is off.
    off: bool,
}

impl Rows<'_, '_> {
    fn skips(&self, words: &str, more: &str) -> bool {
        if self.seek.is_empty() {
            return false;
        }
        let all = format!("{words} {} {more}", also(words)).to_lowercase();
        !self.seek.iter().all(|word| all.contains(word))
    }

    /// Fainter and out of reach if it's off.
    fn draw<T: Default>(&mut self, inside: impl FnOnce(&mut panes::Rows<'_>) -> T) -> T {
        let mut out = T::default();
        self.rows.out_of_reach(self.off, |rows| out = inside(rows));
        out
    }

    /// Turns it round if it was pressed, and says so.
    fn switch(&mut self, icon: Icon, words: &str, on: &mut bool) -> bool {
        !self.skips(words, "") && self.draw(|rows| rows.switch(icon, words, on))
    }

    /// Takes over which of these was pressed, and says if one was.
    fn choose<T: Copy + PartialEq>(&mut self, icon: Icon, words: &str, all: &[(T, &str)], now: &mut T) -> bool {
        let names: Vec<&str> = all.iter().map(|(_, name)| *name).collect();
        if self.skips(words, &names.join(" ")) {
            return false;
        }
        // Something else can only come from a file that was changed by hand. Then none is lit.
        let on = all.iter().position(|(value, _)| value == now);
        let pressed = self.draw(|rows| rows.choose(icon, words, &names, on));
        if let Some(at) = pressed {
            *now = all[at].0;
        }
        pressed.is_some()
    }

    /// Whether its button was pressed.
    fn button(&mut self, icon: Icon, words: &str, does: &str) -> bool {
        !self.skips(words, does)
            && self.draw(|rows| {
                let place = rows.action(icon, words, button_width(rows.ui(), does, false));
                button(rows.ui(), place, Id::unique(("setting", words)), does, None, Kind::Quiet, true)
            })
    }

    /// Which corner of the screen, each drawn.
    fn corners(&mut self, words: &str, now: &mut Corner) {
        const ALL: [(Corner, Vec2, &str); 4] =
            [(Corner::TopLeft, vec2(-1.0, -1.0), "Top left"), (Corner::TopRight, vec2(1.0, -1.0), "Top right"), (Corner::Left, vec2(-1.0, 1.0), "Bottom left"), (Corner::Right, vec2(1.0, 1.0), "Bottom right")];
        if self.skips(words, &ALL.map(|(_, _, name)| name).join(" ")) {
            return;
        }
        let was = *now;
        let pressed = self.draw(|rows| {
            let row = rows.bare(Icon::Whole, words);
            let (place, ui) = (rows.room(56.0), rows.ui());
            let name = ALL.iter().find(|(corner, ..)| *corner == was).map_or("", |(_, _, name)| name);
            write_to(ui.painter(), row.right_center() - vec2(13.0, 0.0), name, medium(13.5), 120.0, QUIET);
            let place = panes::across(place.with_max_y(place.top() + 48.0), 4);
            let mut pressed = None;
            for (at, (corner, way, name)) in ALL.into_iter().enumerate() {
                let rect = place(at);
                let answer = press(ui, rect, Id::unique(("corner", at)), name);
                let on = motion::turn(ui.ctx(), answer.id.with("on"), corner == was, motion::QUICK);
                let painter = ui.painter();
                painter.rect_filled(rect, round(9.0), Color32::from_rgb(0x2A, 0x2E, 0x31).lerp_to_gamma(Color32::from_rgb(0x1F, 0x2B, 0x40), on));
                glow(painter, rect, 9.0, 10, near(ui.ctx(), &answer) * (1.0 - on));
                painter.rect_stroke(rect, round(9.0), Stroke::new(1.5, BLUE.gamma_multiply(on)), egui::StrokeKind::Inside);
                focused(painter, rect, 9.0, &answer);
                let ink = QUIET.lerp_to_gamma(TEXT, on);
                let screen = Rect::from_center_size(rect.center(), vec2(42.0, 27.0));
                painter.rect_stroke(screen, round(4.0), Stroke::new(1.5, ink.gamma_multiply(0.75)), egui::StrokeKind::Inside);
                painter.rect_filled(Rect::from_center_size(screen.center() + vec2(way.x * 11.0, way.y * 5.5), vec2(13.0, 9.0)), round(2.0), ink.lerp_to_gamma(BLUE, on));
                if answer.clicked() {
                    pressed = Some(corner);
                }
            }
            pressed
        });
        *now = pressed.unwrap_or(was);
    }

    /// How loud the sounds are. Gives back what it was let go at, and whether to let them be heard.
    fn volume(&mut self, words: &str, now: u8) -> (Option<u8>, bool) {
        if self.skips(words, "Play") {
            return (None, false);
        }
        let off = self.off;
        self.draw(|rows| {
            let (rect, ui) = (rows.bare(Icon::Sliders, words), rows.ui());
            let heard = icon_button(ui, rect.right_center() - vec2(26.0, 0.0), 26.0, Icon::Play, "Play").clicked() && !off;
            let right = rect.right() - 44.0;
            let left = (rect.left() + 104.0).max(right - 240.0);
            let (to, let_go) = slider(ui, Rect::from_min_max(pos2(left, rect.center().y - 15.0), pos2(right, rect.center().y + 15.0)), Id::unique("volume"), words, now);
            (let_go.then_some(to), heard)
        })
    }

    /// Only says which key does it.
    fn says(&mut self, icon: Icon, words: &str, keys: &[&str]) {
        if !self.skips(words, &format!("shortcut hotkey {}", keys.join(" "))) {
            let rect = self.rows.bare(icon, words);
            panes::keys(self.rows.ui().painter(), rect.right_center() - vec2(13.0, 0.0), &keys.join(" + "), TEXT);
        }
    }
}

/// Where the caps of a key go when they end there, and how wide each of them is.
fn caps_place(painter: &Painter, end: Pos2, keys: &[String]) -> (Rect, Vec<f32>) {
    let sizes: Vec<f32> = keys.iter().map(|cap| (layout(painter, cap, bold(12.5), 200.0, TEXT).size().x.ceil() + 18.0).max(28.0)).collect();
    let wide = sizes.iter().sum::<f32>() + 5.0 * (sizes.len() - 1) as f32;
    (Rect::from_min_size(end - vec2(wide, 14.0), vec2(wide, 28.0)), sizes)
}

/// Draws them. `lit` is how much they're pointed at.
fn caps(painter: &Painter, place: Rect, keys: &[String], sizes: &[f32], lit: f32) {
    let mut left = place.left();
    for (cap, size) in keys.iter().zip(sizes) {
        let rect = Rect::from_min_size(pos2(left, place.top()), vec2(*size, place.height()));
        left += size + 5.0;
        painter.rect_filled(rect.translate(vec2(0.0, 1.5)), round(7.0), Color32::from_black_alpha(120));
        painter.rect_filled(rect, round(7.0), RAISED.lerp_to_gamma(Color32::from_rgb(0x4A, 0x50, 0x54), lit));
        write_mid(painter, rect.center(), cap, bold(12.5), *size, TEXT);
    }
}

/// Where the groups go: next to each other on a page, or all of a section's rows in one while something's looked for.
enum Sheet<'s, 'a> {
    Page(&'s mut Panes<'a>),
    Found(&'s mut panes::Rows<'a>),
}

struct Stack<'s, 'a> {
    ui: &'s egui::Ui,
    sheet: Sheet<'s, 'a>,
    seek: &'s [String],
}

impl Stack<'_, '_> {
    fn found(&self) -> bool {
        matches!(self.sheet, Sheet::Found(_))
    }

    /// Room as wide as the page. Only a page has that.
    fn place(&mut self, high: f32) -> Rect {
        if let Sheet::Page(panes) = &mut self.sheet { panes.room(high) } else { Rect::NOTHING }
    }

    fn left(&mut self, name: &str, each: impl FnOnce(&mut Rows)) {
        match &mut self.sheet {
            Sheet::Page(panes) => panes.left(name, |rows| each(&mut Rows { rows, seek: self.seek, off: false })),
            Sheet::Found(rows) => each(&mut Rows { rows, seek: self.seek, off: false }),
        }
    }

    fn right(&mut self, name: &str, each: impl FnOnce(&mut Rows)) {
        match &mut self.sheet {
            Sheet::Page(panes) => panes.right(name, |rows| each(&mut Rows { rows, seek: self.seek, off: false })),
            Sheet::Found(rows) => each(&mut Rows { rows, seek: self.seek, off: false }),
        }
    }

    fn whole(&mut self, name: &str, each: impl FnOnce(&mut Rows)) {
        match &mut self.sheet {
            Sheet::Page(panes) => panes.whole(name, |rows| each(&mut Rows { rows, seek: self.seek, off: false })),
            Sheet::Found(rows) => each(&mut Rows { rows, seek: self.seek, off: false }),
        }
    }
}

/// A group of tiles, one of which counts. Gives back what was pressed.
fn tiles<T: Copy + PartialEq, const N: usize>(stack: &mut Stack, caption: &str, all: [(T, Icon, &str); N], now: Option<T>) -> Option<T> {
    tiles_with(stack, caption, all, now, None)
}

/// The same with a small tick on the one that's in use, which may be another than the one that's looked at.
fn tiles_with<T: Copy + PartialEq, const N: usize>(stack: &mut Stack, caption: &str, all: [(T, Icon, &str); N], now: Option<T>, used: Option<T>) -> Option<T> {
    const HIGH: f32 = 78.0;
    let mut pressed = None;
    stack.whole(caption, |rows| {
        let (room, ui) = (rows.rows.room(HIGH + if caption.is_empty() { 14.0 } else { 7.0 }), rows.rows.ui());
        let top = room.top() + if caption.is_empty() { 7.0 } else { 0.0 };
        let place = panes::across(Rect::from_min_max(pos2(room.left(), top), pos2(room.right(), top + HIGH)), N);
        for (at, (value, icon, words)) in all.into_iter().enumerate() {
            let rect = place(at);
            let (clicked, on) = panes::picture(ui, rect, words, now == Some(value));
            let painter = ui.painter();
            draw(painter, rect.center() - vec2(0.0, 11.0), icon, 25.0, 1.5, ICON.lerp_to_gamma(TEXT, on));
            let there = motion::turn(ui.ctx(), Id::unique(("used", words)), used == Some(value), motion::QUICK);
            if there > 0.0 {
                let spot = rect.right_top() + vec2(-15.0, 15.0);
                painter.circle_filled(spot, 8.0 * (0.7 + 0.3 * there), GREEN.gamma_multiply(there));
                draw(painter, spot, Icon::Tick, 10.0, 2.4, Color32::WHITE.gamma_multiply(there));
            }
            if clicked {
                pressed = Some(value);
            }
        }
    });
    pressed
}

const PAGES: [(Section, &str); 7] =
    [(Section::Capture, "Taking a shot"), (Section::Record, "Recording"), (Section::After, "After a shot"), (Section::Link, "Link to share"), (Section::Files, "Files"), (Section::Keys, "Keys"), (Section::General, "General")];

impl App {
    pub(super) fn settings_page(&mut self, ui: &egui::Ui, room: Rect, section: Section) {
        let ctx = ui.ctx().clone();
        let before = self.prefs.clone();
        // While a key is being chosen, what's pressed isn't looked for.
        let Some(panel) = &mut self.panel else { return };
        // Nor is what's typed into a field of the page.
        let asking = self.asking.is_some() || std::mem::take(&mut panel.typing);
        let search = search_field(ui, room, panel, "Find a setting", !asking).to_lowercase();
        let seek: Vec<String> = search.split_whitespace().map(str::to_owned).collect();
        title(ui, room, if seek.is_empty() { PAGES.iter().find(|(page, _)| *page == section).map_or("", |(_, words)| words) } else { "Found" });
        let list = Rect::from_min_max(pos2(room.left(), TOP), pos2(room.right(), room.bottom() - EDGE));
        // How high it is was seen when it was last drawn.
        let all = panel.tall;
        let at = roll(ui, rolled(), &mut panel.scroll, list, all, panes::ROW);
        let inside = part(ui, list);
        // It comes up to its place.
        let start = list.top() - at + motion::near(&ctx, 16.0 * (1.0 - enter(self.entering, 0)));
        let mut panes = Panes::new(&inside, list, start);
        if seek.is_empty() {
            self.one_page(&mut Stack { ui: &inside, sheet: Sheet::Page(&mut panes), seek: &seek }, section);
        } else {
            for (section, words) in PAGES {
                panes.whole(words, |rows| self.one_page(&mut Stack { ui: &inside, sheet: Sheet::Found(rows), seek: &seek }, section));
            }
            if panes.bottom() < start {
                nothing(ui, room);
            }
        }
        let tall = (panes.bottom() - start).max(0.0);
        if let Some(panel) = &mut self.panel
            && panel.tall != tall
        {
            panel.tall = tall;
            ctx.request_repaint();
        }
        // Beside the cards, so not a part of the list.
        scroll_bar(ui.painter(), list.translate(vec2(12.0, 0.0)), all, at);
        if self.prefs != before {
            self.sound(Sound::Tick);
            self.keep_prefs();
        }
    }

    fn one_page(&mut self, stack: &mut Stack, section: Section) {
        match section {
            Section::After => self.after_page(stack),
            Section::Capture => self.capture_page(stack),
            Section::Record => self.record_page(stack),
            Section::Link => self.link_page(stack),
            Section::Files => self.files_page(stack),
            Section::Keys => self.keys_page(stack),
            _ => self.general_page(stack),
        }
    }

    // ------------------------------------------------------------ after a shot

    fn after_page(&mut self, stack: &mut Stack) {
        if stack.found() {
            stack.whole("", |rows| {
                let mut way = self.prefs.way();
                if rows.choose(Icon::Zap, "Where it goes", &WAYS.map(|(way, _, words)| (Some(way), words)), &mut way)
                    && let Some(way) = way
                {
                    self.prefs.go(way);
                }
            });
        } else {
            if let Some(way) = tiles(stack, "", WAYS, self.prefs.way()) {
                self.prefs.go(way);
            }
        }
        stack.left("And also", |rows| {
            for task in [Task::Draw, Task::SaveAs, Task::Pin, Task::Words, Task::Path, Task::Show] {
                let icon = cover::task_look(task);
                let mut on = self.prefs.does(task);
                if rows.switch(icon, task.name(), &mut on) {
                    self.prefs.flip(task);
                }
            }
        });
        stack.right("The small card", |rows| {
            // It's how Snap asks, so then it's always there.
            let asks = self.prefs.asks();
            rows.off = asks;
            let mut on = asks || self.prefs.does(Task::Card);
            if rows.switch(Icon::Card, Task::Card.name(), &mut on) {
                self.prefs.flip(Task::Card);
            }
            rows.off = !on;
            rows.choose(Icon::Clock, "Card stays", &[(2, "2 s"), (3, "3 s"), (5, "5 s"), (10, "10 s"), (0, "Until closed")], &mut self.prefs.card_stays);
            rows.corners("Corner of the card", &mut self.prefs.corner);
            rows.choose(Icon::Mouse, "A click on the card", &[(CardClick::Draw, "Draws"), (CardClick::Open, "Opens"), (CardClick::Folder, "Folder"), (CardClick::Copy, "Copies"), (CardClick::Nothing, "Nothing")], &mut self.prefs.card_click);
            rows.switch(Icon::Whole, "Bigger card", &mut self.prefs.card_big);
            rows.switch(Icon::Screen, "Card during games and films", &mut self.prefs.card_in_games);
        });
        stack.left("Pins", |rows| {
            rows.switch(Icon::Square, "Edge around pins", &mut self.prefs.pin_edge);
            rows.switch(Icon::Shade, "Shadow under pins", &mut self.prefs.pin_shadow);
            rows.choose(Icon::Contrast, "How solid pins are", &[(100, "100%"), (85, "85%"), (70, "70%"), (50, "50%")], &mut self.prefs.pin_solid);
            rows.choose(Icon::Mouse, "Wheel makes a pin bigger by", &[(5, "5%"), (10, "10%"), (25, "25%")], &mut self.prefs.pin_step);
        });
    }

    // ------------------------------------------------------------ taking a shot

    fn capture_page(&mut self, stack: &mut Stack) {
        if !stack.found() {
            let rect = stack.place(168.0);
            self.little_screen(stack.ui, rect);
        }
        stack.left("What you see", |rows| {
            rows.switch(Icon::Lens, "Magnifying glass", &mut self.prefs.lens);
            rows.switch(Icon::Cross2, "Lines across the screen", &mut self.prefs.cross);
            rows.switch(Icon::Hash, "Position and size", &mut self.prefs.info);
            rows.choose(Icon::Contrast, "Darken the rest", &[(0, "Off"), (10, "10%"), (20, "20%"), (40, "40%"), (60, "60%")], &mut self.prefs.dim);
        });
        stack.right("How it’s taken", |rows| {
            rows.switch(Icon::Zap, "Take it when I let go", &mut self.prefs.quick);
            rows.switch(Icon::Window, "Pick a window by pointing at it", &mut self.prefs.windows);
            rows.choose(Icon::Timer, "Wait before a shot", &[(0, "Off"), (1, "1 s"), (3, "3 s"), (5, "5 s"), (10, "10 s")], &mut self.prefs.delay);
        });
        stack.right("What’s on it", |rows| {
            rows.switch(Icon::Pointer, "Pointer in the shot", &mut self.prefs.pointer);
            rows.switch(Icon::Hidden, "Cover Stash and Swap", &mut self.prefs.hide_secrets);
        });
        stack.right("The bar", |rows| {
            rows.switch(Icon::Card, "Bar at the top", &mut self.prefs.bar);
            rows.switch(Icon::Tag, "Names on the bar", &mut self.prefs.tips);
            // While they're being counted down it's still the first few.
            let mut help = self.prefs.help.min(1).max(if self.prefs.help == HELP_ALWAYS { 2 } else { 0 });
            if rows.choose(Icon::Info, "Short help at the bottom", &[(0, "Off"), (1, "First few shots"), (2, "Always")], &mut help) {
                self.prefs.help = [0, HELP_FIRST, HELP_ALWAYS][usize::from(help)];
            }
            rows.choose(Icon::Step, "Number steps with", &[(false, "1, 2, 3"), (true, "A, B, C")], &mut self.prefs.letter_steps);
            if rows.button(Icon::Palette, "Tool colours and sizes", "Reset") {
                self.prefs.styles.clear();
                self.say("As they came");
            }
        });
        stack.left("The glass", |rows| {
            rows.off = !self.prefs.lens;
            rows.switch(Icon::Square, "Square magnifying glass", &mut self.prefs.lens_square);
            // The wheel may have left it between two of these, and then the nearest one is lit.
            let mut near = match self.prefs.lens_dots { ..=12 => 9, 13..=18 => 15, 19..=26 => 21, _ => 31 };
            if rows.choose(Icon::Lens, "Dots in the glass", &[(9, "9"), (15, "15"), (21, "21"), (31, "31")], &mut near) {
                self.prefs.lens_dots = near;
            }
        });
        stack.left("The area", |rows| {
            rows.switch(Icon::Screen, "Stay on one screen", &mut self.prefs.one_screen);
            rows.choose(
                Icon::Crop,
                "Fixed size",
                &[(None, "Off"), (Some((1920, 1080)), "1080p"), (Some((1280, 720)), "720p"), (Some((1080, 1080)), "Square")],
                &mut self.prefs.fixed,
            );
        });
    }

    // ------------------------------------------------------------ recording

    fn record_page(&mut self, stack: &mut Stack) {
        if !stack.found() {
            let rect = stack.place(168.0);
            self.little_film(stack.ui, rect);
        }
        stack.left("What’s recorded", |rows| {
            rows.switch(Icon::Speaker, "What the PC plays", &mut self.prefs.film_sound);
            rows.switch(Icon::Mic, "Microphone", &mut self.prefs.film_mic);
            rows.switch(Icon::Pointer, "Pointer in recordings", &mut self.prefs.film_pointer);
            rows.off = !self.prefs.film_pointer;
            rows.switch(Icon::Clicks, "Ring around each click", &mut self.prefs.film_clicks);
            rows.off = false;
            rows.choose(Icon::Timer, "Wait before recording", &[(0, "Off"), (3, "3 s"), (5, "5 s"), (10, "10 s")], &mut self.prefs.film_wait);
        });
        const SIZES: [(u32, &str); 4] = [(100, "100%"), (75, "75%"), (50, "50%"), (25, "25%")];
        stack.right("Video", |rows| {
            rows.choose(Icon::Cam, "Frames a second", &[(15, "15"), (30, "30"), (60, "60"), (120, "120")], &mut self.prefs.film_rate);
            rows.choose(Icon::Contrast, "Quality", &[(40, "Small file"), (70, "Good"), (95, "Best")], &mut self.prefs.film_quality);
            rows.choose(Icon::Whole, "Size of a video", &SIZES, &mut self.prefs.film_scale);
            rows.choose(Icon::Clock, "Stop by itself after", &[(0, "Never"), (1, "1 min"), (5, "5 min"), (15, "15 min"), (60, "1 hour")], &mut self.prefs.film_most);
        });
        stack.right("GIF", |rows| {
            rows.choose(Icon::Gif, "Frames a second in a GIF", &[(10, "10"), (15, "15"), (20, "20"), (30, "30")], &mut self.prefs.gif_rate);
            rows.choose(Icon::Palette, "Quality of a GIF", &[(40, "Small file"), (80, "Good"), (100, "Best")], &mut self.prefs.gif_quality);
            rows.choose(Icon::Whole, "Size of a GIF", &SIZES, &mut self.prefs.gif_scale);
        });
        stack.left("Scrolling shots", |rows| {
            rows.switch(Icon::Up, "Go to the top first", &mut self.prefs.scroll_top);
            rows.choose(Icon::Tall, "Stop at a height of", &[(10_000, "10,000"), (20_000, "20,000"), (40_000, "40,000")], &mut self.prefs.scroll_most);
        });
    }

    /// What the screen looks like while a shot is taken, with these settings.
    fn little_screen(&self, ui: &egui::Ui, rect: Rect) {
        let (ctx, prefs) = (ui.ctx(), &self.prefs);
        let shown = |name: &'static str, on: bool| motion::turn(ctx, Id::unique(("little", name)), on, motion::QUICK);
        let azure = Color32::from_rgb(0x09, 0xAA, 0xFF);
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        coloured(&painter, rect, 13.0, VIOLET);
        // Two windows.
        let bars = |sheet: Rect, back: Color32, ink: Color32, wide: [f32; 3]| {
            painter.rect_filled(sheet, round(7.0), back);
            for (at, wide) in wide.into_iter().enumerate() {
                painter.rect_filled(Rect::from_min_size(sheet.min + vec2(14.0, 18.0 + at as f32 * 15.0), vec2(wide, 6.0)), round(3.0), ink);
            }
        };
        let page = Rect::from_min_max(rect.min + vec2(86.0, 44.0), pos2(rect.left() + 392.0, rect.bottom() + 12.0));
        bars(page, Color32::from_rgb(0xEC, 0xEE, 0xF1), Color32::from_rgb(0xC3, 0xC9, 0xD0), [96.0, 70.0, 84.0]);
        for (at, colour) in [SKY, TEAL, ORANGE].into_iter().enumerate() {
            painter.rect_filled(Rect::from_min_size(page.min + vec2(130.0 + at as f32 * 56.0, 18.0), vec2(48.0, 58.0)), round(6.0), colour);
        }
        bars(Rect::from_min_size(rect.min + vec2(430.0, 58.0), vec2(126.0, 84.0)), Color32::from_rgb(0x24, 0x27, 0x2B), Color32::from_rgb(0x5A, 0x60, 0x66), [70.0, 88.0, 52.0]);
        // The area that's being dragged out, and the rest darker.
        let area = Rect::from_min_max(page.min + vec2(118.0, 10.0), page.min + vec2(248.0, 84.0));
        let dark = motion::follow(ctx, Id::unique("little dark"), prefs.dim as f32, motion::QUICK);
        let shade = Color32::from_black_alpha((dark * 2.55) as u8);
        let (left, right) = (Rect::from_min_max(rect.min, pos2(area.left(), rect.bottom())), Rect::from_min_max(pos2(area.right(), rect.top()), rect.max));
        painter.rect_filled(left, egui::CornerRadius { nw: 13, sw: 13, ne: 0, se: 0 }, shade);
        painter.rect_filled(right, egui::CornerRadius { nw: 0, sw: 0, ne: 13, se: 13 }, shade);
        painter.rect_filled(Rect::from_min_max(pos2(area.left(), rect.top()), area.right_top()), 0.0, shade);
        painter.rect_filled(Rect::from_min_max(area.left_bottom(), pos2(area.right(), rect.bottom())), 0.0, shade);
        let edge = [area.left_top(), area.right_top(), area.right_bottom(), area.left_bottom(), area.left_top()].map(|at| at + vec2(0.5, 0.5));
        painter.add(egui::Shape::line(edge.to_vec(), Stroke::new(1.0, Color32::from_rgb(0x11, 0x11, 0x11))));
        painter.extend(egui::Shape::dashed_line(&edge, Stroke::new(1.0, azure), 5.0, 5.0));
        let corner = area.right_bottom() + vec2(0.5, 0.5);
        let there = shown("cross", prefs.cross);
        if there > 0.0 {
            for ends in [[pos2(rect.left(), corner.y), pos2(rect.right(), corner.y)], [pos2(corner.x, rect.top()), pos2(corner.x, rect.bottom())]] {
                painter.extend(egui::Shape::dashed_line(&ends, Stroke::new(1.0, Color32::WHITE.gamma_multiply(0.8 * there)), 4.0, 4.0));
            }
        }
        let there = shown("info", prefs.info);
        if there > 0.0 {
            let chip = Rect::from_min_size(area.left_bottom() + vec2(0.0, 6.0), vec2(82.0, 19.0));
            painter.rect_filled(chip, round(4.0), Color32::from_rgb(0x27, 0x27, 0x27).gamma_multiply(there));
            write_mid(&painter, chip.center(), "W: 640 H: 360", bold(10.0), 90.0, TEXT.gamma_multiply(there));
        }
        let there = shown("lens", prefs.lens);
        if there > 0.0 {
            let size = 56.0 * (0.8 + 0.2 * there);
            let glass = Rect::from_center_size(corner + vec2(42.0, 4.0), Vec2::splat(size));
            let square = shown("square", prefs.lens_square);
            let radius = egui::lerp(size / 2.0..=4.0, square);
            painter.rect_filled(glass, round(radius), Color32::from_rgb(0xF4, 0xF6, 0xF8).gamma_multiply(there));
            // Fewer dots across are bigger ones.
            let many = match prefs.lens_dots { ..=11 => 5, 12..=17 => 7, 18..=25 => 9, _ => 13 };
            let line = Stroke::new(1.0, Color32::from_black_alpha((52.0 * there) as u8));
            for i in 1..many {
                let by = size * i as f32 / many as f32;
                let across = by - size / 2.0;
                let long = egui::lerp((size * size / 4.0 - across * across).max(0.0).sqrt()..=size / 2.0, square);
                painter.vline(glass.left() + by, glass.center().y - long..=glass.center().y + long, line);
                painter.hline(glass.center().x - long..=glass.center().x + long, glass.top() + by, line);
            }
            let dot = size / many as f32;
            painter.rect_stroke(Rect::from_center_size(glass.center(), Vec2::splat(dot)), 0.0, Stroke::new(1.5, azure.gamma_multiply(there)), egui::StrokeKind::Middle);
            painter.rect_stroke(glass, round(radius), Stroke::new(1.0, Color32::from_rgb(0x29, 0x29, 0x29).gamma_multiply(there)), egui::StrokeKind::Outside);
        }
        let there = shown("pointer", prefs.pointer);
        if there > 0.0 {
            // The one that's in the picture itself.
            draw(&painter, rect.min + vec2(502.0, 124.0), Icon::Pointer, 15.0, 1.8, Color32::WHITE.gamma_multiply(there));
        }
        let there = shown("bar", prefs.bar);
        if there > 0.0 {
            let wide = 15.0 * 14.0 + 6.0;
            let bar = Rect::from_min_size(pos2((rect.center().x - wide / 2.0).round(), rect.top() - 20.0 * (1.0 - there)), vec2(wide, 20.0));
            painter.rect_filled(bar, egui::CornerRadius { nw: 0, ne: 0, sw: 4, se: 4 }, Color32::from_rgb(0x22, 0x22, 0x22));
            for i in 0..15 {
                let key = Rect::from_min_size(bar.min + vec2(4.0 + i as f32 * 14.0, 4.0), Vec2::splat(12.0));
                painter.rect_filled(key, round(2.0), if i == 0 { azure } else { Color32::from_rgb(0x3E, 0x3E, 0x3E) });
            }
        }
    }

    // ------------------------------------------------------------ files

    fn files_page(&mut self, stack: &mut Stack) {
        let folder = self.shots_folder();
        // The end of it says more than its beginning.
        let short = |path: &Path| {
            let parts: Vec<String> = path.iter().map(|part| part.to_string_lossy().into_owned()).collect();
            parts[parts.len().saturating_sub(3)..].join("  ›  ")
        };
        if stack.found() {
            stack.whole("", |rows| {
                if rows.button(Icon::Folder, "Folder", "Change") {
                    self.aside(move |machine| News::Folder(machine.ask_folder(&folder)));
                }
            });
        } else {
            let rect = stack.place(74.0);
            let ui = stack.ui;
            card(ui.painter(), rect);
            sign(ui.painter(), rect.left_center() + vec2(37.0, 0.0), Icon::Photo, 26.0, ICON);
            let mut end = rect.right_center() - vec2(16.0, 0.0);
            for (words, changes) in [("Open", false), ("Change", true)] {
                let wide = button_width(ui, words, false);
                let place = Rect::from_min_size(end - vec2(wide, 15.0), vec2(wide, 30.0));
                end.x -= wide + 8.0;
                if !button(ui, place, Id::unique(("folder", words)), words, None, Kind::Quiet, true) {
                    continue;
                }
                if changes {
                    let folder = folder.clone();
                    self.aside(move |machine| News::Folder(machine.ask_folder(&folder)));
                } else {
                    self.open_folder();
                }
            }
            // What the next one would be called, and where it would go.
            let when = self.machine.when();
            let ending = if self.prefs.format == Format::Png { "png" } else { "jpg" };
            let name = format!("{}.{ending}", names::name(self.prefs.naming, when, "Browser", self.prefs.number, 0x5EED_CAFE));
            let left = rect.left() + 72.0;
            let wide = end.x - left - 8.0;
            write(ui.painter(), pos2(left, rect.center().y - 10.0), &name, bold(14.0), wide, TEXT);
            write(ui.painter(), pos2(left, rect.center().y + 11.0), &short(&names::folder(&folder, self.prefs.sub, when, "Browser")), medium(12.5), wide, QUIET);
        }
        stack.left("Folder and name", |rows| {
            rows.choose(Icon::Calendar, "Folders inside it", &[(Sub::None, "None"), (Sub::Month, "By month"), (Sub::Day, "By day"), (Sub::App, "By app")], &mut self.prefs.sub);
            rows.choose(Icon::Tag, "Named after", &[(Naming::Date, "Date"), (Naming::App, "App"), (Naming::Number, "Number"), (Naming::Random, "Random")], &mut self.prefs.naming);
            rows.off = self.prefs.naming != Naming::Number;
            if rows.button(Icon::Hash, &format!("Next number is {}", self.prefs.number), "Start at 1") {
                self.prefs.number = 1;
            }
        });
        stack.right("Picture", |rows| {
            rows.choose(Icon::Photo, "Saved as", &[(Format::Png, "PNG"), (Format::Jpg, "JPG")], &mut self.prefs.format);
            rows.off = self.prefs.format == Format::Jpg;
            rows.choose(Icon::File, "Big ones become a JPG", &[(0, "Never"), (2, "2 MB"), (5, "5 MB"), (10, "10 MB")], &mut self.prefs.jpg_over);
            rows.off = self.prefs.format == Format::Png && self.prefs.jpg_over == 0;
            rows.choose(Icon::Sparkles, "Quality of a JPG", &[(70, "70%"), (80, "80%"), (90, "90%"), (100, "100%")], &mut self.prefs.quality);
            rows.off = false;
            rows.choose(Icon::Whole, "Size of the picture", &[(100, "100%"), (75, "75%"), (50, "50%")], &mut self.prefs.scale);
        });
    }

    // ------------------------------------------------------------ keys

    fn keys_page(&mut self, stack: &mut Stack) {
        let ctx = stack.ui.ctx();
        stack.whole("Everywhere", |rows| {
            for job in Job::ALL {
                if rows.skips(job.name(), "shortcut hotkey key") {
                    continue;
                }
                let icon = job_look(job).0;
                let row = rows.rows.bare(icon, job.name());
                let (ui, mut end) = (rows.rows.ui(), row.right_center() - vec2(13.0, 0.0));
                let id = Id::unique(("key", job));
                if self.asking.is_some_and(|(asked, _)| asked == job) {
                    let wide = 178.0;
                    let rect = Rect::from_min_size(end - vec2(wide, 15.0), vec2(wide, 30.0));
                    ui.painter().rect(rect, round(9.0), BLUE.gamma_multiply(0.18), Stroke::new(1.5, BLUE), egui::StrokeKind::Inside);
                    write_mid(ui.painter(), rect.center(), "Press the keys", bold(13.0), wide, TEXT);
                    continue;
                }
                let small = |middle: Pos2, icon: Icon, says: &str| {
                    let spot = Rect::from_center_size(middle, Vec2::splat(26.0));
                    let answer = press(ui, spot, id.with(says), says);
                    let lit = near(ctx, &answer);
                    glow(ui.painter(), spot, 8.0, 22, lit);
                    focused(ui.painter(), spot, 8.0, &answer);
                    draw(ui.painter(), spot.center(), icon, 13.0, 1.6, QUIET.lerp_to_gamma(TEXT, lit));
                    answer.clicked()
                };
                let all = self.prefs.keys_of(job);
                // It takes away the last one.
                if !all.is_empty() && small(end - vec2(10.0, 0.0), Icon::Cross, "No key") {
                    self.prefs.set_key(job, all.len() - 1, None);
                    self.hear();
                    continue;
                }
                end.x -= 30.0;
                let mut wanted = None;
                for (which, key) in all.iter().enumerate().rev() {
                    let keys = key.caps();
                    let (place, sizes) = caps_place(ui.painter(), end, &keys);
                    let answer = press(ui, place, id.with(which), job.name());
                    caps(ui.painter(), place, &keys, &sizes, near(ctx, &answer));
                    focused(ui.painter(), place.expand(3.0), 9.0, &answer);
                    if answer.clicked() {
                        wanted = Some(which);
                    }
                    end.x = place.left() - 10.0;
                    if which > 0 {
                        end.x = write_to(ui.painter(), end, "or", medium(12.5), 30.0, QUIET).left() - 10.0;
                    }
                }
                if all.is_empty() {
                    let (place, _) = caps_place(ui.painter(), end, &["Set".into()]);
                    let answer = press(ui, place, id, job.name());
                    let lit = near(ctx, &answer);
                    ui.painter().rect_stroke(place, round(7.0), Stroke::new(1.0, white(34).lerp_to_gamma(white(110), lit)), egui::StrokeKind::Inside);
                    write_mid(ui.painter(), place.center(), "Set", bold(12.5), place.width(), QUIET.lerp_to_gamma(TEXT, lit));
                    focused(ui.painter(), place.expand(3.0), 9.0, &answer);
                    if answer.clicked() {
                        wanted = Some(0);
                    }
                } else if all.len() == 1 {
                    if small(end - vec2(8.0, 0.0), Icon::Plus, "Another key") {
                        wanted = Some(1);
                    }
                    end.x -= 26.0;
                }
                if all.iter().any(|key| self.heard.get(key) == Some(&Heard::Taken)) {
                    write_to(ui.painter(), pos2(end.x - 4.0, row.center().y), "Another app has it", medium(12.5), 150.0, AMBER);
                }
                if let Some(which) = wanted {
                    // Its own keys would be heard while they're being chosen.
                    self.asking = Some((job, which));
                    self.machine.hear(Vec::new(), false, Arc::new(|_| {}));
                    self.aside(move |machine| News::Pressed(job, which, machine.next_key()));
                }
            }
            // Nobody can come first on Linux: a key belongs to whoever asked for it first.
            let first = popup::here("Snap comes first if another app has a key", "");
            if !first.is_empty() && rows.switch(Icon::Keys, first, &mut self.prefs.before_others) {
                self.hear();
            }
        });
        stack.left("While you take a shot", |rows| {
            rows.says(Icon::Area, "Draw, or back to the area", &["Tab"]);
            rows.says(Icon::Tick, "Take what’s pointed at", &["Enter"]);
            rows.says(Icon::Whole, "Take everything", &["Space"]);
            rows.says(Icon::Screen, "Take one screen", &["1", "2", "3"]);
        });
        stack.right("More keys", |rows| {
            rows.says(Icon::Move, "Move the pointer one dot", &["Arrows"]);
            rows.says(Icon::Undo, "Undo", &["Ctrl", "Z"]);
            rows.says(Icon::Hidden, "Hide the bar", &["Ctrl", "H"]);
            rows.says(Icon::Cross, "Close", &["Esc"]);
        });
    }

    // ------------------------------------------------------------ general

    fn general_page(&mut self, stack: &mut Stack) {
        const CLICKS: [(IconClick, Icon, &str); 3] =
            [(IconClick::Popup, Icon::Card, "Opens the popup"), (IconClick::Area, Icon::Area, "Takes an area"), (IconClick::Shots, Icon::Photos, "Shows my shots")];
        if stack.found() {
            stack.whole("", |rows| {
                _ = rows.choose(Icon::Mouse, "A click on the icon", &[(IconClick::Popup, "Popup"), (IconClick::Area, "Area"), (IconClick::Shots, "Shots")], &mut self.prefs.icon_click);
            });
        } else if let Some(click) = tiles(stack, "A click on the icon", CLICKS, Some(self.prefs.icon_click)) {
            self.prefs.icon_click = click;
        }
        stack.left("Snap itself", |rows| {
            let mut along = self.along;
            if rows.switch(if cfg!(windows) { Icon::Windows } else { Icon::Power }, popup::here("Start with Windows", "Start when I sign in"), &mut along) {
                self.flip_along();
            }
            rows.switch(Icon::Copy, "Copies also go to Clips", &mut self.prefs.to_clips);
            let mut moves = !self.prefs.still;
            if rows.switch(Icon::Video, "Animations", &mut moves) {
                self.prefs.still = !moves;
                motion::settle(self.prefs.still);
            }
        });
        stack.right("What you hear", |rows| {
            let mut on = self.prefs.sounds > 0;
            if rows.switch(Icon::Speaker, "Sounds", &mut on) {
                // All of them, and the shutter can be left on by itself.
                (self.prefs.sounds, self.prefs.shutter) = (if on { self.prefs.loud.clamp(5, 100) } else { 0 }, on);
            }
            rows.switch(Icon::Photo, "Shutter when a shot is taken", &mut self.prefs.shutter);
            rows.off = !on && !self.prefs.shutter;
            let (volume, heard) = rows.volume("Volume", self.prefs.loud);
            if let Some(volume) = volume {
                self.prefs.loud = volume;
                if on {
                    self.prefs.sounds = volume;
                }
            }
            if heard {
                Sound::play_in_turn(if on { &[Sound::Shot, Sound::Copy, Sound::Pin, Sound::Gone, Sound::Done] } else { &[Sound::Shot] }, self.prefs.loud);
            }
        });
        stack.left("Text and colours", |rows| {
            rows.switch(Icon::Lens, "Find shots by their text", &mut self.prefs.find_words);
            rows.switch(Icon::Words, "Copy text as one line", &mut self.prefs.join);
            rows.choose(Icon::Pipette, "Colours as", &[(Code::Hex, "#3F82EE"), (Code::Rgb, "RGB"), (Code::Hsl, "HSL")], &mut self.prefs.code);
        });
        stack.right("", |rows| {
            if rows.button(Icon::Photos, "Forget the list, keep the files", "Forget") {
                let online = self.forget(|_| true);
                let old = |()| snap::disk::drop_older(&self.folder.join("shots.json")).map_err(|_| "Forgotten here, but an old copy can’t be deleted right now".to_owned());
                match self.shots.keep().and_then(old) {
                    Ok(()) if online > 0 => self.say(format!("Forgotten, but for {online} still online")),
                    Ok(()) => self.say("Forgotten"),
                    Err(why) => self.say_bad(why),
                }
            }
        });
        stack.right("", |rows| {
            if rows.skips("Reset settings", "") {
                return;
            }
            if !self.panel.as_ref().is_some_and(|panel| panel.sure) {
                if rows.rows.more(Icon::Again, "Reset settings", "")
                    && let Some(panel) = &mut self.panel
                {
                    panel.sure = true;
                }
                return;
            }
            rows.rows.bare(Icon::Again, "Reset all settings?");
            let (room, ui) = (rows.rows.room(38.0), rows.rows.ui());
            let place = panes::across(room.with_max_y(room.top() + 32.0), 2);
            let no = button(ui, place(0), Id::unique("no"), "Cancel", None, Kind::Quiet, true);
            let yes = button(ui, place(1), Id::unique("yes"), "Reset", None, Kind::Danger, true);
            if (no || yes)
                && let Some(panel) = &mut self.panel
            {
                panel.sure = false;
            }
            if yes {
                self.prefs.reset();
                self.updates.reset();
                motion::settle(false);
                self.hear();
                self.say("As it came");
            }
        });
    }
}
