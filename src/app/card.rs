//! The small card in a corner after a shot: what it looks like, what became of it, and what else can be done with it.

use super::*;
use egui::{CornerRadius, CursorIcon, StrokeKind};
use snap::prefs::{CardClick, Corner};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

const EDGE: f32 = 8.0;
const FOOT: f32 = 44.0;
const TILES: f32 = 72.0;

/// What's wanted with a shot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Wish { Draw, Copy, Pin, Words, Save, Play, Bin, Link, Cut }

impl Wish {
    pub fn look(self) -> (Icon, Color32, &'static str) {
        match self {
            Self::Draw => (Icon::Pen, BLUE, "Draw"),
            Self::Copy => (Icon::Copy, VIOLET, "Copy"),
            Self::Pin => (Icon::Pin, PINK, "Pin"),
            Self::Words => (Icon::Words, ORANGE, "Copy text"),
            Self::Save => (Icon::Save, LEAF, "Save"),
            Self::Play => (Icon::Play, BLUE, "Play"),
            Self::Cut => (Icon::Scissors, AMBER, "Cut"),
            Self::Bin => (Icon::Trash, RED, popup::here("To the Recycle Bin", "To the trash")),
            Self::Link => (Icon::Link, TEAL, "Copy a link"),
        }
    }
}

enum What {
    Shot(TextureHandle),
    Words(String),
    Colour([u8; 3], String),
    Wrong(String),
}

pub struct Card {
    pub taken: Taken,
    what: What,
    /// What has already been done with it.
    pub(super) done: Vec<&'static str>,
    /// Its link is being made, and until then it stays.
    pub(super) linking: bool,
    /// How much of it has been sent, in percent.
    pub(super) sent: Arc<AtomicU32>,
    /// It's a recording that's being cut.
    pub(super) cut: Option<cut::Cut>,
    /// Nothing was done by itself, so it waits for an answer.
    asks: bool,
    /// When it goes, in the time of its frames.
    pub(super) until: Option<f64>,
    /// How many it has drawn since it was laid down.
    pub(super) frames: u32,
}

impl Card {
    pub fn of(ctx: &egui::Context, taken: Taken, copied: bool, words: Option<String>, asks: bool) -> Self {
        // No bigger than what can be seen of it.
        let part = (800.0 / taken.picture.width() as f32).max(500.0 / taken.picture.height() as f32).min(1.0);
        let less = |many: u32| ((many as f32 * part) as u32).clamp(1, 4096);
        let small = image::imageops::thumbnail(&*taken.picture, less(taken.picture.width()), less(taken.picture.height()));
        let mut done = Vec::new();
        if copied {
            done.push("Copied");
        }
        if words.is_some() {
            done.push("Text copied");
        }
        if taken.saved.is_some() {
            done.push("Saved");
        }
        Self { what: What::Shot(bake::texture(ctx, "card", &small)), taken, done, linking: false, sent: Arc::default(), cut: None, asks, until: None, frames: 0 }
    }

    fn plain(what: What) -> Self {
        Self { taken: Taken::default(), what, done: Vec::new(), linking: false, sent: Arc::default(), cut: None, asks: false, until: None, frames: 0 }
    }

    pub fn words(words: String) -> Self {
        Self::plain(What::Words(words))
    }

    pub fn colour(colour: [u8; 3], code: String) -> Self {
        Self::plain(What::Colour(colour, code))
    }

    pub fn wrong(why: String) -> Self {
        Self::plain(What::Wrong(why))
    }

    /// Whether it still asks what should happen.
    pub fn waits(&self) -> bool {
        self.asks
    }

    /// This is what's on the clipboard now, and nothing else any more. None if it's something that somebody copied elsewhere.
    pub(super) fn copied(&mut self, words: Option<&'static str>) {
        self.done.retain(|done| !done.to_lowercase().contains("copied") && *done != "Link ready");
        self.done.push(words.unwrap_or("Link ready"));
    }

    /// As one sentence.
    fn did(&self) -> String {
        let all = self.done.join(", ");
        all.chars().take(1).chain(all.to_lowercase().chars().skip(1)).collect()
    }

    /// Without the room for its shadow.
    fn size(&self, big: bool) -> Vec2 {
        let wide = if big { 384.0 } else { 288.0 };
        match self.what {
            What::Shot(_) => {
                let shape = self.taken.picture.height() as f32 / self.taken.picture.width().max(1) as f32;
                let inner = wide - 2.0 * EDGE;
                vec2(wide, (inner * shape).clamp(inner * 0.3, inner * 0.72).round() + EDGE + if self.cut.is_some() { cut::FOOT } else if self.asks { TILES + 2.0 * EDGE } else { FOOT })
            }
            What::Words(_) => vec2(288.0, 100.0),
            _ => vec2(288.0, 64.0),
        }
    }
}

