//! The popup: the ways to take a shot or record, the last few, and where they go. And its menu.

use super::*;
use popup::pull::Limits;
use card::Wish;
use snap::prefs::Way;

/// The name, with the ways to the window beside it.
const HEAD: f32 = 34.0;
const TILE: f32 = 76.0;
const SHOTS: f32 = 66.0;
const FOOT: f32 = 38.0;
const GAP: f32 = 8.0;
/// How many of the last shots it shows by itself.
const LAST: usize = 3;
/// How wide one is at least in a popup that's pulled wider, how high one gets, and how many lines of them there can be.
const SHOT_WIDE: f32 = 88.0;
const SHOTS_TALL: f32 = 116.0;
const LINES: usize = 5;
pub(super) const WIDEST: f32 = 600.0;

/// How high the first page is by itself.
const ITSELF: f32 = HEAD + 2.0 * (TILE + GAP) + SHOTS + GAP + FOOT + 2.0 * MARGIN;

const MENU: [Choice; 2] = [Choice::Settings, Choice::Quit];

const TILES: [(Job, &str); 8] = [
    (Job::Area, "Area"), (Job::Window, "Window"), (Job::Screen, "Screen"), (Job::Scroll, "Scrolling"),
    (Job::Film, "Video"), (Job::Gif, "GIF"), (Job::Words, "Text"), (Job::Colour, "Colour"),
];

pub(super) const WAYS: [(Way, Icon, &str); 4] =
    [(Way::Copy, Icon::Copy, "Clipboard"), (Way::Save, Icon::Folder, "Folder"), (Way::Both, Icon::Layers, "Both"), (Way::Ask, Icon::Question, "Ask me")];

pub(super) fn job_look(job: Job) -> (Icon, Color32) {
    match job {
        Job::Area => (Icon::Area, BLUE),
        Job::Window => (Icon::Window, VIOLET),
        Job::Screen => (Icon::Screen, LEAF),
        Job::Everything => (Icon::Whole, SKY),
        Job::Again => (Icon::Again, GREY),
        Job::Film => (Icon::Cam, RED),
        Job::Gif => (Icon::Gif, VIOLET),
        Job::Scroll => (Icon::Tall, TEAL),
        Job::Words => (Icon::Words, ORANGE),
        Job::Colour => (Icon::Pipette, PINK),
        Job::Unpin => (Icon::Pin, RED),
    }
}

/// How many of the last shots the popup shows at the most, the way it's pulled.
pub(super) fn in_popup() -> usize {
    beside(pull::across()) * if pull::is_high() { LINES } else { 1 }
}

/// How many shots are beside each other.
fn across() -> usize {
    beside(pull::wide())
}

fn beside(wide: f32) -> usize {
    (((wide - 2.0 * MARGIN + GAP) / (SHOT_WIDE + GAP)) as usize).max(LAST)
}

impl App {
    /// Whether what's there now goes by the size someone pulled the popup to.
    pub(super) fn is_pulled(&self) -> bool {
        self.page == Page::Main && self.panel.is_none() && self.cover.is_none() && self.card.is_none()
    }

    pub(super) fn limits(&self) -> Option<Limits> {
        (self.is_pulled() && self.open).then(|| Limits { least: vec2(WIDTH, ITSELF), most: vec2(WIDEST, self.most()) })
    }

    /// As high as there's something to see in it: more of the last shots, or a closer look at them.
    fn most(&self) -> f32 {
        let many = self.shots.all.iter().filter(|shot| !shot.gone).count();
        let lines = many.div_ceil(across()).clamp(1, LINES) as f32;
        ITSELF - SHOTS + (lines * (SHOTS + GAP) - GAP).max(SHOTS_TALL)
    }

    pub(super) fn whole(&self) -> Vec2 {
        let inside = match self.page {
            Page::Menu => return menu::size(&MENU, &self.updates) + Vec2::splat(2.0 * ROOM),
            Page::News => notice::PAGE - 2.0 * MARGIN,
            Page::Main => pull::high(ITSELF, self.most()) - 2.0 * MARGIN,
        };
        vec2(pull::wide(), inside + 2.0 * MARGIN) + Vec2::splat(2.0 * ROOM)
    }

