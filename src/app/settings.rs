//! The pages with the settings.

use super::*;
use popup_page::{WAYS, job_look};
use snap::{
    names::{Naming, Sub},
    prefs::{CardClick, Code, Corner, HELP_ALWAYS, HELP_FIRST, IconClick},
};
use window::{EDGE, Section, TOP, nothing, rolled, search_field, title, two};

mod places;

const ROW: f32 = 46.0;
const GAP: f32 = 12.0;
/// What a card has above and below its rows, together.
const PAD: f32 = 8.0;
/// The words above a card.
const CAPTION: f32 = 27.0;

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
        "Wait before" => "delay timer countdown seconds",
        "Hide Stash and Swap" => "private password secret black",
        "Magnifying glass" | "Square magnifying glass" | "Dots in the glass" => "magnifier zoom loupe lens pixels",
        "Lines across the screen" => "crosshair cross guide",
        "Position and size" => "info coordinates pixels width height label",
        "Darken the rest" => "dim shade opacity",
        "Pointer in the shot" => "cursor mouse arrow",
        "Bar at the top" => "toolbar tools buttons",
        "Names on the bar" => "tooltips toolbar tips",
        "Short help at the bottom" => "hints tips keys",
        "Stay on one screen" => "monitor display multi",
        "Fixed size" => "resolution exact pixels",
        "Steps count in" => "numbers letters",
        "Colours and sizes of the tools" => "reset draw style default",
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
        "Big ones become a JPG" => "file size limit jpeg megabytes",
        "Size of the picture" => "scale smaller resize",
        "Start with Windows" => "startup boot sign in automatically",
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

/// The rows of a card, from its top.
struct Rows<'a> {
    ui: &'a egui::Ui,
    rect: Rect,
    many: usize,
    /// What's looked for. Then only the rows with all of these words are there.
    seek: &'a [String],
    /// There's nothing to choose while something else is off.
    off: bool,
}