impl App {
    /// The card with the room for its shadow.
    pub(super) fn card_size(&self) -> Vec2 {
        self.card.as_ref().map_or(Vec2::ZERO, |card| card.size(self.prefs.card_big)) + Vec2::splat(2.0 * ROOM)
    }

    pub(super) fn draw_card(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let whole = self.card_size();
        let pixels = (whole * ctx.pixels_per_point()).round();
        let right = matches!(self.prefs.corner, Corner::Right | Corner::TopRight);
        let bottom = matches!(self.prefs.corner, Corner::Right | Corner::Left);
        self.window.rest((pixels.x as i32, pixels.y as i32), right, bottom);
        let Some(mut card) = self.card.take() else { return };
        card.frames += 1;
        match card.frames {
            ..3 => ctx.request_repaint(),
            3 => self.window.uncover(),
            _ => {}
        }
        let sheet = Rect::from_min_size(Pos2::ZERO, whole).shrink(ROOM);
        let over = ctx.input(|i| i.pointer.hover_pos()).is_some_and(|at| sheet.contains(at));
        let time = ctx.input(|i| i.time);
        // It waits as long as it's pointed at, or something is being said on it.
        let stays = f64::from(self.prefs.card_stays);
        if over || card.linking || self.toast.is_some() || card.until.is_none() {
            card.until = Some(time + if over { stays.min(1.5) } else { stays });
        }
        let left = if card.asks || card.cut.is_some() || stays == 0.0 { f64::INFINITY } else { card.until.unwrap_or(time) - time };
        if left <= 0.0 {
            return self.put_card_away();
        }
        let long = f64::from(motion::SMOOTH);
        if left.is_finite() {
            if left > long || motion::calm() { ctx.request_repaint_after(Duration::from_secs_f64((left - long).max(0.016))) } else { ctx.request_repaint() }
        }
        let open = motion::run(&ctx, opening(), motion::SMOOTH).map_or(1.0, |gone| motion::ease(gone / motion::SMOOTH));
        let there = if motion::calm() { 1.0 } else { open.min(motion::ease((left / long).min(1.0) as f32)) };
        let mut wish = None;
        let mut click = None;
        let mut way = None;
        if let Some(why) = card.cut.as_mut().and_then(|cut| cut.look(&ctx)) {
            card.cut = None;
            self.card = Some(card);
            return self.say_bad(why);
        }
        let mut close = false;
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            let by = motion::near(ui.ctx(), 10.0 * (1.0 - there)) * if bottom { 1.0 } else { -1.0 };
            let sheet = sheet.translate(vec2(0.0, by));
            ui.multiply_opacity(there);
            look::sheet(ui.painter(), sheet);
            match &card.what {
                What::Shot(picture) if card.cut.is_some() => {
                    let frame = Rect::from_min_max(sheet.min + Vec2::splat(EDGE), pos2(sheet.right() - EDGE, sheet.bottom() - cut::FOOT));
                    way = card.cut.as_mut().and_then(|cut| cut.draw(ui, frame, picture));
                }
                What::Shot(picture) => (wish, click) = self.shot_card(ui, sheet, &card, picture),
                What::Words(words) => {
                    badge(ui.painter(), sheet.min + vec2(29.0, 29.0), Icon::Words, ORANGE, 30.0);
                    write(ui.painter(), sheet.min + vec2(54.0, 29.0), "Text copied", bold(14.5), 180.0, TEXT);
                    let mut job = egui::text::LayoutJob::simple(words.clone(), medium(13.0), QUIET, sheet.width() - 32.0);
                    job.wrap.max_rows = 2;
                    let lines = ui.painter().layout_job(job);
                    ui.painter().galley(sheet.min + vec2(16.0, 53.0), lines, QUIET);
                }
                What::Colour([r, g, b], code) => {
                    let chip = Rect::from_center_size(sheet.left_center() + vec2(32.0, 0.0), Vec2::splat(36.0));
                    ui.painter().rect(chip, round(10.0), Color32::from_rgb(*r, *g, *b), Stroke::new(1.0, white(50)), StrokeKind::Inside);
                    write(ui.painter(), sheet.left_center() + vec2(62.0, -9.0), code, bold(14.5), 170.0, TEXT);
                    write(ui.painter(), sheet.left_center() + vec2(62.0, 10.0), "Copied", medium(12.5), 170.0, QUIET);
                }
                What::Wrong(why) => {
                    badge(ui.painter(), sheet.left_center() + vec2(31.0, 0.0), Icon::Cross, RED, 32.0);
                    let lines = ui.painter().layout(why.clone(), bold(13.5), TEXT, sheet.width() - 104.0);
                    ui.painter().galley(pos2(sheet.left() + 58.0, sheet.center().y - lines.size().y / 2.0), lines, TEXT);
                }
            }
            let shot = matches!(card.what, What::Shot(_));
            let seen = motion::turn(ui.ctx(), Id::unique("card pointed at"), (over || !shot) && card.cut.is_none(), motion::QUICK);
            if seen > 0.0 {
                let mut ui = part(ui, sheet);
                ui.multiply_opacity(seen);
                let at = if shot || matches!(card.what, What::Words(_)) { sheet.right_top() + vec2(-26.0, 26.0) } else { sheet.right_center() - vec2(26.0, 0.0) };
                if shot {
                    ui.painter().circle_filled(at, 13.0, Color32::from_black_alpha(150));
                }
                close = icon_button(&ui, at, 26.0, Icon::Cross, "Close").clicked();
            }
            self.draw_toast(ui, sheet);
        });
        // As on ShareX's: the other button puts it away.
        let back = over && ctx.input(|i| i.pointer.secondary_clicked() || i.key_pressed(Key::Escape));
        if card.cut.is_some() {
            // One thing at a time: first it's a card again.
            (close, way) = (false, if back { Some(cut::Way::Back) } else { way });
        }
        close |= back && card.cut.is_none();
        if close {
            return self.put_card_away();
        }
        let taken = card.taken.clone();
        if card.asks && wish.is_some() {
            card.asks = false;
            card.until = None;
        }
        self.card = Some(card);
        if let Some(way) = way {
            return self.cut_way(way);
        }
        match click {
            // That's what its sign says.
            Some(way) if taken.reel.is_some() && way != CardClick::Folder => wish = Some(Wish::Play),
            Some(CardClick::Draw) => wish = Some(Wish::Draw),
            Some(CardClick::Copy) => wish = Some(Wish::Copy),
            Some(way @ (CardClick::Open | CardClick::Folder)) => match &taken.saved {
                Some(file) => {
                    if way == CardClick::Open { self.machine.open(file) } else { self.machine.show(file) }
                    return self.put_card_away();
                }
                // There's no file, so the next best thing.
                None => wish = Some(Wish::Draw),
            },
            _ => {}
        }
        if let Some(wish) = wish {
            if wish == Wish::Save && let Some(file) = &taken.saved {
                self.machine.show(file);
                return self.put_card_away();
            }
            self.sound(Sound::Tick);
            if wish == Wish::Cut {
                return self.begin_cut();
            }
            self.grant(wish, taken);
            // It's elsewhere now.
            if matches!(wish, Wish::Play | Wish::Bin) {
                self.put_card_away();
            }
        }
    }

    fn shot_card(&self, ui: &egui::Ui, sheet: Rect, card: &Card, picture: &TextureHandle) -> (Option<Wish>, Option<CardClick>) {
        let ctx = ui.ctx();
        let painter = ui.painter();
        let foot = if card.asks { TILES + 2.0 * EDGE } else { FOOT };
        let frame = Rect::from_min_max(sheet.min + Vec2::splat(EDGE), pos2(sheet.right() - EDGE, sheet.bottom() - foot));
        let answer = press(ui, frame, Id::unique("card picture"), "The shot");
        painter.rect_filled(frame, round(9.0), Color32::from_black_alpha(80));
        // All of it if it's nearly the same shape, or else as much as there's room for.
        let (have, want) = (picture.resolution_vec2(), frame.size());
        let whole = (want.x / have.x).min(want.y / have.y);
        if (have * whole).x / want.x > 0.6 && (have * whole).y / want.y > 0.6 {
            let rect = Rect::from_center_size(frame.center(), have * whole);
            let radius = if (rect.size() - want).length() < 2.0 { 9.0 } else { 3.0 };
            super::cover(painter, rect, round(radius), picture, Color32::WHITE);
        } else {
            super::cover(painter, frame, CornerRadius::same(9), picture, Color32::WHITE);
        }
        painter.rect_stroke(frame, round(9.0), Stroke::new(1.0, white(26)), StrokeKind::Inside);
        glow(painter, frame, 9.0, 20, near(ctx, &answer));
        if answer.hovered() && (card.taken.reel.is_some() || self.prefs.card_click != CardClick::Nothing) {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        }
        if let Some((long, bytes)) = card.taken.reel {
            play_sign(painter, frame.center(), 22.0, near(ctx, &answer));
            time_chip(painter, frame.right_bottom() - vec2(8.0, 8.0), &format!("{}  ·  {}", snap::shots::time(long.into()), snap::shots::weight(bytes)));
        }
        if card.linking || !card.done.is_empty() {
            let part = card.sent.load(Relaxed);
            let words = if card.linking && (1..100).contains(&part) { format!("Sending {part}%") } else if card.linking { "Making a link".into() } else { card.did() };
            let galley = painter.layout_no_wrap(words, bold(12.0), Color32::WHITE);
            let chip = Rect::from_min_size(frame.left_bottom() + vec2(8.0, -32.0), galley.size() + vec2(33.0, 9.0));
            painter.rect_filled(chip, round(12.0), Color32::from_black_alpha(178));
            if card.linking {
                draw(painter, chip.left_center() + vec2(14.0, 0.0), Icon::Link, 12.0, 1.8, Color32::WHITE);
            } else {
                draw(painter, chip.left_center() + vec2(14.0, 0.0), Icon::Tick, 12.0, 2.4, GREEN);
            }
            painter.galley(pos2(chip.left() + 23.0, chip.center().y - galley.size().y / 2.0), galley, Color32::WHITE);
        }
        let mut wish = None;
        if card.asks {
            let all = [Wish::Copy, Wish::Save, Wish::Draw, Wish::Pin];
            let wide = (frame.width() - 3.0 * EDGE) / 4.0;
            for (at, which) in all.into_iter().enumerate() {
                let rect = Rect::from_min_size(pos2(frame.left() + at as f32 * (wide + EDGE), frame.bottom() + EDGE), vec2(wide, TILES));
                let (icon, colour, words) = which.look();
                if square(ui, rect, icon, colour, words) {
                    wish = Some(which);
                }
            }
        } else {
            let mut all = if card.taken.reel.is_some() { vec![Wish::Cut, Wish::Copy, Wish::Save, Wish::Bin] } else { vec![Wish::Draw, Wish::Copy, Wish::Words, Wish::Pin, Wish::Save] };
            if self.linked() {
                all.insert(2, Wish::Link);
            }
            // Once there's a link, its button says what it does, and the others move aside for it.
            let grown = motion::turn(ctx, Id::unique("card has a link"), !card.linking && self.link_of(&card.taken).is_some(), motion::QUICK);
            let wide = frame.width() / all.len() as f32;
            let words_wide = layout(painter, "Copy link", bold(12.5), f32::INFINITY, TEXT).size().x;
            let pill = egui::lerp(wide..=words_wide + 44.0, grown);
            let others = if grown > 0.0 { (frame.width() - pill) / (all.len() - 1) as f32 } else { wide };
            let mut left = frame.left();
            for which in all {
                let (mut icon, _, mut words) = which.look();
                if which == Wish::Save && card.taken.saved.is_some() {
                    (icon, words) = (Icon::Folder, "Show in folder");
                }
                let wide = if which == Wish::Link { pill } else { others };
                let rect = Rect::from_min_max(pos2(left, frame.bottom() + 4.0), pos2(left + wide, sheet.bottom() - 4.0));
                left += wide;
                if which == Wish::Link && grown > 0.0 {
                    words = "Copy link";
                }
                let answer = press(ui, rect, Id::unique(("card", which)), words);
                let lit = near(ctx, &answer);
                if which == Wish::Link && grown > 0.0 {
                    if link_pill(ui, rect, &answer, lit, grown, words_wide) {
                        wish = Some(which);
                    }
                    continue;
                }
                glow(painter, rect.shrink2(vec2(4.0, 1.0)), 9.0, 24, lit);
                draw(painter, rect.center(), icon, 17.0, 1.5, QUIET.lerp_to_gamma(TEXT, lit));
                if answer.clicked() {
                    wish = Some(which);
                }
            }
        }
        (wish, answer.clicked().then_some(self.prefs.card_click))
    }

    pub(super) fn put_card_away(&mut self) {
        (self.card, self.toast) = (None, None);
        self.window.hide();
        self.come_back();
        self.next_card();
    }
}