    pub(super) fn main(&mut self, ui: &mut egui::Ui, sheet: Rect) {
        let mut area = sheet.shrink(MARGIN);
        // The badge on the corner needs some of the room.
        let badge = if self.updates.stage() == renew::Stage::Quiet { 0.0 } else { 9.0 };
        let line = pos2(area.right() - 15.0 - badge, area.top() + 13.0);
        write(ui.painter(), pos2(area.left() + 6.0, line.y), NAME, bold(15.0), 120.0, TEXT);
        for (back, icon, words, section) in [(0.0, Icon::Sliders, "Settings", window::Section::Capture), (32.0, Icon::Photos, "All shots", window::Section::Shots)] {
            if icon_button(ui, line - vec2(back, 0.0), 28.0, icon, words).clicked() {
                return self.open_window(section);
            }
        }
        area.min.y += HEAD;
        let wide = (area.width() - 3.0 * GAP) / 4.0;
        for (at, (job, words)) in TILES.into_iter().enumerate() {
            let rect = Rect::from_min_size(area.min + vec2((at % 4) as f32 * (wide + GAP), (at / 4) as f32 * (TILE + GAP)), vec2(wide, TILE));
            let ends = self.film.as_ref().is_some_and(|film| film.job == job);
            let (icon, colour) = if ends { (Icon::Stop, RED) } else { job_look(job) };
            if square(ui, rect, icon, colour, if ends { "Stop" } else { words }) {
                return self.start(job, true);
            }
        }
        let all = Rect::from_min_max(area.min + vec2(0.0, 2.0 * (TILE + GAP)), area.max - vec2(0.0, FOOT + GAP));
        let across = across();
        let lines = (((all.height() + GAP + 0.5) / (SHOTS + GAP)) as usize).max(1);
        let last: Vec<Shot> = self.shots.all.iter().filter(|shot| !shot.gone).take(across * lines).cloned().collect();
        // No empty line below the others.
        let lines = lines.min(last.len().div_ceil(across)).max(1);
        let wide = (all.width() - (across - 1) as f32 * GAP) / across as f32;
        let high = (all.height() + GAP) / lines as f32 - GAP;
        for at in 0..across * lines {
            let rect = Rect::from_min_size(all.min + vec2((at % across) as f32 * (wide + GAP), (at / across) as f32 * (high + GAP)), vec2(wide, high));
            let Some(shot) = last.get(at) else {
                // Room for what's still to come.
                ui.painter().rect_filled(rect, round(10.0), CARD);
                draw(ui.painter(), rect.center(), Icon::Photo, 18.0, 1.4, white(46));
                continue;
            };
            if let Some(wish) = self.small_shot(ui, rect, shot, &[Wish::Copy, Wish::Draw]) {
                self.grant_shot(wish, shot);
            }
        }
        let foot = Rect::from_min_max(pos2(area.left(), area.bottom() - FOOT), area.max);
        card(ui.painter(), foot);
        let now = self.prefs.way();
        let wide = (foot.width() - 6.0) / 4.0;
        for (at, (way, _, words)) in WAYS.into_iter().enumerate() {
            let rect = Rect::from_min_size(foot.min + vec2(3.0 + at as f32 * wide, 3.0), vec2(wide, FOOT - 6.0));
            let answer = press(ui, rect, Id::unique(("way", at)), words);
            let there = motion::turn(ui.ctx(), answer.id.with("on"), now == Some(way), motion::QUICK);
            glow(ui.painter(), rect, 10.0, 34, there);
            focused(ui.painter(), rect, 10.0, &answer);
            write_mid(ui.painter(), rect.center(), words, bold(12.5), wide, QUIET.lerp_to_gamma(TEXT, there.max(near(ui.ctx(), &answer))));
            if answer.clicked() {
                self.prefs.go(way);
                self.keep_prefs();
                self.sound(Sound::Tick);
            }
        }
    }

