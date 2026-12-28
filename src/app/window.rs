//! The window: the shots that were saved, and the settings beside them.

use super::*;
use card::Wish;

const SIDE: f32 = 192.0;
pub(super) const EDGE: f32 = 24.0;
pub(super) const TOP: f32 = 66.0;
const BAR: Color32 = Color32::from_rgb(0x1B, 0x1D, 0x1F);
const GAP: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section { Shots, After, Capture, Record, Link, Files, Keys, General, About }

impl Section {
    /// Whether it has options that are only there when asked for.
    pub(super) fn has_more(self) -> bool {
        !matches!(self, Self::Keys | Self::Link)
    }
}

pub struct Panel {
    pub section: Section,
    /// Resetting has been asked about.
    pub(super) sure: bool,
    pub(super) scroll: f32,
    /// How high the settings on the page are, all of them.
    pub(super) tall: f32,
    /// What's looked for, among the shots or the settings.
    pub(super) search: String,
    /// A field on the page has the keyboard.
    pub(super) typing: bool,
    /// The places for links, while that page is open.
    pub(super) desk: Option<Box<link::Desk>>,
}

/// How long the last thing on a page takes to be in its place.
const ENTER: f32 = 12.0 * 0.022 + motion::SMOOTH;

fn turned() -> Id {
    Id::unique("page turned")
}

pub(super) fn rolled() -> Id {
    Id::unique("page scroll")
}

impl Panel {
    pub fn at(section: Section) -> Self {
        Self { section, sure: false, scroll: 0.0, tall: f32::MAX, search: String::new(), typing: false, desk: None }
    }
}

pub(super) fn title(ui: &egui::Ui, room: Rect, words: &str) {
    write(ui.painter(), pos2(room.left(), 33.0), words, bold(20.0), 330.0, TEXT);
}

/// The field at the top. There's nothing else to type into, so the letters always go there while it listens.
pub(super) fn search_field(ui: &egui::Ui, room: Rect, panel: &mut Panel, says: &str, listens: bool) -> String {
    let before = panel.search.clone();
    if listens {
        ui.input(|i| {
            for event in &i.events {
                match event {
                    // A space alone looks for nothing, and presses what has the keyboard.
                    egui::Event::Text(text) if panel.search.is_empty() => panel.search.push_str(text.trim_start()),
                    egui::Event::Text(text) => panel.search.push_str(text),
                    egui::Event::Paste(text) => panel.search.push_str(text.lines().next().unwrap_or_default()),
                    egui::Event::Key { key: Key::Backspace, pressed: true, modifiers, .. } => {
                        if modifiers.ctrl { panel.search.clear() } else { _ = panel.search.pop() }
                    }
                    _ => {}
                }
            }
        });
    }
    let field = Rect::from_min_size(pos2(room.right() - 32.0 - 220.0, 17.0), vec2(220.0, 32.0));
    let painter = ui.painter();
    painter.rect_filled(field, round(16.0), CARD);
    draw(painter, field.left_center() + vec2(18.0, 0.0), Icon::Lens, 14.0, 1.6, QUIET);
    let empty = panel.search.is_empty();
    let there = write(painter, field.left_center() + vec2(33.0, 0.0), if empty { says } else { &panel.search }, medium(13.0), 150.0, if empty { QUIET } else { TEXT });
    if !empty {
        painter.vline(there.right() + 1.5, field.center().y - 8.0..=field.center().y + 8.0, Stroke::new(1.5, BLUE));
        if icon_button(ui, field.right_center() - vec2(17.0, 0.0), 24.0, Icon::Cross, "Clear").clicked() {
            panel.search.clear();
        }
    }
    if panel.search != before {
        panel.scroll = 0.0;
        motion::jump(ui.ctx(), rolled(), 0.0);
        ui.ctx().request_repaint();
    }
    panel.search.clone()
}

/// What was looked for isn't there.
pub(super) fn nothing(ui: &egui::Ui, room: Rect) {
    badge(ui.painter(), pos2(room.center().x, 250.0), Icon::Lens, GREY, 56.0);
    write_mid(ui.painter(), pos2(room.center().x, 304.0), "Nothing like that", bold(16.0), 300.0, TEXT);
}

/// Two buttons in a row that end at the right. Whether the first and the second were pressed.
pub(super) fn two(ui: &egui::Ui, end: Pos2, no: &str, yes: &str, kind: Kind) -> (bool, bool) {
    let wide = button_width(ui, yes, false).max(66.0);
    let done = Rect::from_min_size(end - vec2(wide, 16.0), vec2(wide, 32.0));
    let wide = button_width(ui, no, false);
    let cancel = Rect::from_min_size(done.min - vec2(wide + 8.0, 0.0), vec2(wide, 32.0));
    (button(ui, cancel, Id::unique("no"), no, None, Kind::Quiet, true), button(ui, done, Id::unique("yes"), yes, None, kind, true))
}

