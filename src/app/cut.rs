//! Cutting a recording, on its card: what's in it lies side by side, both ends can be dragged, and what's between them is kept.

use super::*;
use egui::{CornerRadius, CursorIcon, StrokeKind};
use snap::{
    cut::{self, About, CALLED_OFF, LEAST, Order, Seen},
    film::{Made, Reel},
};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

const EDGE: f32 = 8.0;
const STRIP: f32 = 47.0;
const GAP: f32 = 12.0;
const BUTTON: f32 = 36.0;
/// How wide what's dragged is.
const GRIP: f32 = 11.0;
const MANY: usize = 7;
/// What's under the picture.
pub(super) const FOOT: f32 = GAP + STRIP + GAP + BUTTON + GAP;

/// One that's being cut right now: how far it is in percent, and what ends it.
#[derive(Clone, Default)]
pub struct Cutting {
    done: Arc<AtomicU32>,
    pub(super) stop: Arc<AtomicBool>,
}

pub struct Cut {
    /// Nobody listens any more once this is gone, and then the file is closed too.
    orders: mpsc::Sender<Order>,
    seen: mpsc::Receiver<Seen>,
    about: Option<About>,
    strip: Vec<Option<TextureHandle>>,
    frame: Option<TextureHandle>,
    /// What's kept, in seconds.
    pub(super) part: [f64; 2],
    /// Where it is while it plays.
    plays: Option<f64>,
    pub(super) busy: Option<Cutting>,
    wrong: bool,
}

/// What was pressed.
pub enum Way {
    Back,
    Keep(Duration, Duration),
}

fn at(seconds: f64) -> Duration {
    Duration::from_secs_f64(seconds.max(0.0))
}