    /// One of the shots that were saved, with what can be done with it while it's pointed at.
    pub(super) fn small_shot(&mut self, ui: &egui::Ui, rect: Rect, shot: &Shot, wishes: &[Wish]) -> Option<Wish> {
        let ctx = ui.ctx();
        // A recording has a small picture of its own, and is played rather than drawn on.
        let mut wishes = if shot.is_film() { vec![Wish::Play, Wish::Copy] } else { wishes.to_vec() };
        if shot.gone {
            wishes.clear();
        }
        if rect.width() > 150.0 && self.linked() && (!shot.gone || shot.good_link(self.now()).is_some()) {
            wishes.push(Wish::Link);
        }
        let id = Id::unique(("small shot", &shot.file));
        let answer = press(ui, rect, id, &shot.name());
        let painter = ui.painter();
        painter.rect_filled(rect, round(10.0), CARD);
        let from = if shot.is_film() { shot.still.as_ref() } else { Some(&shot.file) };
        if shot.gone {
            // There's no picture any more, only what's online.
            draw(painter, rect.center(), Icon::Link, 20.0, 1.5, white(60));
        } else if let Some(picture) = from.and_then(|file| self.thumb(file)) {
            cover(painter, rect, round(10.0), &picture, Color32::WHITE);
        }
        painter.rect_stroke(rect, round(10.0), Stroke::new(1.0, white(22)), egui::StrokeKind::Inside);
        let over = ui.rect_contains_pointer(rect) || answer.has_focus();
        let there = motion::turn(ctx, id.with("over"), over, motion::QUICK);
        if there > 0.0 {
            painter.rect_filled(rect, round(10.0), Color32::from_black_alpha((150.0 * there) as u8));
        }
        if shot.is_film() {
            let mut painter = painter.clone();
            painter.multiply_opacity(1.0 - there);
            time_chip(&painter, rect.right_bottom() - vec2(5.0, 5.0), &snap::shots::time(shot.long.into()));
        }
        let mut wanted = None;
        if over {
            let step = 36.0;
            for (at, wish) in wishes.iter().enumerate() {
                let middle = rect.center() + vec2((at as f32 - (wishes.len() - 1) as f32 / 2.0) * step, 0.0);
                let (icon, _, words) = wish.look();
                let spot = Rect::from_center_size(middle, Vec2::splat(30.0));
                let answer = press(ui, spot, id.with(wish), words);
                let lit = near(ctx, &answer);
                painter.circle_filled(middle, 15.0, white(40).lerp_to_gamma(BLUE, lit).gamma_multiply(there));
                draw(painter, middle, icon, 15.0, 1.6, Color32::WHITE.gamma_multiply(there));
                if answer.clicked() {
                    wanted = Some(*wish);
                }
            }
        }
        wanted
    }

    pub(super) fn menu(&mut self, ui: &mut egui::Ui, sheet: Rect) {
        match menu::draw(ui, sheet, &MENU, &self.updates) {
            None => {}
            Some(menu::Pressed::Update) => {
                self.page = Page::News;
                platform::left_menu();
            }
            Some(menu::Pressed::Of(Choice::Quit)) => self.quit(),
            Some(menu::Pressed::Of(_)) => self.open_window(window::Section::Capture),
        }
    }

    pub(super) fn open_folder(&mut self) {
        let folder = self.shots_folder();
        // It's only made with the first shot.
        match std::fs::create_dir_all(&folder) {
            Ok(()) => {
                self.machine.open(&folder);
                if self.panel.is_none() {
                    self.close();
                }
            }
            Err(_) => self.say_bad("That folder isn’t there"),
        }
    }
}

/// A tile with a drawing and a word below it. True if it was pressed.
pub(super) fn square(ui: &egui::Ui, rect: Rect, icon: Icon, colour: Color32, words: &str) -> bool {
    let answer = press(ui, rect, Id::unique(("square", words)), words);
    let painter = ui.painter();
    painter.rect_filled(rect, round(12.0), CARD);
    glow(painter, rect, 12.0, 16, near(ui.ctx(), &answer));
    focused(painter, rect, 12.0, &answer);
    let middle = rect.center();
    badge(painter, middle - vec2(0.0, 11.0), icon, colour, 32.0);
    write_mid(painter, middle + vec2(0.0, 21.0), words, bold(12.5), rect.width() - 6.0, TEXT);
    answer.clicked()
}