/// The link's button once it has words. It grows out of the small drawing that was there.
fn link_pill(ui: &egui::Ui, rect: Rect, answer: &egui::Response, lit: f32, grown: f32, words_wide: f32) -> bool {
    let painter = ui.painter();
    let whole = Rect::from_center_size(rect.center(), vec2(words_wide + 38.0, 28.0));
    let pill = Rect::from_center_size(rect.center(), vec2(egui::lerp(28.0..=whole.width(), grown), 28.0));
    painter.rect_filled(pill, round(14.0), BLUE.lerp_to_gamma(Color32::WHITE, 0.12 * lit).gamma_multiply(grown));
    focused(painter, pill.expand(2.0), 16.0, answer);
    let ink = QUIET.lerp_to_gamma(Color32::WHITE, grown);
    draw(painter, pos2(egui::lerp(rect.center().x..=whole.left() + 17.0, grown), rect.center().y), Icon::Link, egui::lerp(17.0..=14.0, grown), egui::lerp(1.5..=1.8, grown), ink);
    let words = layout(painter, "Copy link", bold(12.5), f32::INFINITY, ink.gamma_multiply(((grown - 0.5) * 2.0).clamp(0.0, 1.0)));
    painter.galley(pos2(whole.left() + 28.0, whole.center().y - words.size().y / 2.0), words, ink);
    answer.clicked()
}