impl Rows<'_> {
    fn skips(&self, words: &str, more: &str) -> bool {
        if self.seek.is_empty() {
            return false;
        }
        let all = format!("{words} {} {more}", also(words)).to_lowercase();
        !self.seek.iter().all(|word| all.contains(word))
    }

    /// What the next row is drawn on: fainter and out of reach if it's off.
    fn on(&self) -> egui::Ui {
        let mut ui = part(self.ui, self.ui.clip_rect());
        if self.off {
            ui.disable();
        }
        ui
    }

    /// The drawing and the words of the next row. Gives back all of it and the middle of its right end.
    fn next(&mut self, ui: &egui::Ui, icon: Icon, colour: Color32, words: &str) -> (Rect, Pos2) {
        let rect = self.rect;
        let painter = ui.painter();
        if self.many > 0 {
            painter.hline(rect.left() + 52.0..=rect.right(), rect.top(), Stroke::new(1.0, white(14)));
        }
        badge(painter, rect.left_center() + vec2(27.0, 0.0), icon, colour, 26.0);
        write(painter, rect.left_center() + vec2(52.0, 0.0), words, medium(14.0), 290.0, TEXT);
        self.rect = rect.translate(vec2(0.0, ROW));
        self.many += 1;
        (rect, rect.right_center() - vec2(13.0, 0.0))
    }

    /// Turns it round if it was pressed, and says so.
    fn switch(&mut self, icon: Icon, colour: Color32, words: &str, on: &mut bool) -> bool {
        if self.skips(words, "") {
            return false;
        }
        let ui = self.on();
        let answer = press(&ui, self.rect, Id::unique(("setting", words)), words);
        glow(ui.painter(), self.rect.shrink2(vec2(4.0, 2.0)), 9.0, 12, near(ui.ctx(), &answer));
        focused(ui.painter(), self.rect.shrink2(vec2(4.0, 2.0)), 9.0, &answer);
        let (_, end) = self.next(&ui, icon, colour, words);
        toggle(&ui, end - vec2(17.0, 0.0), answer.id, *on);
        if answer.clicked() {
            *on = !*on;
        }
        answer.clicked()
    }

    /// Takes over which of these was pressed, and says if one was.
    fn choose<T: Copy + PartialEq>(&mut self, icon: Icon, colour: Color32, words: &str, all: &[(T, &str)], now: &mut T) -> bool {
        let names: Vec<&str> = all.iter().map(|(_, name)| *name).collect();
        if self.skips(words, &names.join(" ")) {
            return false;
        }
        let ui = self.on();
        let (_, end) = self.next(&ui, icon, colour, words);
        // Something else can only come from a file that was changed by hand. Then none is lit.
        let on = all.iter().position(|(value, _)| value == now).unwrap_or(usize::MAX);
        let pressed = segments(&ui, end, words, &names, on);
        if let Some(at) = pressed {
            *now = all[at].0;
        }
        pressed.is_some()
    }

    /// Whether a button at the end was pressed.
    fn button(&mut self, icon: Icon, colour: Color32, words: &str, does: &str) -> bool {
        if self.skips(words, does) {
            return false;
        }
        let ui = self.on();
        let (_, end) = self.next(&ui, icon, colour, words);
        let wide = button_width(&ui, does, false);
        button(&ui, Rect::from_min_size(end - vec2(wide, 15.0), vec2(wide, 30.0)), Id::unique(("setting", words)), does, None, Kind::Quiet, true)
    }

    /// How loud the sounds are. Gives back what it was let go at, and whether to let them be heard.
    fn volume(&mut self, words: &str, now: u8) -> (Option<u8>, bool) {
        if self.skips(words, "Play") {
            return (None, false);
        }
        let ui = self.on();
        let (_, end) = self.next(&ui, Icon::Sliders, TEAL, words);
        let wide = button_width(&ui, "Play", false);
        let heard = button(&ui, Rect::from_min_size(end - vec2(wide, 15.0), vec2(wide, 30.0)), Id::unique("play the sounds"), "Play", None, Kind::Quiet, !self.off);
        let end = end - vec2(wide + 12.0, 0.0);
        let (to, let_go) = slider(&ui, Rect::from_min_max(end - vec2(212.0, 15.0), end + vec2(-46.0, 15.0)), Id::unique("volume"), words, now);
        write_to(ui.painter(), end, &format!("{to}%"), bold(12.5), 44.0, QUIET);
        (let_go.then_some(to), heard)
    }

    /// Only says which key does it.
    fn says(&mut self, icon: Icon, colour: Color32, words: &str, keys: &[&str]) {
        if self.skips(words, &format!("shortcut hotkey {}", keys.join(" "))) {
            return;
        }
        let ui = self.on();
        let (_, end) = self.next(&ui, icon, colour, words);
        let keys: Vec<String> = keys.iter().map(|key| (*key).to_owned()).collect();
        let (place, sizes) = caps_place(ui.painter(), end, &keys);
        caps(ui.painter(), place, &keys, &sizes, 0.0);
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

/// The cards of a page, one below the other.
struct Stack<'a> {
    ui: &'a egui::Ui,
    top: f32,
    left: f32,
    wide: f32,
    entering: Option<f32>,
    many: usize,
    seek: &'a [String],
    /// While something's looked for, one card for all of a section: its rows so far, and the shape its back will be.
    found: Option<(Rows<'a>, egui::layers::ShapeIdx)>,
}

impl<'a> Stack<'a> {
    fn place(&mut self, high: f32) -> Rect {
        // One after the other they come up to their places.
        let late = motion::near(self.ui.ctx(), 16.0 * (1.0 - enter(self.entering, self.many * 2)));
        self.many += 1;
        let rect = Rect::from_min_size(pos2(self.left, self.top + late), vec2(self.wide, high));
        self.top += high + GAP;
        rect
    }

    /// The rows start here, and the card behind them is made once it's known how many there are.
    fn begin(&mut self, caption: &str) -> (Rows<'a>, egui::layers::ShapeIdx) {
        let above = if caption.is_empty() { 0.0 } else { CAPTION };
        let rect = self.place(above + ROW);
        let back = self.ui.painter().add(egui::Shape::Noop);
        let first = Rect::from_min_size(rect.min + vec2(0.0, above + PAD / 2.0), vec2(rect.width(), ROW));
        (Rows { ui: self.ui, rect: first, many: 0, seek: self.seek, off: false }, back)
    }

    fn end(&mut self, caption: &str, rows: &Rows, back: egui::layers::ShapeIdx) {
        let above = if caption.is_empty() { 0.0 } else { CAPTION };
        // Takes back what it was given before anyone knew.
        self.top -= above + ROW + GAP;
        if rows.many == 0 {
            self.many -= 1;
            return;
        }
        let high = rows.many as f32 * ROW;
        let sheet = Rect::from_min_size(rows.rect.min - vec2(0.0, high + PAD / 2.0), vec2(self.wide, high + PAD));
        self.ui.painter().set(back, egui::Shape::rect_filled(sheet, round(13.0), CARD));
        if !caption.is_empty() {
            write(self.ui.painter(), pos2(sheet.left() + 14.0, sheet.top() - 15.0), caption, bold(12.5), 300.0, QUIET);
        }
        self.top += above + high + PAD + GAP;
    }

    fn rows(&mut self, caption: &str, each: impl FnOnce(&mut Rows)) {
        if let Some((rows, _)) = &mut self.found {
            // What was out of reach in the card before says nothing about this one.
            rows.off = false;
            return each(rows);
        }
        let (mut rows, back) = self.begin(caption);
        each(&mut rows);
        self.end(caption, &rows, back);
    }
}

/// A row of tiles, one of which counts. Gives back what was pressed.
fn tiles<T: Copy + PartialEq, const N: usize>(stack: &mut Stack, caption: &str, all: [(T, Icon, Color32, &str); N], now: Option<T>) -> Option<T> {
    tiles_with(stack, caption, all, now, None)
}

/// The same with a small tick on the one that's in use, which may be another than the one that's looked at.
fn tiles_with<T: Copy + PartialEq, const N: usize>(stack: &mut Stack, caption: &str, all: [(T, Icon, Color32, &str); N], now: Option<T>, used: Option<T>) -> Option<T> {
    let (ui, ctx) = (stack.ui, stack.ui.ctx());
    let above = if caption.is_empty() { 0.0 } else { CAPTION };
    let place = stack.place(above + 118.0);
    if !caption.is_empty() {
        write(ui.painter(), pos2(place.left() + 14.0, place.top() + above - 15.0), caption, bold(12.5), 300.0, QUIET);
    }
    let whole = Rect::from_min_max(place.min + vec2(0.0, above), place.max);
    let wide = (whole.width() - (N - 1) as f32 * GAP) / N as f32;
    let mut pressed = None;
    for (at, (value, icon, colour, words)) in all.into_iter().enumerate() {
        let rect = Rect::from_min_size(whole.min + vec2(at as f32 * (wide + GAP), 0.0), vec2(wide, whole.height()));
        let answer = press(ui, rect, Id::unique(("tile", caption, at)), words);
        let painter = ui.painter();
        let on = motion::turn(ctx, answer.id.with("on"), now == Some(value), motion::QUICK);
        card(painter, rect);
        if on > 0.0 {
            let mut lit = painter.clone();
            lit.multiply_opacity(on);
            coloured(&lit, rect, 13.0, colour);
        }
        glow(painter, rect, 13.0, 13, near(ctx, &answer));
        badge(painter, rect.center() - vec2(0.0, 16.0), icon, colour, 42.0);
        write_mid(painter, rect.center() + vec2(0.0, 32.0), words, bold(14.0), wide - 12.0, TEXT);
        if on > 0.0 {
            painter.rect_stroke(rect.shrink(1.5 * (1.0 - on)), round(13.0), Stroke::new(2.0, colour.gamma_multiply(on)), egui::StrokeKind::Inside);
        }
        let there = motion::turn(ctx, answer.id.with("used"), used == Some(value), motion::QUICK);
        if there > 0.0 {
            let spot = rect.right_top() + vec2(-17.0, 17.0);
            painter.circle_filled(spot, 9.0 * (0.7 + 0.3 * there), GREEN.gamma_multiply(there));
            draw(painter, spot, Icon::Tick, 11.0, 2.4, Color32::WHITE.gamma_multiply(there));
        }
        focused(painter, rect, 13.0, &answer);
        if answer.clicked() {
            pressed = Some(value);
        }
    }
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
        let at = roll(ui, rolled(), &mut panel.scroll, list, all, ROW);
        let inside = part(ui, list);
        let mut stack = Stack { ui: &inside, top: list.top() - at, left: list.left(), wide: list.width(), entering: self.entering, many: 0, seek: &seek, found: None };
        let start = stack.top;
        if seek.is_empty() {
            self.one_page(&mut stack, section);
            if section.has_more() {
                let mut advanced = self.prefs.advanced;
                stack.rows("", |rows| {
                    rows.switch(Icon::Sliders, GREY, "Advanced options", &mut advanced);
                });
                if advanced != self.prefs.advanced {
                    self.prefs.advanced = advanced;
                    if advanced && let Some(panel) = &mut self.panel {
                        // Down to what just came, or nobody would see it.
                        panel.scroll = stack.top - start - ROW - PAD - GAP;
                    }
                }
                let shown = motion::turn(&ctx, Id::unique(("advanced shown", section)), self.prefs.advanced, motion::SMOOTH);
                if shown > 0.0 {
                    let mut open = part(&inside, list);
                    open.multiply_opacity(shown);
                    let top = stack.top;
                    let mut more = Stack { ui: &open, found: None, ..stack };
                    self.more_of(&mut more, section);
                    stack = Stack { ui: &inside, top: top + (more.top - top) * shown, left: more.left, wide: more.wide, entering: None, many: 0, seek: &seek, found: None };
                }
            }
        } else {
            for (section, words) in PAGES {
                stack.found = Some(stack.begin(words));
                self.one_page(&mut stack, section);
                if section.has_more() {
                    self.more_of(&mut stack, section);
                }
                if let Some((rows, back)) = stack.found.take() {
                    stack.end(words, &rows, back);
                }
            }
            if stack.many == 0 {
                nothing(ui, room);
            }
        }
        let tall = (stack.top - start - GAP).max(0.0);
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

    fn more_of(&mut self, stack: &mut Stack, section: Section) {
        match section {
            Section::After => self.after_more(stack),
            Section::Capture => self.capture_more(stack),
            Section::Record => self.record_more(stack),
            Section::Files => self.files_more(stack),
            _ => self.general_more(stack),
        }
    }

    // ------------------------------------------------------------ after a shot

    fn after_page(&mut self, stack: &mut Stack) {
        if stack.found.is_some() {
            stack.rows("", |rows| {
                let mut way = self.prefs.way();
                if rows.choose(Icon::Zap, BLUE, "Where it goes", &WAYS.map(|(way, _, _, words)| (Some(way), words)), &mut way)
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
        stack.rows("And also", |rows| {
            for task in [Task::Draw, Task::SaveAs, Task::Pin, Task::Words, Task::Path, Task::Show] {
                let (icon, colour) = cover::task_look(task);
                let mut on = self.prefs.does(task);
                if rows.switch(icon, colour, task.name(), &mut on) {
                    self.prefs.flip(task);
                }
            }
        });
        stack.rows("The small card", |rows| {
            // It's how Snap asks, so then it's always there.
            let asks = self.prefs.asks();
            rows.off = asks;
            let mut on = asks || self.prefs.does(Task::Card);
            if rows.switch(Icon::Card, BLUE, Task::Card.name(), &mut on) {
                self.prefs.flip(Task::Card);
            }
            rows.off = !on;
            rows.choose(Icon::Clock, ORANGE, "Card stays", &[(2, "2 s"), (3, "3 s"), (5, "5 s"), (10, "10 s"), (0, "Until closed")], &mut self.prefs.card_stays);
            rows.choose(Icon::Whole, TEAL, "Corner of the card", &[(Corner::TopLeft, "Top left"), (Corner::TopRight, "Top right"), (Corner::Left, "Bottom left"), (Corner::Right, "Bottom right")], &mut self.prefs.corner);
            rows.choose(Icon::Mouse, PINK, "A click on the card", &[(CardClick::Draw, "Draws"), (CardClick::Open, "Opens"), (CardClick::Folder, "Folder"), (CardClick::Copy, "Copies"), (CardClick::Nothing, "Nothing")], &mut self.prefs.card_click);
        });
    }

    fn after_more(&mut self, stack: &mut Stack) {
        stack.rows("More about the card", |rows| {
            rows.switch(Icon::Whole, TEAL, "Bigger card", &mut self.prefs.card_big);
            rows.switch(Icon::Screen, VIOLET, "Card during games and films", &mut self.prefs.card_in_games);
        });
        stack.rows("Pins", |rows| {
            rows.switch(Icon::Square, BLUE, "Edge around pins", &mut self.prefs.pin_edge);
            rows.switch(Icon::Shade, GREY, "Shadow under pins", &mut self.prefs.pin_shadow);
            rows.choose(Icon::Contrast, PINK, "How solid pins are", &[(100, "100%"), (85, "85%"), (70, "70%"), (50, "50%")], &mut self.prefs.pin_solid);
            rows.choose(Icon::Mouse, ORANGE, "Wheel makes a pin bigger by", &[(5, "5%"), (10, "10%"), (25, "25%")], &mut self.prefs.pin_step);
        });
    }

    // ------------------------------------------------------------ taking a shot

    fn capture_page(&mut self, stack: &mut Stack) {
        if stack.found.is_none() {
            let rect = stack.place(168.0);
            self.little_screen(stack.ui, rect);
        }
        stack.rows("What you see", |rows| {
            rows.switch(Icon::Lens, BLUE, "Magnifying glass", &mut self.prefs.lens);
            rows.switch(Icon::Cross2, PINK, "Lines across the screen", &mut self.prefs.cross);
            rows.switch(Icon::Hash, TEAL, "Position and size", &mut self.prefs.info);
            rows.choose(Icon::Contrast, GREY, "Darken the rest", &[(0, "Off"), (10, "10%"), (20, "20%"), (40, "40%"), (60, "60%")], &mut self.prefs.dim);
        });
        stack.rows("How it’s taken", |rows| {
            rows.switch(Icon::Zap, ORANGE, "Take it when I let go", &mut self.prefs.quick);
            rows.switch(Icon::Window, VIOLET, "Pick a window by pointing at it", &mut self.prefs.windows);
            rows.choose(Icon::Timer, BLUE, "Wait before", &[(0, "Off"), (1, "1 s"), (3, "3 s"), (5, "5 s"), (10, "10 s")], &mut self.prefs.delay);
        });
        stack.rows("What’s on it", |rows| {
            rows.switch(Icon::Pointer, LEAF, "Pointer in the shot", &mut self.prefs.pointer);
            rows.switch(Icon::Hidden, RED, "Hide Stash and Swap", &mut self.prefs.hide_secrets);
        });
    }

    fn capture_more(&mut self, stack: &mut Stack) {
        stack.rows("The bar", |rows| {
            rows.switch(Icon::Card, BLUE, "Bar at the top", &mut self.prefs.bar);
            rows.switch(Icon::Tag, VIOLET, "Names on the bar", &mut self.prefs.tips);
            // While they're being counted down it's still the first few.
            let mut help = self.prefs.help.min(1).max(if self.prefs.help == HELP_ALWAYS { 2 } else { 0 });
            if rows.choose(Icon::Info, TEAL, "Short help at the bottom", &[(0, "Off"), (1, "First few shots"), (2, "Always")], &mut help) {
                self.prefs.help = [0, HELP_FIRST, HELP_ALWAYS][usize::from(help)];
            }
            rows.choose(Icon::Step, RED, "Steps count in", &[(false, "1, 2, 3"), (true, "A, B, C")], &mut self.prefs.letter_steps);
            if rows.button(Icon::Palette, GREY, "Colours and sizes of the tools", "Start over") {
                self.prefs.styles.clear();
                self.say("As they came");
            }
        });
        stack.rows("The glass", |rows| {
            rows.off = !self.prefs.lens;
            rows.switch(Icon::Square, TEAL, "Square magnifying glass", &mut self.prefs.lens_square);
            rows.choose(Icon::Lens, PINK, "Dots in the glass", &[(9, "9"), (15, "15"), (21, "21"), (31, "31")], &mut self.prefs.lens_dots);
        });
        stack.rows("The area", |rows| {
            rows.switch(Icon::Screen, LEAF, "Stay on one screen", &mut self.prefs.one_screen);
            rows.choose(
                Icon::Crop,
                ORANGE,
                "Fixed size",
                &[(None, "Off"), (Some((1920, 1080)), "1920 x 1080"), (Some((1280, 720)), "1280 x 720"), (Some((1080, 1080)), "1080 x 1080")],
                &mut self.prefs.fixed,
            );
        });
    }

    // ------------------------------------------------------------ recording

    fn record_page(&mut self, stack: &mut Stack) {
        if stack.found.is_none() {
            let rect = stack.place(168.0);
            self.little_film(stack.ui, rect);
        }
        stack.rows("What’s recorded", |rows| {
            rows.switch(Icon::Speaker, BLUE, "What the PC plays", &mut self.prefs.film_sound);
            rows.switch(Icon::Mic, PINK, "Microphone", &mut self.prefs.film_mic);
            rows.switch(Icon::Pointer, LEAF, "Pointer in recordings", &mut self.prefs.film_pointer);
            rows.off = !self.prefs.film_pointer;
            rows.switch(Icon::Clicks, ORANGE, "Ring around each click", &mut self.prefs.film_clicks);
            rows.off = false;
            rows.choose(Icon::Timer, TEAL, "Wait before recording", &[(0, "Off"), (3, "3 s"), (5, "5 s"), (10, "10 s")], &mut self.prefs.film_wait);
        });
        stack.rows("Video", |rows| {
            rows.choose(Icon::Cam, RED, "Frames a second", &[(15, "15"), (30, "30"), (60, "60"), (120, "120")], &mut self.prefs.film_rate);
            rows.choose(Icon::Contrast, VIOLET, "Quality", &[(40, "Small file"), (70, "Good"), (95, "Best")], &mut self.prefs.film_quality);
        });
        stack.rows("GIF", |rows| {
            rows.choose(Icon::Gif, VIOLET, "Frames a second in a GIF", &[(10, "10"), (15, "15"), (20, "20"), (30, "30")], &mut self.prefs.gif_rate);
            rows.choose(Icon::Palette, ORANGE, "Quality of a GIF", &[(40, "Small file"), (80, "Good"), (100, "Best")], &mut self.prefs.gif_quality);
        });
    }

    fn record_more(&mut self, stack: &mut Stack) {
        const SIZES: [(u32, &str); 4] = [(100, "100%"), (75, "75%"), (50, "50%"), (25, "25%")];
        stack.rows("More about recording", |rows| {
            rows.choose(Icon::Cam, RED, "Size of a video", &SIZES, &mut self.prefs.film_scale);
            rows.choose(Icon::Gif, VIOLET, "Size of a GIF", &SIZES, &mut self.prefs.gif_scale);
            rows.choose(Icon::Clock, GREY, "Stop by itself after", &[(0, "Never"), (1, "1 min"), (5, "5 min"), (15, "15 min"), (60, "1 hour")], &mut self.prefs.film_most);
        });
        stack.rows("Scrolling shots", |rows| {
            rows.switch(Icon::Up, BLUE, "Go to the top first", &mut self.prefs.scroll_top);
            rows.choose(Icon::Tall, TEAL, "Stop at a height of", &[(10_000, "10,000"), (20_000, "20,000"), (40_000, "40,000")], &mut self.prefs.scroll_most);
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
        if stack.found.is_some() {
            stack.rows("", |rows| {
                if rows.button(Icon::Folder, LEAF, "Folder", "Change") {
                    self.aside(move |machine| News::Folder(machine.ask_folder(&folder)));
                }
            });
        } else {
            let rect = stack.place(74.0);
            let ui = stack.ui;
            card(ui.painter(), rect);
            badge(ui.painter(), rect.left_center() + vec2(37.0, 0.0), Icon::Photo, LEAF, 42.0);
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
        stack.rows("Folder and name", |rows| {
            rows.choose(Icon::Calendar, ORANGE, "Folders inside it", &[(Sub::None, "None"), (Sub::Month, "By month"), (Sub::Day, "By day"), (Sub::App, "By app")], &mut self.prefs.sub);
            rows.choose(Icon::Tag, VIOLET, "Named after", &[(Naming::Date, "Date"), (Naming::App, "App"), (Naming::Number, "Number"), (Naming::Random, "Random")], &mut self.prefs.naming);
        });
        stack.rows("Picture", |rows| {
            rows.choose(Icon::Photo, BLUE, "Saved as", &[(Format::Png, "PNG"), (Format::Jpg, "JPG")], &mut self.prefs.format);
            rows.off = self.prefs.format == Format::Png && self.prefs.jpg_over == 0;
            rows.choose(Icon::Sparkles, PINK, "Quality of a JPG", &[(70, "70%"), (80, "80%"), (90, "90%"), (100, "100%")], &mut self.prefs.quality);
        });
    }

    fn files_more(&mut self, stack: &mut Stack) {
        stack.rows("Size and number", |rows| {
            rows.off = self.prefs.format == Format::Jpg;
            rows.choose(Icon::File, TEAL, "Big ones become a JPG", &[(0, "Never"), (2, "Over 2 MB"), (5, "Over 5 MB"), (10, "Over 10 MB")], &mut self.prefs.jpg_over);
            rows.off = false;
            rows.choose(Icon::Whole, ORANGE, "Size of the picture", &[(100, "100%"), (75, "75%"), (50, "50%")], &mut self.prefs.scale);
            rows.off = self.prefs.naming != Naming::Number;
            if rows.button(Icon::Hash, GREY, &format!("Next number is {}", self.prefs.number), "Start at 1") {
                self.prefs.number = 1;
            }
        });
    }

    // ------------------------------------------------------------ keys

    fn keys_page(&mut self, stack: &mut Stack) {
        let ctx = stack.ui.ctx();
        stack.rows("Everywhere", |rows| {
            for job in Job::ALL {
                if rows.skips(job.name(), "shortcut hotkey key") {
                    continue;
                }
                let (icon, colour) = job_look(job);
                let ui = rows.ui;
                let (row, mut end) = rows.next(ui, icon, colour, job.name());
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
            if rows.switch(Icon::Keys, BLUE, "Snap comes first if another app has a key", &mut self.prefs.before_others) {
                self.hear();
            }
        });
        stack.rows("While you take a shot", |rows| {
            rows.says(Icon::Area, BLUE, "Draw, or back to the area", &["Tab"]);
            rows.says(Icon::Tick, LEAF, "Take what’s pointed at", &["Enter"]);
            rows.says(Icon::Whole, TEAL, "Take everything", &["Space"]);
            rows.says(Icon::Screen, VIOLET, "Take one screen", &["1", "2", "3"]);
            rows.says(Icon::Move, ORANGE, "Move the pointer one dot", &["Arrows"]);
            rows.says(Icon::Undo, GREY, "Undo", &["Ctrl", "Z"]);
            rows.says(Icon::Hidden, PINK, "Hide the bar", &["Ctrl", "H"]);
            rows.says(Icon::Cross, RED, "Close", &["Esc"]);
        });
    }

    // ------------------------------------------------------------ general

    fn general_page(&mut self, stack: &mut Stack) {
        const CLICKS: [(IconClick, Icon, Color32, &str); 3] =
            [(IconClick::Popup, Icon::Card, BLUE, "Opens the popup"), (IconClick::Area, Icon::Area, ORANGE, "Takes an area"), (IconClick::Shots, Icon::Photos, VIOLET, "Shows my shots")];
        if stack.found.is_some() {
            stack.rows("", |rows| {
                _ = rows.choose(Icon::Mouse, VIOLET, "A click on the icon", &[(IconClick::Popup, "Popup"), (IconClick::Area, "Area"), (IconClick::Shots, "Shots")], &mut self.prefs.icon_click);
            });
        } else if let Some(click) = tiles(stack, "A click on the icon", CLICKS, Some(self.prefs.icon_click)) {
            self.prefs.icon_click = click;
        }
        stack.rows("Snap itself", |rows| {
            let mut along = self.along;
            if rows.switch(Icon::Windows, BLUE, "Start with Windows", &mut along) {
                self.flip_along();
            }
            rows.switch(Icon::Copy, LEAF, "Copies also go to Clips", &mut self.prefs.to_clips);
        });
        stack.rows("What you hear", |rows| {
            let mut on = self.prefs.sounds > 0;
            if rows.switch(Icon::Speaker, PINK, "Sounds", &mut on) {
                // All of them, and the shutter can be left on by itself.
                (self.prefs.sounds, self.prefs.shutter) = (if on { self.prefs.loud.clamp(5, 100) } else { 0 }, on);
            }
            rows.switch(Icon::Photo, BLUE, "Shutter when a shot is taken", &mut self.prefs.shutter);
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
        stack.rows("Text and colours", |rows| {
            rows.switch(Icon::Lens, ORANGE, "Find shots by their text", &mut self.prefs.find_words);
            rows.switch(Icon::Words, TEAL, "Copy text as one line", &mut self.prefs.join);
            rows.choose(Icon::Pipette, RED, "Colours as", &[(Code::Hex, "#3F82EE"), (Code::Rgb, "RGB"), (Code::Hsl, "HSL")], &mut self.prefs.code);
        });
    }

    fn general_more(&mut self, stack: &mut Stack) {
        stack.rows("Rarely needed", |rows| {
            let mut moves = !self.prefs.still;
            if rows.switch(Icon::Video, PINK, "Animations", &mut moves) {
                self.prefs.still = !moves;
                motion::settle(self.prefs.still);
            }
            if rows.button(Icon::Photos, VIOLET, "Forget the list, keep the files", "Forget") {
                let online = self.forget(|_| true);
                let old = |()| snap::disk::drop_older(&self.folder.join("shots.json")).map_err(|_| "Forgotten here, but an old copy can’t be deleted right now".to_owned());
                match self.shots.keep().and_then(old) {
                    Ok(()) if online > 0 => self.say(format!("Forgotten, but for {online} still online")),
                    Ok(()) => self.say("Forgotten"),
                    Err(why) => self.say_bad(why),
                }
            }
            if !self.panel.as_ref().is_some_and(|panel| panel.sure) {
                if rows.button(Icon::Again, RED, "Reset settings", "Reset")
                    && let Some(panel) = &mut self.panel
                {
                    panel.sure = true;
                }
                return;
            }
            if rows.skips("Reset settings", "") {
                return;
            }
            let ui = rows.ui;
            let (_, end) = rows.next(ui, Icon::Again, RED, "Reset all settings?");
            let (no, yes) = two(ui, end, "Cancel", "Reset", Kind::Danger);
            if (no || yes)
                && let Some(panel) = &mut self.panel
            {
                panel.sure = false;
            }
            if yes {
                self.prefs.reset();
                self.updates.turn(false);
                motion::settle(false);
                self.hear();
                self.say("As it came");
            }
        });
    }
}