impl App {
    pub(super) fn draw_window(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| self.window_inside(ui));
    }

    fn window_inside(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let all = Rect::from_min_size(Pos2::ZERO, self.window_size(&ctx));
        ui.painter().rect_filled(all, 0.0, look::PANEL);
        if ui.interact(all, Id::unique("window"), Sense::drag()).drag_started_by(PointerButton::Primary) {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        self.sidebar(ui, all.with_max_x(SIDE));
        let Some(section) = self.panel.as_ref().map(|panel| panel.section) else { return };
        self.entering = motion::run(&ctx, turned(), ENTER);
        let typing = self.panel.as_ref().is_some_and(|panel| panel.typing);
        if section != Section::Link && let Some(panel) = &mut self.panel {
            // The keys aren't held longer than somebody looks at them.
            (panel.desk, panel.typing) = (None, false);
        }
        let room = Rect::from_min_max(pos2(SIDE, 0.0), all.max);
        let mut page = part(ui, room);
        page.multiply_opacity(enter(self.entering, 0));
        let inner = room.shrink2(vec2(EDGE, 0.0));
        match section {
            Section::Shots => self.shots_page(&page, inner),
            Section::About => self.about_page(&page, inner),
            _ => self.settings_page(&page, inner, section),
        }
        let close = pos2(all.right() - 28.0, 33.0);
        // While a key is being chosen or something typed, Escape is about that.
        let escape = self.asking.is_none() && !typing && ctx.input(|i| i.key_pressed(Key::Escape)) && !self.step_back();
        if icon_button(ui, close, 30.0, Icon::Cross, "Close").clicked() || escape {
            self.close();
        }
        self.draw_toast(ui, room);
    }

    /// Escape takes back what was asked or looked for first. False if there was nothing.
    fn step_back(&mut self) -> bool {
        let Some(panel) = &mut self.panel else { return false };
        std::mem::take(&mut panel.sure) || !std::mem::take(&mut panel.search).is_empty()
    }

    fn sidebar(&mut self, ui: &egui::Ui, side: Rect) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter();
        painter.rect_filled(side, 0.0, BAR);
        painter.vline(side.right() - 0.5, side.y_range(), Stroke::new(1.0, white(14)));
        // On the lowest of screens it's all a little closer together.
        let close = (side.height() / 450.0).min(1.0);
        write(painter, pos2(18.0, 33.0 * close), NAME, bold(16.0), 100.0, TEXT);
        let place = |top: f32| Rect::from_min_size(pos2(10.0, top * close), vec2(SIDE - 21.0, 34.0 * close));
        let foot = side.height() / close;
        // What's found is from all of them, so none is lit.
        let now = self.panel.as_ref().filter(|panel| panel.section == Section::Shots || panel.search.is_empty()).map(|panel| panel.section);
        let many = self.shots.all.len();
        let rows = [
            (Section::Shots, 61.0, Icon::Photos, VIOLET, "Shots", if many > 0 { many.to_string() } else { String::new() }),
            (Section::Capture, 113.0, Icon::Area, BLUE, "Taking a shot", String::new()),
            (Section::Record, 149.0, Icon::Cam, RED, "Recording", String::new()),
            (Section::After, 185.0, Icon::Zap, ORANGE, "After a shot", String::new()),
            (Section::Link, 221.0, Icon::Link, TEAL, "Link to share", String::new()),
            (Section::Files, 257.0, Icon::Folder, LEAF, "Files", String::new()),
            (Section::Keys, 293.0, Icon::Keys, PINK, "Keys", String::new()),
            (Section::General, 329.0, Icon::Sliders, GREY, "General", String::new()),
            (Section::About, foot - 80.0, Icon::Info, GREY, "About", String::new()),
        ];
        painter.hline(20.0..=SIDE - 21.0, 104.5 * close, Stroke::new(1.0, white(16)));
        for (section, top, icon, colour, words, end) in rows {
            let rect = place(top);
            let answer = press(ui, rect, Id::unique(("section", section)), words);
            let on = motion::turn(&ctx, answer.id.with("on"), now == Some(section), motion::QUICK);
            glow(painter, rect, 9.0, 26, on.max(0.45 * near(&ctx, &answer)));
            focused(painter, rect, 9.0, &answer);
            badge(painter, rect.left_center() + vec2(20.0, 0.0), icon, colour, 22.0);
            write(painter, rect.left_center() + vec2(41.0, 0.0), words, medium(14.0), 100.0, TEXT);
            write_to(painter, rect.right_center() - vec2(10.0, 0.0), &end, medium(12.5), 60.0, QUIET);
            if section == Section::About {
                notice::spot(painter, rect.right_center() - vec2(17.0, 0.0), motion::turn(&ctx, answer.id.with("spot"), self.updates.dot(), motion::QUICK));
            }
            if answer.clicked() && now != Some(section) {
                self.panel = Some(Panel::at(section));
                if self.asking.take().is_some() {
                    self.hear();
                }
                motion::jump(&ctx, rolled(), 0.0);
                motion::begin(&ctx, turned());
                self.sound(Sound::Page);
            }
        }
        let rect = place(foot - 44.0);
        let answer = press(ui, rect, Id::unique("quit"), "Quit Snap");
        let lit = near(&ctx, &answer);
        glow(painter, rect, 9.0, 12, lit);
        focused(painter, rect, 9.0, &answer);
        let ink = QUIET.lerp_to_gamma(TEXT, lit);
        draw(painter, rect.left_center() + vec2(20.0, 0.0), Icon::Power, 15.0, 1.5, ink);
        write(painter, rect.left_center() + vec2(41.0, 0.0), "Quit", medium(14.0), 90.0, ink);
        if answer.clicked() {
            self.quit();
        }
    }

    // ------------------------------------------------------------ shots

    fn shots_page(&mut self, ui: &egui::Ui, room: Rect) {
        let ctx = ui.ctx().clone();
        title(ui, room, "Shots");
        if self.shots.all.is_empty() {
            return self.no_shots(ui, room);
        }
        let Some(panel) = &mut self.panel else { return };
        let search = search_field(ui, room, panel, "Search, also in the text", true);
        let shots: Vec<Shot> = self.shots.all.iter().filter(|shot| shot.has(&search)).cloned().collect();
        let list = Rect::from_min_max(pos2(room.left(), TOP), pos2(room.right(), room.bottom() - EDGE));
        if shots.is_empty() {
            return nothing(ui, room);
        }
        let wide = (list.width() - 2.0 * GAP) / 3.0;
        const PICTURE: f32 = 122.0;
        const CELL: f32 = PICTURE + 34.0;
        let all = shots.len().div_ceil(3) as f32 * (CELL + GAP) - GAP;
        let at = roll(ui, rolled(), &mut self.panel.as_mut().expect("only drawn while it's open").scroll, list, all, CELL * 0.6);
        let inside = part(ui, list);
        let now = self.now();
        let mut wanted = None;
        for (n, shot) in shots.iter().enumerate() {
            let late = 16.0 * (1.0 - enter(self.entering, n));
            // When one goes, those after it move up to its place.
            let spot = vec2((n % 3) as f32 * (wide + GAP), (n / 3) as f32 * (CELL + GAP));
            let id = Id::unique(("shot at", &shot.file));
            if self.entering.is_some() {
                motion::jump(&ctx, id.with("x"), spot.x);
                motion::jump(&ctx, id.with("y"), spot.y);
            }
            let spot = vec2(motion::follow(&ctx, id.with("x"), spot.x, motion::SMOOTH), motion::follow(&ctx, id.with("y"), spot.y, motion::SMOOTH));
            let corner = list.min + vec2(motion::near(&ctx, spot.x), motion::near(&ctx, spot.y - at + late));
            let rect = Rect::from_min_size(corner, vec2(wide, PICTURE));
            // Only what can be seen, or a thousand pictures would be opened at once.
            if rect.bottom() + 34.0 < list.top() || rect.top() > list.bottom() {
                continue;
            }
            if let Some(wish) = self.small_shot(&inside, rect, shot, &[Wish::Copy, Wish::Draw, Wish::Pin]) {
                wanted = Some((wish, shot.clone()));
            }
            let line = pos2(rect.left() + 3.0, rect.bottom() + 16.0);
            let words = if shot.app.is_empty() { shot.name() } else { shot.app.clone() };
            write(inside.painter(), line, &words, bold(13.0), wide - if shot.can_undo(now) { 125.0 } else { 100.0 }, TEXT);
            let end = pos2(rect.right(), line.y);
            let place = |back: f32, icon: Icon, says: &str| {
                let spot = Rect::from_center_size(end - vec2(back, 0.0), Vec2::splat(24.0));
                let answer = press(&inside, spot, Id::unique((says, &shot.file)), says);
                let lit = near(&ctx, &answer);
                glow(inside.painter(), spot, 7.0, 22, lit);
                draw(inside.painter(), spot.center(), icon, 14.0, 1.5, QUIET.lerp_to_gamma(TEXT, lit));
                answer.clicked()
            };
            let mut back = 54.0;
            if shot.gone {
                if place(11.0, Icon::Trash, "Forget it") {
                    self.forget_link(&shot.file);
                }
                back -= 25.0;
            } else {
                if place(11.0, Icon::Trash, "To the Recycle Bin") {
                    self.throw(&shot.file);
                }
                if place(36.0, Icon::Folder, "Show in folder") {
                    self.machine.show(&shot.file);
                }
            }
            if shot.can_undo(now) {
                if place(back + 7.0, Icon::Unlink, "Take it offline") {
                    self.take_offline(&shot.file);
                }
                back += 25.0;
            }
            write_to(inside.painter(), end - vec2(back, 0.0), &snap::shots::ago(shot.at, now), medium(12.5), 60.0, QUIET);
        }
        scroll_bar(ui.painter(), list.translate(vec2(12.0, 0.0)), all, at);
        if let Some((wish, shot)) = wanted {
            self.grant_shot(wish, &shot);
        }
    }

    fn no_shots(&mut self, ui: &egui::Ui, room: Rect) {
        let middle = pos2(room.center().x, (room.bottom() - 170.0).min(236.0));
        let painter = ui.painter();
        // A few empty frames with the app's own in front.
        for (by, wide, strong) in [(-118.0, 128.0, 15), (118.0, 128.0, 15), (0.0, 168.0, 34)] {
            let rect = Rect::from_center_size(middle + vec2(by, 0.0), vec2(wide, wide * 0.64));
            painter.rect(rect, round(12.0), CARD, Stroke::new(1.0, white(strong)), egui::StrokeKind::Inside);
        }
        frame_and_sun(painter, Rect::from_center_size(middle, Vec2::splat(74.0)));
        write_mid(painter, middle + vec2(0.0, 88.0), "Your shots land here", bold(17.0), 300.0, TEXT);
        let words = "Take one";
        let wide = button_width(ui, words, true) + 8.0;
        if button(ui, Rect::from_center_size(middle + vec2(0.0, 132.0), vec2(wide, 36.0)), Id::unique("take one"), words, Some(Icon::Area), Kind::Main, true) {
            self.start(Job::Area, false);
        }
    }

    // ------------------------------------------------------------ about

    fn about_page(&mut self, ui: &egui::Ui, room: Rect) {
        let painter = ui.painter();
        let middle = pos2(room.center().x, (room.bottom() - 318.0).min(172.0));
        mark(painter, middle, 88.0);
        write_mid(painter, middle + vec2(0.0, 72.0), NAME, bold(22.0), 200.0, TEXT);
        write_mid(painter, middle + vec2(0.0, 96.0), &format!("Version {VERSION}"), medium(13.0), 200.0, QUIET);
        let now = self.now();
        let week = self.shots.all.iter().filter(|shot| now.saturating_sub(shot.at) < 7 * 86_400).count();
        let tiles = [
            (Icon::Photos, VIOLET, self.shots.all.len().to_string(), "Shots"),
            (Icon::Calendar, ORANGE, week.to_string(), "This week"),
            if self.linked() { (Icon::Link, TEAL, "Offline".to_owned(), "But for your links") } else { (Icon::Lock, LEAF, "Offline".to_owned(), "Never uploads") },
        ];
        let top = middle.y + 130.0;
        const WIDE: f32 = 132.0;
        let left = room.center().x - (3.0 * WIDE + 20.0) / 2.0;
        if notice::has_card(&self.updates) {
            notice::card(ui, Rect::from_min_size(pos2(left, top), vec2(3.0 * WIDE + 20.0, 104.0)), &self.updates, NAME);
        } else {
            for (at, (icon, colour, number, words)) in tiles.into_iter().enumerate() {
                let rect = Rect::from_min_size(pos2(left + at as f32 * (WIDE + 10.0), top), vec2(WIDE, 104.0));
                card(painter, rect);
                badge(painter, rect.min + vec2(27.0, 27.0), icon, colour, 26.0);
                write(painter, rect.min + vec2(14.0, 62.0), &number, bold(17.0), WIDE - 28.0, TEXT);
                write(painter, rect.min + vec2(14.0, 83.0), words, medium(12.5), WIDE - 28.0, QUIET);
            }
        }
        if notice::switch(ui, Rect::from_min_size(pos2(left, top + 116.0), vec2(3.0 * WIDE + 20.0, notice::SWITCH)), &self.updates) {
            self.sound(Sound::Tick);
        }
    }
}
