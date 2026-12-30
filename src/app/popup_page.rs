//! The popup: the ways to take a shot or record, the last few, and where they go. And its menu.

use super::*;
use card::Wish;
use snap::prefs::Way;

/// The name, with the ways to the window beside it.
const HEAD: f32 = 34.0;
const TILE: f32 = 76.0;
const SHOTS: f32 = 66.0;
const FOOT: f32 = 38.0;
const GAP: f32 = 8.0;
const OPTION: f32 = 40.0;
const BREAK: f32 = 13.0;
/// How many of the last shots it shows.
pub(super) const LAST: usize = 3;

#[derive(Clone, Copy)]
enum Choice { Update, Everything, Again, Colour, Window, Folder, Settings, Along, Quit }

const TILES: [(Job, &str); 8] = [
    (Job::Area, "Area"), (Job::Window, "Window"), (Job::Screen, "Screen"), (Job::Scroll, "Scrolling"),
    (Job::Film, "Video"), (Job::Gif, "GIF"), (Job::Words, "Text"), (Job::Colour, "Colour"),
];

const CHOICES: [Option<Choice>; 10] = [
    Some(Choice::Everything), Some(Choice::Again), Some(Choice::Colour), None,
    Some(Choice::Window), Some(Choice::Folder), Some(Choice::Settings), None,
    Some(Choice::Along), Some(Choice::Quit),
];

pub(super) const WAYS: [(Way, Icon, Color32, &str); 4] =
    [(Way::Copy, Icon::Copy, VIOLET, "Clipboard"), (Way::Save, Icon::Folder, LEAF, "Folder"), (Way::Both, Icon::Layers, BLUE, "Both"), (Way::Ask, Icon::Question, ORANGE, "Ask me")];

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

impl App {
    pub(super) fn whole(&self) -> Vec2 {
        let inside = match self.page {
            Page::Menu => {
                let offer = if notice::offer(&self.updates).is_some() { OPTION } else { 0.0 };
                offer + CHOICES.iter().map(|choice| if choice.is_some() { OPTION } else { BREAK }).sum::<f32>()
            }
            Page::News => notice::PAGE - 2.0 * MARGIN,
            Page::Main => HEAD + 2.0 * (TILE + GAP) + SHOTS + GAP + FOOT,
        };
        vec2(WIDTH, inside + 2.0 * MARGIN) + Vec2::splat(2.0 * ROOM)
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
        let row = Rect::from_min_size(area.min + vec2(0.0, 2.0 * (TILE + GAP)), vec2(area.width(), SHOTS));
        let last: Vec<Shot> = self.shots.all.iter().filter(|shot| !shot.gone).take(LAST).cloned().collect();
        let wide = (row.width() - (LAST - 1) as f32 * GAP) / LAST as f32;
        for at in 0..LAST {
            let rect = Rect::from_min_size(row.min + vec2(at as f32 * (wide + GAP), 0.0), vec2(wide, SHOTS));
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
        for (at, (way, _, _, words)) in WAYS.into_iter().enumerate() {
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
        let mut top = sheet.top() + MARGIN;
        let offer = notice::offer(&self.updates);
        for choice in offer.is_some().then_some(Some(Choice::Update)).into_iter().chain(CHOICES) {
            let Some(choice) = choice else {
                let y = motion::near(ui.ctx(), top + BREAK / 2.0) + 0.5 / ui.ctx().pixels_per_point();
                ui.painter().hline(sheet.left() + 18.0..=sheet.right() - 18.0, y, Stroke::new(1.0, white(20)));
                top += BREAK;
                continue;
            };
            let rect = Rect::from_min_size(pos2(sheet.left() + MARGIN, top), vec2(WIDTH - 2.0 * MARGIN, OPTION));
            top += OPTION;
            let of = |job: Job, words: &'static str| (job_look(job).0, job_look(job).1, words, None);
            let (icon, colour, words, on) = match choice {
                Choice::Update => (Icon::Get, BLUE, offer.as_deref().unwrap_or_default(), None),
                Choice::Everything => of(Job::Everything, "All screens"),
                Choice::Again => of(Job::Again, "Same area again"),
                Choice::Colour => of(Job::Colour, "Pick a colour"),
                Choice::Window => (Icon::Photos, VIOLET, "Shots", None),
                Choice::Folder => (Icon::Folder, ORANGE, "Open folder", None),
                Choice::Settings => (Icon::Sliders, GREY, "Settings", None),
                Choice::Along => (Icon::Windows, BLUE, "Start with Windows", Some(self.along)),
                Choice::Quit => (Icon::Power, RED, "Quit Snap", None),
            };
            let answer = press(ui, rect, Id::unique(("choice", words)), words);
            glow(ui.painter(), rect, 10.0, 18, near(ui.ctx(), &answer));
            focused(ui.painter(), rect, 10.0, &answer);
            badge(ui.painter(), rect.left_center() + vec2(23.0, 0.0), icon, colour, 26.0);
            write(ui.painter(), rect.left_center() + vec2(48.0, 0.0), words, bold(14.5), 180.0, TEXT);
            if let Some(on) = on {
                toggle(ui, rect.right_center() - vec2(27.0, 0.0), answer.id, on);
            }
            if !answer.clicked() {
                continue;
            }
            match choice {
                Choice::Update => {
                    self.updates.get();
                    self.page = Page::News;
                    platform::left_menu();
                }
                Choice::Everything => self.start(Job::Everything, false),
                Choice::Again => self.start(Job::Again, false),
                Choice::Colour => self.start(Job::Colour, false),
                Choice::Window => self.open_window(window::Section::Shots),
                Choice::Folder => self.open_folder(),
                Choice::Settings => self.open_window(window::Section::Capture),
                Choice::Along => self.flip_along(),
                Choice::Quit => self.quit(),
            }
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