impl Cut {
    pub(super) fn of(machine: Arc<dyn Machine>, ctx: egui::Context, file: PathBuf) -> Self {
        let (orders, ordered) = mpsc::channel();
        let (tell, seen) = mpsc::channel();
        std::thread::spawn(move || {
            let said = tell.clone();
            let tell = move |seen: Seen| {
                let _ = tell.send(seen);
                ctx.request_repaint();
            };
            let work = || match machine.look_into(&file) {
                Ok(mut source) => cut::show(&mut *source, cut::Wish { frame: (760, 560), strip: (220, 120), many: MANY }, &ordered, &tell),
                Err(why) => tell(Seen::Wrong(why)),
            };
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).is_err() {
                let _ = said.send(Seen::Wrong("Something went wrong".into()));
            }
        });
        Self { orders, seen, about: None, strip: vec![None; MANY], frame: None, part: [0.0; 2], plays: None, busy: None, wrong: false }
    }

    fn long(&self) -> f64 {
        self.about.map_or(0.0, |about| about.long.as_secs_f64())
    }

    /// Whether there's anything to leave out.
    fn cuts(&self) -> bool {
        self.about.is_some() && !self.wrong && (self.part[0] > 0.05 || self.part[1] < self.long() - 0.05)
    }

    /// Takes in what was seen since. Says so if it can't be read.
    pub(super) fn look(&mut self, ctx: &egui::Context) -> Option<String> {
        let mut why = None;
        while let Ok(seen) = self.seen.try_recv() {
            match seen {
                Seen::About(about) => (self.about, self.part) = (Some(about), [0.0, about.long.as_secs_f64()]),
                Seen::Strip(which, picture) => self.strip[which] = Some(bake::texture(ctx, "strip", &picture)),
                Seen::Frame(picture, now) => {
                    self.frame = Some(bake::texture(ctx, "cut", &picture));
                    if self.plays.is_some() {
                        self.plays = Some(now.as_secs_f64());
                    }
                }
                Seen::Over => self.plays = None,
                Seen::Wrong(what) => (self.wrong, why) = (true, Some(what)),
            }
        }
        why
    }

    #[cfg(test)]
    pub fn is_all_there_for_tests(&self) -> bool {
        self.strip.iter().all(Option::is_some)
    }

    #[cfg(test)]
    pub fn is_playing_for_tests(&self) -> Option<f64> {
        self.plays
    }

    fn still(&mut self) {
        if self.plays.take().is_some() {
            let _ = self.orders.send(Order::Still);
        }
    }

    /// Shows what that end leaves: the first frame, or the last.
    fn peek(&mut self, end: usize) {
        self.plays = None;
        let back = if end == 1 { 0.5 / f64::from(self.about.map_or(30, |about| about.rate)) } else { 0.0 };
        let _ = self.orders.send(Order::Peek(at(self.part[end] - back)));
    }

    fn put(&mut self, end: usize, to: f64) {
        let least = LEAST.as_secs_f64().min(self.long());
        let to = if end == 0 { to.clamp(0.0, (self.part[1] - least).max(0.0)) } else { to.clamp((self.part[0] + least).min(self.long()), self.long()) };
        if to != self.part[end] {
            self.part[end] = to;
            self.peek(end);
        }
    }

    /// Everything on the card but its picture's own shape. `frame` is where the picture goes.
    pub(super) fn draw(&mut self, ui: &egui::Ui, frame: Rect, first: &TextureHandle) -> Option<Way> {
        let (ctx, painter) = (ui.ctx().clone(), ui.painter());
        let busy = self.busy.is_some();
        let answer = press(ui, frame, Id::unique("cut picture"), if self.plays.is_some() { "Stop" } else { "Play this part" });
        painter.rect_filled(frame, round(9.0), Color32::from_black_alpha(80));
        super::cover(painter, frame, CornerRadius::same(9), self.frame.as_ref().unwrap_or(first), Color32::WHITE);
        painter.rect_stroke(frame, round(9.0), Stroke::new(1.0, white(26)), StrokeKind::Inside);
        focused(painter, frame, 9.0, &answer);
        let ready = self.about.is_some() && !self.wrong && !busy;
        let sign = motion::turn(&ctx, Id::unique("cut sign"), ready && self.plays.is_none(), motion::QUICK);
        if sign > 0.0 {
            let mut painter = painter.clone();
            painter.multiply_opacity(sign);
            play_sign(&painter, frame.center(), 18.0 * (0.8 + 0.2 * sign), near(&ctx, &answer));
        }
        if ready && answer.hovered() {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        }
        if ready && (answer.clicked() || ctx.input(|i| i.key_pressed(Key::Space)) && ctx.memory(|m| m.focused().is_none())) {
            if self.plays.is_some() {
                self.still();
            } else {
                self.plays = Some(self.part[0]);
                let _ = self.orders.send(Order::Play(at(self.part[0]), at(self.part[1])));
            }
        }
        if self.about.is_some() {
            time_chip(painter, frame.right_bottom() - vec2(8.0, 8.0), &snap::shots::time(((self.part[1] - self.part[0]).round() as u64).max(1)));
        }

        // What's in it, with the ends beside the first and the last of it.
        let strip = Rect::from_min_size(pos2(frame.left(), frame.bottom() + GAP), vec2(frame.width(), STRIP));
        self.draw_strip(ui, strip, ready);

        let row = Rect::from_min_size(pos2(frame.left(), strip.bottom() + GAP), vec2(frame.width(), BUTTON));
        let wide = (row.width() - EDGE) / 2.0;
        let back = button(ui, row.with_max_x(row.left() + wide), Id::unique("cut back"), "Cancel", None, Kind::Quiet, true);
        let words = self.busy.as_ref().map_or("Keep this part".to_owned(), |busy| format!("Cutting {}%", busy.done.load(Relaxed).min(99)));
        let keep = button(ui, row.with_min_x(row.right() - wide), Id::unique("cut keep"), &words, None, Kind::Blue, self.cuts() && !busy);
        if busy {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        let enter = ready && self.cuts() && ctx.input(|i| i.key_pressed(Key::Enter)) && ctx.memory(|m| m.focused().is_none());
        if keep || enter {
            self.still();
            return Some(Way::Keep(at(self.part[0]), at(self.part[1])));
        }
        back.then_some(Way::Back)
    }

    fn draw_strip(&mut self, ui: &egui::Ui, strip: Rect, ready: bool) {
        let (ctx, painter) = (ui.ctx().clone(), ui.painter());
        painter.rect_filled(strip, round(9.0), white(14));
        // The grips stand outside of what they hold, so there's room for both.
        let inner = strip.shrink2(vec2(GRIP, 0.0));
        let wide = inner.width() / MANY as f32;
        for (which, picture) in self.strip.iter().enumerate() {
            let there = motion::turn(&ctx, Id::unique(("strip", which)), picture.is_some(), motion::QUICK);
            if let Some(picture) = picture {
                let left = inner.left() + which as f32 * wide;
                let rect = Rect::from_x_y_ranges(left..=left + wide, strip.shrink(3.0).y_range());
                super::cover(painter, rect.intersect(inner), CornerRadius::ZERO, picture, Color32::WHITE.gamma_multiply(there));
                if which > 0 {
                    painter.vline(left, rect.y_range(), Stroke::new(1.0, Color32::from_black_alpha(140)));
                }
            }
        }
        let long = self.long();
        if long <= 0.0 {
            return;
        }
        let place = |seconds: f64| inner.left() + (seconds / long) as f32 * inner.width();
        let mut lit = 0.0_f32;
        for end in [0, 1] {
            let middle = place(self.part[end]) + if end == 0 { -GRIP / 2.0 } else { GRIP / 2.0 };
            let id = Id::unique(("grip", end));
            let rect = Rect::from_center_size(pos2(middle, strip.center().y), vec2(GRIP + 13.0, STRIP + 8.0));
            // When they're close together each has the half on its own side.
            let rect = if end == 0 { rect.with_max_x(rect.right().min((place(self.part[0]) + place(self.part[1])) / 2.0)) } else { rect.with_min_x(rect.left().max((place(self.part[0]) + place(self.part[1])) / 2.0)) };
            let answer = ui.interact(rect, id, if ready { Sense::drag() } else { Sense::hover() });
            answer.widget_info(|| egui::WidgetInfo::slider(ready, self.part[end], if end == 0 { "Start" } else { "End" }));
            if !ready {
                continue;
            }
            if answer.hovered() || answer.dragged() {
                ctx.set_cursor_icon(CursorIcon::ResizeHorizontal);
            }
            // It stays under the finger at the spot where it was taken.
            let off = id.with("off");
            if answer.drag_started() || answer.is_pointer_button_down_on() && !answer.dragged() {
                let by = answer.interact_pointer_pos().map_or(0.0, |at| at.x - place(self.part[end]));
                ctx.data_mut(|data| data.insert_temp(off, by));
            } else if let Some(pointer) = answer.interact_pointer_pos().filter(|_| answer.dragged()) {
                let by = ctx.data(|data| data.get_temp::<f32>(off)).unwrap_or(0.0);
                self.put(end, f64::from((pointer.x - by - inner.left()) / inner.width()) * long);
            }
            if answer.has_focus() {
                ctx.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
                let step = ctx.input(|i| i32::from(i.key_pressed(Key::ArrowRight)) - i32::from(i.key_pressed(Key::ArrowLeft)));
                if step != 0 {
                    self.put(end, self.part[end] + 0.1 * f64::from(step));
                }
            }
            lit = lit.max(near(&ctx, &answer)).max(f32::from(u8::from(answer.dragged())));
        }
        let (left, right) = (place(self.part[0]), place(self.part[1]));
        let dark = Color32::from_black_alpha(165);
        painter.rect_filled(Rect::from_x_y_ranges(strip.left()..=left, strip.y_range()), CornerRadius { nw: 9, sw: 9, ne: 0, se: 0 }, dark);
        painter.rect_filled(Rect::from_x_y_ranges(right..=strip.right(), strip.y_range()), CornerRadius { nw: 0, sw: 0, ne: 9, se: 9 }, dark);
        if let Some(now) = self.plays {
            painter.vline(place(now.clamp(self.part[0], self.part[1])), strip.shrink(3.0).y_range(), Stroke::new(2.0, Color32::WHITE));
        }
        let gold = AMBER.lerp_to_gamma(Color32::from_rgb(0xFF, 0xD9, 0x8F), 0.5 * lit);
        for y in [strip.top() + 1.5, strip.bottom() - 1.5] {
            painter.hline(left - 0.5..=right + 0.5, y, Stroke::new(3.0, gold));
        }
        for (grip, corners) in [(Rect::from_x_y_ranges(left - GRIP..=left, strip.y_range()), CornerRadius { nw: 8, sw: 8, ne: 0, se: 0 }), (Rect::from_x_y_ranges(right..=right + GRIP, strip.y_range()), CornerRadius { nw: 0, sw: 0, ne: 8, se: 8 })] {
            painter.rect_filled(grip, corners, gold);
            painter.vline(grip.center().x, grip.center().y - 7.0..=grip.center().y + 7.0, Stroke::new(2.0, Color32::from_black_alpha(150)));
        }
    }
}

/// Makes the new file beside the old one. That one is only touched once this is all there.
fn cut_out(machine: &dyn Machine, file: &Path, (from, to): (Duration, Duration), quality: u32, how: &Cutting) -> Result<Made, String> {
    let reel = if file.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("gif")) { Reel::Gif } else { Reel::Video };
    let (folder, name) = (file.parent().ok_or("That isn’t a file name")?, file.file_stem().ok_or("That isn’t a file name")?.to_string_lossy().into_owned());
    let name = if name.ends_with(" cut") { name } else { format!("{name} cut") };
    let part = names::free(folder, &name, &format!("{}.part", reel.ending()), |path| path.exists());
    let work = || -> Result<(About, RgbaImage), String> {
        let mut source = machine.look_into(file)?;
        let about = source.about();
        let sink = machine.sink(&part, reel, about, quality)?;
        let first = cut::keep(&mut *source, sink, from, to.min(about.long), &mut |done| {
            how.done.store(done, Relaxed);
            !how.stop.load(Relaxed)
        })?;
        Ok((about, first))
    };
    let mut went = work();
    if went.as_ref().is_err_and(|why| why != CALLED_OFF && !why.contains("disk")) {
        // If the graphics card gave up, it's done without it now.
        went = work();
    }
    let done = went.and_then(|(about, first)| {
        let to_file = names::free(folder, &name, reel.ending(), |path| path.exists());
        snap::disk::patiently(|| std::fs::rename(&part, &to_file)).map_err(|e| format!("Couldn’t save: {e}"))?;
        let bytes = std::fs::metadata(&to_file).map_or(0, |about| about.len());
        Ok(Made { file: to_file, wide: about.wide, high: about.high, long: to.min(about.long).saturating_sub(from), bytes, first, but: None })
    });
    if done.is_err() {
        let _ = snap::disk::patiently(|| std::fs::remove_file(&part));
    }
    done
}

impl App {
    /// The scissors were pressed.
    pub(super) fn begin_cut(&mut self) {
        let (machine, ctx) = (self.machine.clone(), self.ctx.clone());
        if let Some(card) = &mut self.card
            && let Some(file) = card.taken.saved.clone().filter(|_| card.taken.reel.is_some())
        {
            card.cut = Some(self::Cut::of(machine, ctx, file));
        }
    }

    pub(super) fn cut_way(&mut self, way: Way) {
        let quality = self.prefs.film_quality;
        let Some(card) = &mut self.card else { return };
        let Some(cut) = &mut card.cut else { return };
        match way {
            Way::Back => match cut.busy.take() {
                Some(busy) => busy.stop.store(true, Relaxed),
                None => card.cut = None,
            },
            Way::Keep(from, to) => {
                let Some(file) = card.taken.saved.clone() else { return };
                let how = Cutting::default();
                cut.busy = Some(how.clone());
                let copied = card.done.contains(&"Copied");
                self.cutting = Some(how.stop.clone());
                self.sound(Sound::Tick);
                self.aside_with(self.saving.clone(), move |machine| {
                    let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cut_out(machine, &file, (from, to), quality, &how)));
                    News::Trimmed(file, copied, made.unwrap_or_else(|_| Err("Something went wrong".into())))
                });
            }
        }
    }

    /// The part is a file of its own now, or it isn't. Only then the whole one goes, and to the Recycle Bin.
    pub(super) fn trimmed(&mut self, file: &Path, copied: bool, made: Result<Made, String>) {
        self.cutting = None;
        let made = match made {
            Ok(made) => made,
            Err(why) => {
                if let Some(cut) = self.card.as_mut().filter(|card| card.taken.saved.as_deref() == Some(file)).and_then(|card| card.cut.as_mut()) {
                    cut.busy = None;
                }
                if why != CALLED_OFF {
                    if self.card.is_some() { self.say_bad(why) } else { self.tell_wrong(why) }
                }
                return;
            }
        };
        // The card would hold on to it otherwise.
        let mut game = false;
        if let Some(card) = self.card.as_mut().filter(|card| card.taken.saved.as_deref() == Some(file)) {
            (card.cut, game) = (None, card.taken.game);
        }
        let app = self.shots.all.iter().find(|shot| shot.file == file).map(|shot| shot.app.clone()).unwrap_or_default();
        let old = file.to_owned();
        self.aside(move |machine| {
            // Whoever showed what's in it may still be letting go of it. If something else plays it, it stays.
            let gone = snap::disk::is_let_go(&old, Duration::from_secs(3)) && machine.bin(&old).is_ok();
            News::Binned(old, gone)
        });
        self.keep_film(made, app, game, Some(copied));
    }

    pub(super) fn binned(&mut self, file: &Path, gone: bool) {
        if gone {
            self.forget(|shot| shot.file == file);
            let _ = self.shots.keep();
        } else {
            self.say("The whole one is still there too");
        }
    }
}
