//! The capture screen: everything holds still, the bar is at the top, and an area is dragged out. The same for drawing on a shot later.
//! It works the way ShareX's does, so nothing has to be learned again.

use super::*;
use bake::{Patch, View};
use egui::{CornerRadius, CursorIcon, Modifiers, StrokeKind};
use snap::{
    crop::{Frame, Shape},
    marks::{Ink, NOTHING, Style, Tool, ink, steady},
    prefs::{Code, HELP_ALWAYS},
};

mod crop;

// The sizes and colours of ShareX 22.5, measured on the screen: every button is where the hand expects it.
const CELL: f32 = 44.0;
const HIGH: f32 = 50.0;
/// The second row, with what the tool draws with.
const ROW: f32 = 44.0;
const BREAK: f32 = 17.0;
const LINE: f32 = 36.0;
const BAR: Color32 = Color32::from_rgb(0x22, 0x22, 0x22);
const RIM: Color32 = Color32::from_rgb(0x1F, 0x1F, 0x1F);
const KEY: Color32 = Color32::from_rgb(0x2E, 0x2E, 0x2E);
const LABEL: Color32 = Color32::from_rgb(0x27, 0x27, 0x27);
const INK: Color32 = Color32::from_rgb(0xD8, 0xDA, 0xDB);
const DARK: Color32 = Color32::from_rgb(0x11, 0x11, 0x11);
const AZURE: Color32 = Color32::from_rgb(0x09, 0xAA, 0xFF);
/// Further than this with the button down, and it's a drag instead of a click.
const SHAKE: f32 = 4.0;
/// One dot of the screen in the magnifying glass.
const DOT: f32 = 10.0;

const INKS: [Ink; 12] = [
    [0xF2, 0x3C, 0x3C, 255], [0xFF, 0x95, 0x00, 255], [0xFF, 0xE6, 0x00, 255], [0x34, 0xC1, 0x6B, 255], [0x2F, 0xC4, 0xD6, 255], [0x3F, 0x82, 0xEE, 255],
    [0x8B, 0x7B, 0xFF, 255], [0xF2, 0x5C, 0xA2, 255], [255; 4], [0x9C, 0xA1, 0xA6, 255], [0x3A, 0x3F, 0x44, 255], [0, 0, 0, 255],
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Open { Colour, Fill, Size, Corners, After, Screens, Options }

#[derive(Clone, Debug)]
enum Drag {
    /// From here on an area is dragged out. The second is where the pointer was last, for moving it along with Ctrl.
    Area(Pos2, Pos2),
    Free(Vec<Pos2>),
    /// The area that was dragged out is moved, or one of its corners or edges.
    Shift(Pos2, Box2, (i32, i32)),
    Mark,
    /// A mark is moved, or one of its ends.
    Move(usize, Pos2, Option<(i32, i32)>),
    Bar(Vec2),
    /// The frame of a crop as it was, and which part of it is pulled. None draws a new one.
    Crop(Pos2, Box2, Option<(i32, i32)>),
}

/// What undo goes back to.
struct Step { marks: Vec<Mark>, crop: Box2 }

pub struct Cover {
    job: Job,
    /// A picture that was taken before, to be drawn on.
    pub taken: Option<Taken>,
    grab: Arc<Grab>,
    picture: TextureHandle,
    tool: Tool,
    /// The drawing tool that Tab goes back to.
    before: Tool,
    marks: Vec<Mark>,
    patches: Vec<Option<Patch>>,
    /// What's kept of the picture.
    crop: Box2,
    /// What would be, while that's being chosen.
    frame: Option<Frame>,
    past: Vec<Step>,
    future: Vec<Step>,
    /// A mark is held that hasn't been moved yet, so there's nothing to undo.
    unmoved: bool,
    drag: Option<Drag>,
    /// Dragged out, and waiting for Enter.
    pending: Option<Cut>,
    chosen: Option<usize>,
    /// Letters go into the last mark.
    typing: Option<usize>,
    open: Option<Open>,
    bar_by: Vec2,
    bar_there: bool,
    pointer: Pos2,
    /// How many frames it has drawn.
    frames: u32,
}

/// What it leads to.
enum End { No, Cancel, Settings, Take(Cut), Colour([u8; 3]) }

impl Cover {
    pub fn over(ctx: &egui::Context, grab: Arc<Grab>, job: Job, prefs: &Prefs) -> Self {
        let pointer = pos2(grab.pointer.0 as f32, grab.pointer.1 as f32);
        Self {
            job,
            taken: None,
            picture: bake::texture(ctx, "screen", &grab.picture),
            crop: grab.whole(),
            frame: None,
            grab,
            tool: Tool::Area,
            before: prefs.tool,
            marks: Vec::new(),
            patches: Vec::new(),
            past: Vec::new(),
            future: Vec::new(),
            unmoved: false,
            drag: None,
            pending: None,
            chosen: None,
            typing: None,
            open: None,
            bar_by: Vec2::ZERO,
            bar_there: prefs.bar,
            pointer,
            frames: 0,
        }
    }

    pub fn on(ctx: &egui::Context, taken: Taken, prefs: &Prefs) -> Self {
        let size = (taken.picture.width() as i32, taken.picture.height() as i32);
        let grab = Grab { picture: (*taken.picture).clone(), origin: taken.at, screens: vec![Box2::new(0, 0, size.0, size.1)], ..Default::default() };
        let mut cover = Self::over(ctx, Arc::new(grab), Job::Area, prefs);
        (cover.tool, cover.bar_there, cover.taken) = (prefs.tool, true, Some(taken));
        cover
    }

    /// Before something changes.
    fn note(&mut self) {
        self.past.push(Step { marks: self.marks.clone(), crop: self.crop });
        self.past.drain(..self.past.len().saturating_sub(100));
        self.future.clear();
    }

    /// Lets go of what's being dragged. A mark that was only begun is as if it never was. False if there was nothing.
    fn let_go(&mut self) -> bool {
        let Some(drag) = self.drag.take() else { return false };
        if matches!(drag, Drag::Mark) && self.marks.last().is_some_and(|mark| !mark.counts()) {
            self.marks.pop();
            self.patches.truncate(self.marks.len());
            self.past.pop();
        }
        true
    }

    fn undo(&mut self, ctx: &egui::Context, forward: bool) {
        self.stop_typing();
        // A drag is about a mark that may be gone after this.
        self.let_go();
        if !forward && self.reframed() {
            self.frame = Some(Frame::of(self.crop));
            return;
        }
        let (from, to) = if forward { (&mut self.future, &mut self.past) } else { (&mut self.past, &mut self.future) };
        if let Some(step) = from.pop() {
            to.push(Step { marks: std::mem::replace(&mut self.marks, step.marks), crop: std::mem::replace(&mut self.crop, step.crop) });
            self.frame = self.frame.map(|_| Frame::of(self.crop));
            self.chosen = None;
            self.patch(ctx);
        }
    }

    /// The frame isn't where it was when the crop began.
    fn reframed(&self) -> bool {
        self.frame.is_some_and(|frame| frame.area != self.crop)
    }

    /// After a mark has changed: an effect that lies over it changes with it.
    fn patch(&mut self, ctx: &egui::Context) {
        self.patches = bake::patches(ctx, &self.grab.picture, &self.marks, &self.patches);
    }

    fn remove(&mut self, ctx: &egui::Context, at: usize) {
        self.note();
        self.marks.remove(at);
        (self.chosen, self.typing, self.drag) = (None, None, None);
        self.patch(ctx);
    }

    fn stop_typing(&mut self) {
        if let Some(at) = self.typing.take()
            && self.marks.get(at).is_some_and(|mark| !mark.counts())
        {
            self.marks.remove(at);
            self.patches.truncate(self.marks.len());
            self.past.pop();
        }
    }

    /// The other of the two: dragging out an area, or drawing.
    fn swap(&mut self) {
        if self.taken.is_some() {
            return self.pick(if self.frame.is_some() { self.before } else { Tool::Crop });
        }
        // There's nothing to draw on something that moves.
        if self.job.takes_time() {
            return;
        }
        self.stop_typing();
        if self.tool.is_area() {
            self.tool = self.before;
        } else {
            (self.before, self.tool) = (self.tool, Tool::Area);
        }
        self.chosen = None;
    }

    pub fn pick(&mut self, tool: Tool) {
        if tool == Tool::Crop && self.frame.is_some() {
            return;
        }
        self.stop_typing();
        self.crop_it();
        if !self.tool.is_area() {
            self.before = self.tool;
        }
        (self.tool, self.chosen, self.pending) = (tool, None, None);
        self.frame = (tool == Tool::Crop).then(|| Frame::of(self.crop));
    }

    /// What the bar's colour and size are about.
    fn subject(&self) -> Tool {
        self.chosen.and_then(|at| self.marks.get(at)).map_or(self.tool, |mark| mark.tool)
    }

    /// Where the area's edge is while it's dragged out, or what a click would take.
    fn area(&self, prefs: &Prefs, view: View, over_bar: bool, held: Modifiers) -> Option<(Box2, bool)> {
        let whole = self.grab.whole();
        // The screen where it was begun, wherever the pointer went after that.
        let start = if let Some(Drag::Area(from, _)) = self.drag { from } else { self.pointer };
        let limit = if prefs.one_screen { self.grab.screen(start.x as i32, start.y as i32) } else { whole };
        // Near the edge it goes back as far as it has to, so it's always that size.
        let fixed = |at: Pos2| {
            prefs.fixed.map(|(w, h)| {
                let (w, h) = (w as i32, h as i32);
                let (left, top) = ((at.x as i32).min(limit.right - w).max(limit.left), (at.y as i32).min(limit.bottom - h).max(limit.top));
                Box2::new(left, top, left + w, top + h)
            })
        };
        match &self.drag {
            Some(Drag::Area(from, _)) if !self.only_windows() && (from.distance(self.pointer) * view.scale > SHAKE || prefs.fixed.is_some()) => {
                let to = if held.shift { steady(Tool::Area, *from, self.pointer) } else { self.pointer };
                Some((fixed(to).unwrap_or(Box2::between(*from, to)).meet(limit), true))
            }
            Some(Drag::Free(path)) if path.len() > 2 => Some((Cut::Free(path.clone()).around().meet(whole), true)),
            _ if let Some(cut) = &self.pending => Some((cut.around(), true)),
            _ if self.tool != Tool::Area || over_bar || self.taken.is_some() => None,
            _ if prefs.fixed.is_some() => fixed(self.pointer).map(|area| (area.meet(limit), true)),
            _ if prefs.windows || self.only_windows() => self.grab.pane(self.pointer.x as i32, self.pointer.y as i32).map(|pane| (pane.area.meet(whole), false)),
            _ => None,
        }
        .filter(|(area, _)| !area.is_empty())
    }

    fn only_windows(&self) -> bool {
        self.job == Job::Window
    }

    /// The letters or the caret go here.
    fn write(&mut self, ctx: &egui::Context) -> bool {
        let Some(at) = self.typing else { return false };
        let mut stop = false;
        let words = &mut self.marks[at].words;
        ctx.input(|i| {
            for event in &i.events {
                match event {
                    egui::Event::Text(text) | egui::Event::Paste(text) => words.extend(text.chars().filter(|c| !c.is_control() || *c == '\n')),
                    egui::Event::Key { key: Key::Backspace, pressed: true, modifiers, .. } => {
                        if modifiers.ctrl {
                            let kept = words.trim_end().rfind(char::is_whitespace).map_or(0, |at| at + 1);
                            words.truncate(kept);
                        } else {
                            words.pop();
                        }
                    }
                    egui::Event::Key { key: Key::Enter, pressed: true, modifiers, .. } => {
                        if modifiers.shift { words.push('\n') } else { stop = true }
                    }
                    egui::Event::Key { key: Key::Escape, pressed: true, .. } => stop = true,
                    _ => {}
                }
            }
        });
        if stop {
            self.stop_typing();
        }
        true
    }
}

/// The colour of one dot, the way it's copied.
pub(super) fn code([r, g, b]: [u8; 3], how: Code) -> String {
    match how {
        Code::Hex => format!("#{r:02X}{g:02X}{b:02X}"),
        Code::Rgb => format!("{r}, {g}, {b}"),
        Code::Hsl => {
            let [r, g, b] = [r, g, b].map(|c| f32::from(c) / 255.0);
            let (most, least) = (r.max(g).max(b), r.min(g).min(b));
            let (light, far) = ((most + least) / 2.0, most - least);
            let full = if far == 0.0 { 0.0 } else { far / (1.0 - (2.0 * light - 1.0).abs()) };
            let turn = match () {
                () if far == 0.0 => 0.0,
                () if most == r => ((g - b) / far).rem_euclid(6.0),
                () if most == g => (b - r) / far + 2.0,
                () => (r - g) / far + 4.0,
            };
            format!("{}, {}%, {}%", (turn * 60.0).round() as u32 % 360, (full * 100.0).round(), (light * 100.0).round())
        }
    }
}

fn tool_icon(tool: Tool) -> Icon {
    match tool {
        Tool::Area => Icon::Area,
        Tool::AreaEllipse => Icon::Ring,
        Tool::AreaFree => Icon::Lasso,
        Tool::Select => Icon::Pointer,
        Tool::Square => Icon::Square,
        Tool::Ellipse => Icon::Ellipse,
        Tool::Pen => Icon::Pen,
        Tool::Line => Icon::Slash,
        Tool::Arrow => Icon::Arrow,
        Tool::Text => Icon::Text,
        Tool::Balloon => Icon::Balloon,
        Tool::Step => Icon::Step,
        Tool::Magnify => Icon::Magnify,
        Tool::Spot => Icon::Spot,
        Tool::Eraser => Icon::Eraser,
        Tool::Blur => Icon::Blur,
        Tool::Pixels => Icon::Pixels,
        Tool::Marker => Icon::Marker,
        Tool::Crop => Icon::Crop,
    }
}

/// The dashes around an area: blue and nearly black, so they're seen on anything.
fn ants(painter: &Painter, points: &[Pos2]) {
    let mut around = points.to_vec();
    around.extend(points.first());
    painter.add(egui::Shape::line(around.clone(), Stroke::new(1.0, DARK)));
    let along = if motion::calm() { 0.0 } else { (painter.ctx().input(|i| i.time) * 16.0 % 10.0) as f32 };
    painter.extend(egui::Shape::dashed_line_with_offset(&around, Stroke::new(1.0, AZURE), &[5.0], &[5.0], along));
    if !motion::calm() {
        painter.ctx().request_repaint_after(motion::BEAT * 2);
    }
}

/// Where a mark can be pulled.
fn knob(painter: &Painter, at: Pos2) {
    painter.circle_filled(at + vec2(0.0, 1.0), 8.5, Color32::from_black_alpha(70));
    painter.circle_filled(at, 7.5, Color32::WHITE);
}

fn corners(area: Rect) -> [Pos2; 4] {
    // On the middle of the screen's own dots, or a thin line would be two faint ones.
    let area = area.shrink(0.5);
    [area.left_top(), area.right_top(), area.right_bottom(), area.left_bottom()]
}

/// A small dark label with numbers in it, starting there or with its middle there.
fn label(painter: &Painter, at: Pos2, middle: bool, chip: Option<[u8; 3]>, words: &str) {
    let galley = painter.layout_no_wrap(words.to_owned(), bold(12.0), INK);
    let more = if chip.is_some() { 21.0 } else { 0.0 };
    let wide = galley.size().x + 16.0 + more;
    let rect = Rect::from_min_size(pos2(motion::near(painter.ctx(), if middle { at.x - wide / 2.0 } else { at.x }), at.y), vec2(wide.ceil(), 26.0));
    painter.rect(rect, round(4.0), LABEL, Stroke::new(1.0, RIM), StrokeKind::Inside);
    if let Some([r, g, b]) = chip {
        painter.rect(Rect::from_center_size(rect.left_center() + vec2(16.0, 0.0), Vec2::splat(14.0)), round(3.0), Color32::from_rgb(r, g, b), Stroke::new(1.0, white(90)), StrokeKind::Inside);
    }
    painter.galley(pos2(rect.left() + 8.0 + more, rect.center().y - galley.size().y / 2.0), galley, INK);
}

#[cfg(test)]
impl Cover {
    pub fn marks(&self) -> &[Mark] {
        &self.marks
    }

    pub fn tool(&self) -> Tool {
        self.tool
    }

    pub fn crop(&self) -> Box2 {
        self.crop
    }

    pub fn frame(&self) -> Option<Box2> {
        self.frame.map(|frame| frame.area)
    }

    /// Where a dot of a picture that was taken before is on the screen.
    pub fn place(&self, ctx: &egui::Context, x: f32, y: f32) -> Pos2 {
        self.laid(ctx, ctx.content_rect()).0.place(pos2(x, y))
    }
}

#[cfg(test)]
impl App {
    pub fn bar_for_tests(&self) -> Rect {
        let cover = self.cover.as_ref().unwrap();
        self.bar_place(cover, &self.ctx, View { at: Pos2::ZERO, scale: 1.0 / self.ctx.pixels_per_point() })
    }

    pub fn tool_for_tests(&self, tool: Tool) -> Pos2 {
        self.cell_place(self.cover.as_ref().unwrap(), self.bar_for_tests(), Cell::Tool(tool)).center()
    }

    pub fn bar_has_for_tests(&self, name: &str) -> bool {
        self.bar_cells(self.cover.as_ref().unwrap()).into_iter().flatten().any(|cell| format!("{cell:?}") == name)
    }

    /// By the first word of its name in the code.
    pub fn cell_for_tests(&self, name: &str) -> Pos2 {
        let cover = self.cover.as_ref().unwrap();
        let cell = self.bar_cells(cover).into_iter().flatten().chain(self.row_cells(cover)).find(|cell| format!("{cell:?}") == name).unwrap();
        self.cell_place(cover, self.bar_for_tests(), cell).center()
    }
}

impl App {
    pub(super) fn draw_cover(&mut self, ui: &mut egui::Ui) {
        let Some(mut cover) = self.cover.take() else { return };
        let end = egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| self.cover_inside(ui, &mut cover)).inner;
        cover.frames += 1;
        // The first pictures may still be of the wrong size.
        if cover.frames < 3 {
            ui.ctx().request_repaint();
        } else if cover.frames == 3 {
            self.window.uncover();
            // From here on it's seen: the shade and the bar come up over a desktop that looks the way it did.
            motion::begin(ui.ctx(), covered());
        }
        match end {
            End::No => self.cover = Some(cover),
            End::Cancel => {
                let was = cover.taken.take();
                self.end_cover();
                // Nothing was drawn, but the shot is still there.
                match was {
                    Some(taken) if (self.prefs.does(Task::Draw) || self.prefs.asks()) && taken.saved.is_none() => self.carry(taken),
                    _ => {
                        self.come_back();
                        self.next_card();
                    }
                }
            }
            End::Settings => {
                let films = cover.job.takes_time();
                self.end_cover();
                self.resume = None;
                self.open_window(if films { window::Section::Record } else { window::Section::Capture });
            }
            End::Colour(colour) => {
                self.end_cover();
                let words = code(colour, self.prefs.code);
                match self.machine.copy_words(&words, !self.prefs.to_clips) {
                    Ok(()) => {
                        self.sound(Sound::Copy);
                        self.lay_card(Card::colour(colour, words));
                    }
                    Err(why) => self.tell_wrong(why),
                }
            }
            End::Take(cut) => {
                cover.stop_typing();
                if self.prefs.help > 0 && self.prefs.help < HELP_ALWAYS {
                    self.prefs.help -= 1;
                    self.keep_prefs();
                }
                let Cover { grab, marks, job, taken, .. } = *cover;
                self.end_cover();
                if job.takes_time() {
                    return self.begin_film(job, &grab, cut.around());
                }
                self.busy = Some(Instant::now());
                match taken {
                    None => self.cut_out(job, grab, cut, marks),
                    Some(taken) => self.aside_with(self.saving.clone(), move |_| {
                        let around = cut.around();
                        News::Drawn(Taken { picture: Arc::new(bake::bake_on(&grab.picture, &cut, &marks, true)), at: (taken.at.0 + around.left, taken.at.1 + around.top), saved: None, ..taken })
                    }),
                }
            }
        }
    }

    fn cover_inside(&mut self, ui: &mut egui::Ui, cover: &mut Cover) -> End {
        let ctx = ui.ctx().clone();
        let room = ui.max_rect();
        let dot = 1.0 / ctx.pixels_per_point();
        let whole = cover.grab.whole();
        let (view, seen) = if cover.taken.is_some() { cover.laid(&ctx, room) } else { (View { at: room.min, scale: dot }, whole.rect()) };
        let born = if cover.frames < 3 && !motion::calm() { 0.0 } else { motion::run(&ctx, covered(), motion::QUICK).map_or(1.0, |gone| motion::ease(gone / motion::QUICK)) };
        let mut painter = ui.painter().clone();
        if cover.taken.is_some() {
            painter.multiply_opacity(born);
        }
        let held = ctx.input(|i| i.modifiers);
        // Tab, Space and Enter mean something else here than going from button to button.
        ctx.memory_mut(|m| m.focused().map(|id| m.surrender_focus(id)));
        if let Some(at) = ctx.input(|i| i.pointer.latest_pos()) {
            cover.pointer = view.back(at);
        }
        let picture = view.area(seen);
        if cover.taken.is_some() {
            painter.rect_filled(room, 0.0, Color32::from_black_alpha(190));
            painter.rect_filled(picture.expand(1.0), 0.0, white(40));
        }
        let size = whole.rect().size();
        painter.image(cover.picture.id(), picture, Rect::from_min_max((seen.min.to_vec2() / size).to_pos2(), (seen.max.to_vec2() / size).to_pos2()), Color32::WHITE);

        // The bar comes first, as what's on it isn't also pressed below it.
        let point = view.place(cover.pointer);
        let bar = self.bar_place(cover, &ctx, view);
        let busy = matches!(cover.drag, Some(Drag::Area(..) | Drag::Free(..) | Drag::Shift(..) | Drag::Mark | Drag::Crop(..)));
        let shown = motion::turn(&ctx, Id::unique("bar shown"), cover.bar_there && !(busy && bar.expand(30.0).contains(point)), motion::QUICK) * born;
        let on_bar = shown > 0.5 && (bar.contains(point) || (!cover.tool.is_area() || cover.chosen.is_some()) && self.row_place(cover, bar).is_some_and(|row| row.contains(point)) || cover.open.is_some_and(|open| self.menu_place(cover, open, bar).contains(point)));
        let on_bar = on_bar && !busy;

        let clip = painter.with_clip_rect(picture);
        bake::spots(&clip, view, whole, &cover.marks);
        for (at, mark) in cover.marks.iter().enumerate() {
            bake::draw(&clip, view, mark, cover.patches.get(at).and_then(Option::as_ref), cover.typing == Some(at));
        }

        if cover.taken.is_some() {
            self.draw_crop(&painter, cover, view, seen, room);
        }

        // Around the area it gets darker.
        let area = cover.area(&self.prefs, view, on_bar, held);
        if cover.tool.is_area() {
            let shade = Color32::from_black_alpha((self.prefs.dim.min(90) as f32 * 2.55 * born) as u8);
            let dark = area.map_or_else(|| vec![whole], |(area, _)| whole.without(area));
            for piece in dark {
                painter.rect_filled(view.area(piece.rect()), 0.0, shade);
            }
        }
        if let Some((area, _)) = area {
            let rect = view.area(area.rect());
            match (&cover.drag, &cover.pending, cover.tool) {
                (Some(Drag::Free(path)), ..) | (_, Some(Cut::Free(path)), _) => ants(&painter, &path.iter().map(|at| view.place(*at)).collect::<Vec<_>>()),
                (_, Some(Cut::Ellipse(_)), _) | (Some(Drag::Area(..)), _, Tool::AreaEllipse) => {
                    let ring: Vec<Pos2> = (0..120).map(|i| rect.center() + rect.size() / 2.0 * Vec2::angled(i as f32 / 120.0 * std::f32::consts::TAU)).collect();
                    ants(&painter, &ring);
                }
                _ => ants(&painter, &corners(rect)),
            }
            if cover.pending.is_some() {
                for at in handles(rect) {
                    knob(&painter, at.0);
                }
            } else if matches!(cover.drag, Some(Drag::Area(..))) && rect.width().min(rect.height()) > 40.0 {
                let middle = pos2(rect.center().x.floor() + 0.5, rect.center().y.floor() + 0.5);
                for (by, ink) in [(-1.0, DARK), (0.0, AZURE)] {
                    painter.hline(middle.x + by - 10.5..=middle.x + by + 10.5, middle.y + by, Stroke::new(1.0, ink));
                    painter.vline(middle.x + by, middle.y + by - 10.5..=middle.y + by + 10.5, Stroke::new(1.0, ink));
                }
            }
            if self.prefs.info {
                let (x, y) = (area.left + cover.grab.origin.0, area.top + cover.grab.origin.1);
                let words = format!("X: {x} Y: {y} W: {} H: {}", area.wide(), area.high());
                // Below it, or inside where that isn't on the screen any more.
                let screen = view.area(cover.grab.screen(area.left, area.bottom - 1).rect());
                let top = if rect.bottom() + 36.0 < screen.bottom() { rect.bottom() + 8.0 } else { rect.bottom() - 34.0 };
                label(&painter, pos2(rect.left(), top), false, None, &words);
            }
        }
        if let Some(mark) = cover.chosen.and_then(|at| cover.marks.get(at)) {
            let rect = view.area(mark.covers(bake::words_size(&painter, mark)));
            if !matches!(mark.tool, Tool::Line | Tool::Arrow) {
                let around = corners(rect.expand(3.0));
                painter.add(egui::Shape::closed_line(around.to_vec(), Stroke::new(1.0, Color32::BLACK)));
                painter.extend(egui::Shape::dashed_line(&[around[0], around[1], around[2], around[3], around[0]], Stroke::new(1.0, Color32::WHITE), 4.0, 4.0));
            }
            for (at, _) in ends(mark, view) {
                knob(&painter, at);
            }
        }

        let aims = (cover.tool.is_area() || cover.job == Job::Colour) && !on_bar && cover.taken.is_none() && cover.pending.is_none();
        if aims {
            let screen = view.area(cover.grab.screen(cover.pointer.x as i32, cover.pointer.y as i32).rect());
            let at = view.place(cover.pointer.floor() + Vec2::splat(0.5));
            if self.prefs.cross {
                for ends in [[pos2(screen.left(), at.y), pos2(screen.right(), at.y)], [pos2(at.x, screen.top()), pos2(at.x, screen.bottom())]] {
                    painter.add(egui::Shape::line_segment(ends, Stroke::new(dot, Color32::from_black_alpha(170))));
                    painter.extend(egui::Shape::dashed_line(&ends, Stroke::new(dot, Color32::from_white_alpha(230)), 5.0, 5.0));
                }
            }
            if self.prefs.lens || cover.job == Job::Colour {
                self.lens(&painter, cover, point, screen);
            }
        }
        ctx.set_cursor_icon(match () {
            () if on_bar => CursorIcon::Default,
            () if cover.frame.is_some() => cover.crop_cursor(view),
            () if matches!(cover.drag, Some(Drag::Move(..) | Drag::Shift(..))) => CursorIcon::Move,
            () if cover.typing.is_some() => CursorIcon::Text,
            () if !cover.tool.is_area() && !held.ctrl && self.under(cover, &painter).is_some() => CursorIcon::Move,
            () if cover.tool == Tool::Select => CursorIcon::Default,
            () => CursorIcon::Crosshair,
        });

        let mut end = End::No;
        if shown > 0.0 {
            let mut above = part(ui, room);
            above.multiply_opacity(shown);
            end = self.draw_bar(&above, cover, bar);
        }
        self.help(ui, cover, view, on_bar || cover.drag.is_some() || cover.typing.is_some());
        if !cover.write(&ctx) {
            end = first(end, self.cover_keys(&ctx, cover));
        }
        if !on_bar && matches!(end, End::No) {
            end = self.cover_pointer(&ctx, cover, view, held, area, &painter);
        }
        if let Some(drag) = &mut cover.drag
            && let Drag::Bar(by) = drag
        {
            if ctx.input(|i| i.pointer.primary_down()) { cover.bar_by = point.to_vec2() - *by } else { cover.drag = None }
        }
        self.draw_toast(ui, if cover.taken.is_some() { room } else { view.area(cover.grab.screen(cover.pointer.x as i32, cover.pointer.y as i32).rect()).intersect(room) });
        end
    }

    /// A line at the bottom with what can be done right now.
    fn help(&self, ui: &egui::Ui, cover: &Cover, view: View, busy: bool) {
        let words: &[(&str, &str)] = match () {
            () if cover.pending.is_some() => &[("Enter", "take it"), ("Drag", "change it"), ("Esc", "start over")],
            () if cover.frame.is_some() => &[("Drag", "the frame"), ("Enter", "crop"), ("Esc", "back")],
            () if cover.taken.is_some() => &[("Drag", "draw"), ("C", "crop"), ("Ctrl Z", "undo"), ("Enter", "done")],
            () if cover.job == Job::Scroll => &[("Drag", "over what scrolls"), ("Click", "a window"), ("Esc", "close")],
            () if cover.job.takes_time() => &[("Drag", "what to record"), ("Click", "a window"), ("Space", "everything"), ("Esc", "close")],
            () if cover.job == Job::Words => &[("Drag", "over the text to copy it"), ("Esc", "close")],
            () if cover.job == Job::Colour => &[("Click", "copy the colour"), ("Esc", "close")],
            () if cover.only_windows() => &[("Click", "take the window"), ("Esc", "close")],
            () if !cover.tool.is_area() => &[("Drag", "draw"), ("Ctrl Z", "undo"), ("Tab", "back to the area")],
            () if self.prefs.windows => &[("Drag", "an area"), ("Click", "a window"), ("Space", "everything"), ("Tab", "draw first"), ("Esc", "close")],
            () => &[("Drag", "an area"), ("Space", "everything"), ("Tab", "draw first"), ("Esc", "close")],
        };
        let painter = ui.painter();
        let screen = if cover.taken.is_some() { ui.max_rect() } else { view.area(cover.grab.screen(cover.grab.pointer.0, cover.grab.pointer.1).rect()) };
        let sizes: Vec<(f32, f32)> = words.iter().map(|(cap, says)| (layout(painter, cap, bold(12.5), 200.0, INK).size().x.ceil() + 16.0, layout(painter, says, medium(13.0), 300.0, INK).size().x.ceil())).collect();
        let wide = sizes.iter().map(|(cap, says)| cap + 8.0 + says).sum::<f32>() + 20.0 * (sizes.len() - 1) as f32 + 24.0;
        let place = Rect::from_center_size(pos2(screen.center().x.round(), screen.bottom() - 96.0), vec2(wide.round(), 42.0));
        // Out of the way of whoever wants what's behind it.
        let near = place.expand(50.0).contains(view.place(cover.pointer));
        let shown = motion::turn(ui.ctx(), Id::unique("help"), self.prefs.help > 0 && !busy && !near, motion::QUICK);
        if shown == 0.0 {
            return;
        }
        let mut painter = painter.clone();
        painter.multiply_opacity(shown);
        painter.rect(place, round(6.0), BAR, Stroke::new(1.0, RIM), StrokeKind::Inside);
        let mut left = place.left() + 12.0;
        for ((cap, says), (first, second)) in words.iter().zip(sizes) {
            let key = Rect::from_min_size(pos2(left, place.center().y - 12.0), vec2(first, 24.0));
            painter.rect(key, round(4.0), Color32::from_rgb(0x3A, 0x3A, 0x3A), Stroke::new(1.0, RIM), StrokeKind::Outside);
            write_mid(&painter, key.center(), cap, bold(12.5), first, Color32::WHITE);
            write(&painter, pos2(key.right() + 8.0, place.center().y), says, medium(13.0), second + 4.0, INK);
            left = key.right() + 8.0 + second + 20.0;
        }
    }

    /// The mark below the pointer, the one on top first.
    fn under(&self, cover: &Cover, painter: &Painter) -> Option<usize> {
        // What was cropped off can't be seen, so it can't be meant either.
        let seen = cover.taken.is_none() || cover.crop.rect().contains(cover.pointer);
        cover.marks.iter().rposition(|mark| seen && mark.touches(cover.pointer, bake::words_size(painter, mark)))
    }

    fn lens(&self, painter: &Painter, cover: &Cover, point: Pos2, screen: Rect) {
        let many = self.prefs.lens_dots.clamp(7, 45) | 1;
        let wide = many as f32 * DOT;
        let (x, y) = (cover.pointer.x.floor(), cover.pointer.y.floor());
        let size = vec2(cover.grab.picture.width() as f32, cover.grab.picture.height() as f32);
        let says = self.prefs.info || cover.job == Job::Colour;
        let below = if says { 38.0 } else { 0.0 };
        // Beside the pointer, and on its other side near an edge.
        let place = |at: f32, room: f32, most: f32| if at + 19.0 + room > most { at - 19.0 - room } else { at + 19.0 };
        let rect = Rect::from_min_size(pos2(place(point.x, wide, screen.right()), place(point.y, wide + below, screen.bottom())), Vec2::splat(wide));
        let corner = if self.prefs.lens_square { CornerRadius::same(4) } else { CornerRadius::same((wide / 2.0).min(255.0) as u8) };
        painter.rect_filled(rect, corner, BAR);
        let half = (many / 2) as f32;
        let part = Rect::from_min_size(pos2((x - half) / size.x, (y - half) / size.y), vec2(many as f32 / size.x, many as f32 / size.y));
        painter.add(egui::epaint::RectShape::filled(rect, corner, Color32::WHITE).with_texture(cover.picture.id(), part));
        // The lines between the dots, as far as they're inside.
        let radius = wide / 2.0;
        let inside = |at: f32| if self.prefs.lens_square { radius } else { (radius * radius - (at - radius).powi(2)).max(0.0).sqrt() };
        for i in 1..many {
            let at = i as f32 * DOT;
            let long = inside(at);
            let line = Stroke::new(1.0, Color32::from_black_alpha(76));
            painter.vline(rect.left() + at - 0.5, rect.center().y - long..=rect.center().y + long, line);
            painter.hline(rect.center().x - long..=rect.center().x + long, rect.top() + at - 0.5, line);
        }
        // The row and the column it's about.
        let tint = Color32::from_rgba_unmultiplied(0x09, 0xAA, 0xFF, 74);
        let middle = Rect::from_center_size(rect.center(), Vec2::splat(DOT));
        for (from, to) in [(rect.left() + 1.0, middle.left()), (middle.right(), rect.right() - 1.0)] {
            painter.rect_filled(Rect::from_x_y_ranges(from..=to, middle.y_range()), 0.0, tint);
        }
        for (from, to) in [(rect.top() + 1.0, middle.top()), (middle.bottom(), rect.bottom() - 1.0)] {
            painter.rect_filled(Rect::from_x_y_ranges(middle.x_range(), from..=to), 0.0, tint);
        }
        painter.rect_stroke(middle, 0.0, Stroke::new(1.0, Color32::BLACK), StrokeKind::Outside);
        painter.rect_stroke(middle, 0.0, Stroke::new(1.0, Color32::WHITE), StrokeKind::Inside);
        painter.rect_stroke(rect, corner, Stroke::new(1.0, Color32::from_rgb(0x29, 0x29, 0x29)), StrokeKind::Inside);
        painter.rect_stroke(rect, corner, Stroke::new(1.0, Color32::from_rgb(0xF2, 0xF2, 0xF2)), StrokeKind::Outside);
        if says {
            let at = pos2(rect.center().x, rect.bottom() + 11.0);
            match self.colour_under(cover).filter(|_| cover.job == Job::Colour) {
                Some(colour) => label(painter, at, true, Some(colour), &code(colour, self.prefs.code)),
                None => label(painter, at, true, None, &format!("X: {} Y: {}", x + cover.grab.origin.0 as f32, y + cover.grab.origin.1 as f32)),
            }
        }
    }

    fn colour_under(&self, cover: &Cover) -> Option<[u8; 3]> {
        let (x, y) = (cover.pointer.x as i32, cover.pointer.y as i32);
        cover.grab.whole().holds(x, y).then(|| cover.grab.picture.get_pixel(x as u32, y as u32)).map(|dot| [dot[0], dot[1], dot[2]])
    }

    // ------------------------------------------------------------ keys and the mouse

    fn cover_keys(&mut self, ctx: &egui::Context, cover: &mut Cover) -> End {
        let whole = cover.grab.whole();
        let (pressed, held) = ctx.input(|i| (i.events.iter().filter_map(|event| if let egui::Event::Key { key, pressed: true, .. } = event { Some(*key) } else { None }).collect::<Vec<_>>(), i.modifiers));
        for key in pressed {
            if cover.crop_key(key, held) {
                continue;
            }
            match key {
                Key::Escape => {
                    if cover.open.take().is_some() || cover.let_go() || cover.pending.take().is_some() || cover.chosen.take().is_some() {
                        continue;
                    }
                    return End::Cancel;
                }
                Key::Enter => return self.take_it(cover),
                Key::Space if cover.taken.is_none() => return End::Take(Cut::Square(whole)),
                Key::Tab => cover.swap(),
                Key::Delete if held.shift && !cover.marks.is_empty() => {
                    cover.let_go();
                    cover.note();
                    (cover.marks, cover.patches, cover.chosen) = (Vec::new(), Vec::new(), None);
                }
                Key::Delete | Key::Backspace => {
                    if let Some(at) = cover.chosen {
                        cover.remove(ctx, at);
                    }
                }
                Key::Z if held.ctrl => cover.undo(ctx, held.shift),
                Key::Y if held.ctrl => cover.undo(ctx, true),
                Key::H if held.ctrl => cover.bar_there = !cover.bar_there,
                Key::D if held.ctrl => {
                    if let Some(mut mark) = cover.chosen.and_then(|at| cover.marks.get(at)).cloned() {
                        cover.note();
                        mark.moved(vec2(16.0, 16.0));
                        cover.marks.push(mark);
                        cover.chosen = Some(cover.marks.len() - 1);
                        cover.patch(ctx);
                    }
                }
                Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown => {
                    let far = if held.shift { 10.0 } else { 1.0 };
                    let by = match key {
                        Key::ArrowLeft => vec2(-far, 0.0),
                        Key::ArrowRight => vec2(far, 0.0),
                        Key::ArrowUp => vec2(0.0, -far),
                        _ => vec2(0.0, far),
                    };
                    if let Some(at) = cover.chosen {
                        cover.note();
                        cover.marks[at].moved(by);
                        cover.patch(ctx);
                    } else if cover.taken.is_none() {
                        let to = cover.pointer + by;
                        self.machine.move_pointer(to.x as i32 + cover.grab.origin.0, to.y as i32 + cover.grab.origin.1);
                    }
                }
                Key::Backtick if cover.taken.is_none() => return End::Take(Cut::Square(cover.grab.screen(cover.pointer.x as i32, cover.pointer.y as i32))),
                _ if held.ctrl || held.alt => {}
                _ => {
                    let name = key.name();
                    if !cover.job.takes_time()
                        && let Some(tool) = Tool::DRAWS.into_iter().chain(cover.taken.is_some().then_some(Tool::Crop)).find(|tool| tool.letter().is_some_and(|letter| name.len() == 1 && name.starts_with(letter))) {
                        cover.pick(tool);
                    } else if let Ok(number) = name.parse::<usize>()
                        && cover.taken.is_none()
                        && let Some(screen) = cover.grab.screens.get((number + 9) % 10)
                    {
                        return End::Take(Cut::Square(*screen));
                    }
                }
            }
        }
        End::No
    }

    /// What Enter or the button takes: what was dragged out, what's pointed at, or everything there is.
    fn take_it(&self, cover: &Cover) -> End {
        if cover.job == Job::Colour {
            return self.colour_under(cover).map_or(End::No, End::Colour);
        }
        let whole = cover.grab.whole();
        if let Some(cut) = &cover.pending {
            return End::Take(cut.clone());
        }
        if cover.taken.is_some() {
            return End::Take(Cut::Square(cover.crop));
        }
        let (x, y) = (cover.pointer.x as i32, cover.pointer.y as i32);
        let area = cover.grab.pane(x, y).filter(|_| cover.tool == Tool::Area && (self.prefs.windows || cover.only_windows())).map_or(cover.grab.screen(x, y), |pane| pane.area.meet(whole));
        End::Take(Cut::Square(area))
    }

    fn cover_pointer(&mut self, ctx: &egui::Context, cover: &mut Cover, view: View, held: Modifiers, area: Option<(Box2, bool)>, painter: &Painter) -> End {
        if cover.frame.is_some() {
            cover.crop_pointer(ctx, view, held);
            return End::No;
        }
        let (down, up, right, middle, twice, now_down) = ctx.input(|i| {
            let p = &i.pointer;
            (p.primary_pressed(), p.primary_released(), p.secondary_pressed(), p.button_pressed(PointerButton::Middle), p.button_double_clicked(PointerButton::Primary), p.primary_down())
        });
        let whole = cover.grab.whole();
        let at = cover.pointer;
        let wheel = notches(ctx);
        if wheel != 0.0 {
            if cover.tool.is_area() || held.ctrl {
                let dots = (self.prefs.lens_dots as f32 - wheel.signum() * 2.0).clamp(7.0, 45.0) as u32;
                if dots != self.prefs.lens_dots {
                    self.prefs.lens_dots = dots;
                    self.keep_prefs();
                }
            } else {
                self.step_size(ctx, cover, wheel > 0.0);
            }
        }
        // The two at the side of the mouse, as in ShareX: everything there is, or this screen.
        if cover.taken.is_none() {
            let (all, one) = ctx.input(|i| (i.pointer.button_pressed(PointerButton::Extra1), i.pointer.button_pressed(PointerButton::Extra2)));
            if all || one {
                return End::Take(Cut::Square(if all { whole } else { cover.grab.screen(at.x as i32, at.y as i32) }));
            }
        }
        if middle {
            cover.swap();
            return End::No;
        }
        if right {
            cover.stop_typing();
            // One thing after the other is taken back, and then it closes.
            if cover.let_go() {
            } else if cover.open.take().is_some() || cover.pending.take().is_some() {
            } else if let Some(under) = self.under(cover, painter) {
                cover.remove(ctx, under);
            } else {
                return End::Cancel;
            }
            return End::No;
        }
        if down {
            cover.open = None;
            cover.stop_typing();
            if cover.job == Job::Colour {
                return self.colour_under(cover).map_or(End::No, End::Colour);
            }
            if let Some(Cut::Square(now)) = &cover.pending {
                let rect = view.area(now.rect());
                let point = view.place(at);
                let grip = handles(rect).into_iter().find(|(place, _)| place.distance(point) < 11.0).map(|(_, way)| way);
                if let Some(way) = grip.or(rect.contains(point).then_some((0, 0))) {
                    cover.drag = Some(Drag::Shift(at, *now, way));
                    return End::No;
                }
                cover.pending = None;
            } else if let Some(cut) = &cover.pending {
                if view.area(cut.around().rect()).contains(view.place(at)) {
                    // It may be the first of two clicks.
                    return End::No;
                }
                cover.pending = None;
            }
            match cover.tool {
                Tool::Area | Tool::AreaEllipse => cover.drag = Some(Drag::Area(at, at)),
                Tool::AreaFree => cover.drag = Some(Drag::Free(vec![at])),
                _ => self.put_down(ctx, cover, view, held, painter),
            }
            return End::No;
        }
        match &mut cover.drag {
            Some(Drag::Area(from, last)) => {
                if held.ctrl {
                    // The whole area goes along instead of getting bigger.
                    *from += at - *last;
                }
                *last = at;
            }
            Some(Drag::Free(path)) if path.last().is_none_or(|last| last.distance(at) >= 2.0) => path.push(at),
            Some(Drag::Shift(from, was, way)) => {
                let (x, y) = ((at.x - from.x) as i32, (at.y - from.y) as i32);
                let limit = if self.prefs.one_screen { cover.grab.screen(was.left, was.top) } else { whole };
                let mut now = *was;
                if *way == (0, 0) {
                    let (x, y) = (x.clamp(limit.left - was.left, (limit.right - was.right).max(limit.left - was.left)), y.clamp(limit.top - was.top, (limit.bottom - was.bottom).max(limit.top - was.top)));
                    now = was.moved(x, y);
                } else {
                    match way.0 { -1 => now.left = (was.left + x).min(was.right - 1), 1 => now.right = (was.right + x).max(was.left + 1), _ => {} }
                    match way.1 { -1 => now.top = (was.top + y).min(was.bottom - 1), 1 => now.bottom = (was.bottom + y).max(was.top + 1), _ => {} }
                }
                cover.pending = Some(Cut::Square(now.meet(limit)));
            }
            Some(Drag::Mark) => {
                if let Some(mark) = cover.marks.last_mut() {
                    if mark.tool == Tool::Pen {
                        if mark.path.last().is_none_or(|last| last.distance(at) >= 1.5) {
                            mark.path.push(at);
                        }
                    } else {
                        let to = if held.shift { steady(mark.tool, mark.from, at) } else { at };
                        if mark.to != to {
                            mark.to = to;
                            cover.patch(ctx);
                        }
                    }
                }
            }
            Some(Drag::Move(which, last, side)) => {
                let (which, by) = (*which, at - *last);
                *last = at;
                if by != Vec2::ZERO && which < cover.marks.len() {
                    let side = *side;
                    if std::mem::take(&mut cover.unmoved) {
                        cover.note();
                    }
                    let mark = &mut cover.marks[which];
                    match &side {
                        None => mark.moved(by),
                        Some((0, 0)) => mark.from += by,
                        Some((2, 2)) => mark.to += by,
                        Some((x, y)) => {
                            // The other corner is where it was, so it may be turned inside out.
                            if *x < 0 { mark.from.x += by.x } else if *x > 0 { mark.to.x += by.x }
                            if *y < 0 { mark.from.y += by.y } else if *y > 0 { mark.to.y += by.y }
                        }
                    }
                    cover.patch(ctx);
                }
            }
            _ => {}
        }
        // The second of two clicks counts when it's let go.
        if twice && let Some(cut) = &cover.pending && matches!(cover.drag, None | Some(Drag::Shift(.., (0, 0)))) && view.area(cut.around().rect()).contains(view.place(at)) {
            return End::Take(cut.clone());
        }
        if up && let Some(drag) = cover.drag.take() {
            match drag {
                Drag::Area(..) if let Some((area, _)) = area => {
                    let cut = if cover.tool == Tool::AreaEllipse { Cut::Ellipse(area) } else { Cut::Square(area) };
                    if self.prefs.quick || cover.only_windows() || cover.job == Job::Words {
                        return End::Take(cut);
                    }
                    cover.pending = Some(cut);
                }
                Drag::Free(path) if path.len() > 4 => {
                    if self.prefs.quick {
                        return End::Take(Cut::Free(path));
                    }
                    cover.pending = Some(Cut::Free(path));
                }
                Drag::Mark => {
                    let last = cover.marks.len() - 1;
                    let mark = &cover.marks[last];
                    if mark.tool == Tool::Balloon && mark.rect().area() > 60.0 {
                        (cover.typing, cover.chosen) = (Some(last), None);
                    } else if !mark.counts() {
                        cover.marks.pop();
                        cover.patches.truncate(last);
                        cover.past.pop();
                    }
                }
                _ => {}
            }
        } else if !now_down && matches!(cover.drag, Some(Drag::Area(..) | Drag::Free(..) | Drag::Mark | Drag::Move(..) | Drag::Shift(..))) {
            // It was let go where nobody saw it.
            cover.let_go();
        }
        End::No
    }

    /// The button goes down with a drawing tool.
    fn put_down(&mut self, ctx: &egui::Context, cover: &mut Cover, view: View, held: Modifiers, painter: &Painter) {
        let at = cover.pointer;
        if let Some(chosen) = cover.chosen
            && let Some(mark) = cover.marks.get(chosen)
            && let Some(side) = ends(mark, view).into_iter().find(|(end, _)| end.distance(view.place(at)) < 11.0).map(|(_, side)| side)
        {
            cover.unmoved = true;
            let mark = &mut cover.marks[chosen];
            if side != (0, 0) && side != (2, 2) {
                let rect = mark.rect();
                (mark.from, mark.to) = (rect.min, rect.max);
            }
            cover.drag = Some(Drag::Move(chosen, at, Some(side)));
            return;
        }
        // As in ShareX: what's there already is moved, unless Ctrl is held.
        if !held.ctrl && let Some(under) = self.under(cover, painter) {
            cover.unmoved = true;
            (cover.chosen, cover.drag) = (Some(under), Some(Drag::Move(under, at, None)));
            return;
        }
        (cover.chosen, cover.unmoved) = (None, false);
        if cover.tool == Tool::Select || !cover.crop.rect().contains(at) {
            return;
        }
        cover.note();
        let mut mark = Mark::new(cover.tool, at, self.prefs.style(cover.tool));
        if cover.tool == Tool::Step {
            mark.number = cover.marks.iter().filter(|mark| mark.tool == Tool::Step).map(|mark| mark.number).max().unwrap_or(0) + 1;
            mark.words = if self.prefs.letter_steps { char::from(b'A' + ((mark.number - 1) % 26) as u8).to_string() } else { mark.number.to_string() };
        }
        cover.marks.push(mark);
        let last = cover.marks.len() - 1;
        cover.patch(ctx);
        match cover.tool {
            Tool::Text => cover.typing = Some(last),
            Tool::Step => cover.drag = Some(Drag::Move(last, at, None)),
            _ => cover.drag = Some(Drag::Mark),
        }
    }

    // ------------------------------------------------------------ colour and size

    /// Changes what the tool draws with, and the mark that's chosen.
    fn restyle(&mut self, ctx: &egui::Context, cover: &mut Cover, change: impl Fn(&mut Style)) {
        let tool = cover.subject();
        let mut style = self.prefs.style(tool);
        change(&mut style);
        self.prefs.styles.insert(tool, style);
        self.keep_prefs();
        if let Some(at) = cover.chosen.or(cover.typing) {
            if cover.typing.is_none() {
                cover.note();
            }
            change(&mut cover.marks[at].style);
            cover.patch(ctx);
        }
    }

    fn step_size(&mut self, ctx: &egui::Context, cover: &mut Cover, more: bool) {
        let sizes = Style::sizes(cover.subject());
        let now = self.prefs.style(cover.subject()).size;
        let next = if more { sizes.iter().find(|size| **size > now) } else { sizes.iter().rfind(|size| **size < now) };
        if let Some(size) = next.copied() {
            self.restyle(ctx, cover, |style| style.size = size);
        }
    }

    // ------------------------------------------------------------ the bar

    /// What's on it from left to right. None is a break.
    fn bar_cells(&self, cover: &Cover) -> Vec<Option<Cell>> {
        let mut cells = vec![Some(Cell::Grip)];
        if cover.job.takes_time() {
            cells.push(None);
            cells.extend([Job::Area, Job::Film, Job::Gif, Job::Scroll].map(|job| Some(Cell::Kind(job))));
            cells.push(None);
            cells.extend(match cover.job {
                Job::Film => &[Cell::Hears, Cell::Mic, Cell::Pointer, Cell::Rate, Cell::Wait][..],
                Job::Gif => &[Cell::Pointer, Cell::Rate, Cell::Wait],
                _ => &[Cell::Top],
            }.iter().map(|cell| Some(*cell)));
            cells.push(None);
            // As wide as each other, so nothing moves away below the hand.
            cells.extend(if cover.pending.is_some() { &[Cell::Done][..] } else { &[Cell::Screens, Cell::Options] }.iter().map(|cell| Some(*cell)));
            cells.push(Some(Cell::Close));
            return cells;
        }
        let all = matches!(cover.job, Job::Area | Job::Again | Job::Words | Job::Colour) && !cover.only_windows();
        if all {
            // First everything that ShareX has, in its order. What's only in Snap comes after it.
            cells.extend([Some(Cell::Tool(if cover.taken.is_some() { Tool::Crop } else { Tool::Area })), None]);
            cells.extend(Tool::DRAWS.map(|tool| Some(Cell::Tool(tool))));
            cells.extend([None, Some(Cell::Undo), Some(Cell::Redo)]);
        }
        if cover.taken.is_none() {
            cells.push(None);
            if all {
                cells.extend([Some(Cell::Tool(Tool::AreaEllipse)), Some(Cell::Tool(Tool::AreaFree))]);
            }
            // Done takes the place of these two and is as wide, so nothing moves away below the hand.
            if cover.pending.is_some() {
                cells.push(Some(Cell::Done));
            } else {
                cells.extend([Some(Cell::Words), Some(Cell::Pipette)]);
            }
            cells.extend([Some(Cell::Screens), Some(Cell::After), Some(Cell::Options)]);
            if all && self.film.is_none() {
                // Only as many as there's room for on a small screen. The first leads to the others.
                let room = cover.grab.screen(cover.grab.pointer.0, cover.grab.pointer.1).wide() as f32 / self.ctx.pixels_per_point();
                let taken = cells.iter().map(|cell| cell.map_or(BREAK, Cell::wide)).sum::<f32>() + CELL + 12.0;
                let many = ((room - taken) / CELL).clamp(0.0, 3.0) as usize;
                let before = cells.len() - 3;
                cells.splice(before..before, Job::REELS.into_iter().take(many).map(|job| Some(Cell::Kind(job))));
            }
        } else {
            cells.extend([None, Some(Cell::After), Some(Cell::Done)]);
        }
        cells.push(Some(Cell::Close));
        cells
    }

    /// The second row: what the tool draws with. Empty for one that has nothing to choose.
    fn row_cells(&self, cover: &Cover) -> Vec<Cell> {
        if cover.frame.is_some() {
            return Shape::ALL.map(Cell::Shape).into_iter().chain([Cell::Trim, Cell::Crop]).collect();
        }
        let subject = cover.subject();
        let all = [
            (subject.has_colour(), Cell::Colour),
            (subject.has_fill(), Cell::Fill),
            (!Style::sizes(subject).is_empty(), Cell::Size),
            (subject.has_corners(), Cell::Corners),
            (subject.has_colour(), Cell::Shadow),
        ];
        all.into_iter().filter(|(has, _)| *has).map(|(_, cell)| cell).collect()
    }

    /// Hangs below the middle of the bar.
    fn row_place(&self, cover: &Cover, bar: Rect) -> Option<Rect> {
        let cells = self.row_cells(cover);
        let wide = cells.iter().map(|cell| cell.wide()).sum::<f32>() + 12.0 + 40.0;
        (!cells.is_empty()).then(|| Rect::from_min_size(pos2((bar.center().x - wide / 2.0).round(), bar.bottom() - 1.0), vec2(wide, ROW)))
    }

    fn bar_place(&self, cover: &Cover, ctx: &egui::Context, view: View) -> Rect {
        let wide = self.bar_cells(cover).iter().map(|cell| cell.map_or(BREAK, Cell::wide)).sum::<f32>() + 12.0;
        let screen = if cover.taken.is_some() {
            ctx.content_rect()
        } else {
            // It stays on the screen where it all began.
            view.area(cover.grab.screen(cover.grab.pointer.0, cover.grab.pointer.1).rect())
        };
        let at = pos2(motion::near(ctx, screen.center().x - wide / 2.0), screen.top()) + cover.bar_by;
        Rect::from_min_size(pos2(at.x.clamp(screen.left(), (screen.right() - wide).max(screen.left())), at.y.clamp(screen.top(), (screen.bottom() - HIGH).max(screen.top()))), vec2(wide, HIGH))
    }

    fn cell_place(&self, cover: &Cover, bar: Rect, wanted: Cell) -> Rect {
        let mut left = bar.left() + 6.0;
        for cell in self.bar_cells(cover) {
            let wide = cell.map_or(BREAK, Cell::wide);
            if cell == Some(wanted) {
                return Rect::from_min_size(pos2(left, bar.top()), vec2(wide, HIGH));
            }
            left += wide;
        }
        if let Some(row) = self.row_place(cover, bar) {
            let mut left = row.left() + 46.0;
            for cell in self.row_cells(cover) {
                if cell == wanted {
                    return Rect::from_min_size(pos2(left, row.top()), vec2(cell.wide(), ROW));
                }
                left += cell.wide();
            }
        }
        bar
    }

    /// Where a list below the bar goes.
    fn menu_place(&self, cover: &Cover, open: Open, bar: Rect) -> Rect {
        let (cell, size) = match open {
            Open::Colour => (Cell::Colour, vec2(6.0 * 34.0, 2.0 * 34.0)),
            Open::Fill => (Cell::Fill, vec2(6.0 * 34.0, 2.0 * 34.0 + LINE)),
            Open::Size => (Cell::Size, vec2(Style::sizes(cover.subject()).len() as f32 * 40.0, 36.0)),
            Open::Corners => (Cell::Corners, vec2(Style::CORNERS.len() as f32 * 40.0, 36.0)),
            Open::After => (Cell::After, vec2(240.0, self.tasks().count() as f32 * LINE)),
            Open::Screens => (Cell::Screens, vec2(220.0, self.places(cover).len() as f32 * LINE)),
            Open::Options => (Cell::Options, vec2(240.0, (OPTIONS.len() + 1) as f32 * LINE)),
        };
        let size = size + Vec2::splat(16.0);
        let from = self.cell_place(cover, bar, cell);
        let left = (from.left() + 3.0).min((bar.right() - 6.0 - size.x).max(bar.left()));
        // The gap belongs to it, so the pointer can cross over.
        Rect::from_min_size(pos2(motion::near(&self.ctx, left), from.bottom()), size + vec2(0.0, 5.0))
    }

    /// What can be taken without dragging.
    pub(super) fn places(&self, cover: &Cover) -> Vec<(Icon, String, Box2)> {
        let grab = &cover.grab;
        let whole = grab.whole();
        let mut all = vec![(Icon::Screen, "This screen".to_owned(), grab.screen(grab.pointer.0, grab.pointer.1))];
        if grab.screens.len() > 1 {
            all.extend(grab.screens.iter().enumerate().map(|(at, screen)| (Icon::Screen, format!("Screen {}", at + 1), *screen)));
            all.push((Icon::Whole, "All screens".into(), whole));
        }
        if let Some(last) = self.prefs.last.map(|area| area.moved(-grab.origin.0, -grab.origin.1).meet(whole)).filter(|area| !area.is_empty()) {
            all.push((Icon::Again, "Same area again".into(), last));
        }
        all.extend(grab.panes.iter().filter(|pane| !pane.part && !pane.title.is_empty()).filter_map(|pane| Some((Icon::Window, pane.title.clone(), grab.seen(pane.area)?))).take(6));
        all
    }

    fn draw_bar(&mut self, ui: &egui::Ui, cover: &mut Cover, bar: Rect) -> End {
        let ctx = ui.ctx().clone();
        let painter = ui.painter();
        // Stuck to the top it has no corners there.
        let above = if bar.top() <= ctx.content_rect().top() + 0.5 { 0 } else { 4 };
        let row = if cover.tool.is_area() && cover.chosen.is_none() { None } else { self.row_place(cover, bar) };
        if let Some(row) = row {
            painter.rect(row, CornerRadius { nw: 0, ne: 0, sw: 4, se: 4 }, BAR, Stroke::new(1.0, RIM), StrokeKind::Inside);
        }
        painter.rect(bar, CornerRadius { nw: above, ne: above, sw: 4, se: 4 }, BAR, Stroke::new(1.0, RIM), StrokeKind::Inside);
        let mut end = End::No;
        let mut tip = None;
        let mut left = bar.left() + 6.0;
        for cell in self.bar_cells(cover) {
            let Some(cell) = cell else {
                painter.vline(motion::near(&ctx, left + BREAK / 2.0) + 0.5, bar.center().y - 20.0..=bar.center().y + 20.0, Stroke::new(1.0, Color32::from_rgb(0x33, 0x33, 0x33)));
                left += BREAK;
                continue;
            };
            let rect = Rect::from_min_size(pos2(left + 3.0, bar.top() + 6.0), vec2(cell.wide() - 6.0, 38.0));
            left += cell.wide();
            end = first(end, self.draw_cell(ui, cover, cell, rect, &mut tip));
        }
        if let Some(row) = row {
            draw(painter, pos2(row.left() + 26.0, row.top() + 21.0), tool_icon(cover.subject()), 18.0, 1.6, AZURE);
            let mut left = row.left() + 46.0;
            for cell in self.row_cells(cover) {
                let rect = Rect::from_min_size(pos2(left + 3.0, row.top() + 2.0), vec2(cell.wide() - 6.0, 38.0));
                left += cell.wide();
                end = first(end, self.draw_cell(ui, cover, cell, rect, &mut tip));
            }
        }
        if let Some((rect, words)) = tip.filter(|_| cover.open.is_none() && self.prefs.tips) {
            let galley = painter.layout_no_wrap(words, medium(13.0), INK);
            let size = vec2(galley.size().x + 18.0, 32.0);
            let screen = ctx.content_rect();
            let row = row.map_or(bar.bottom(), |row| if rect.top() < bar.bottom() && !row.x_range().contains(rect.center().x) { bar.bottom() } else { row.bottom() });
            let at = Rect::from_min_size(pos2((rect.center().x - size.x / 2.0).clamp(screen.left() + 4.0, screen.right() - 4.0 - size.x).round(), row + 6.0), size);
            painter.rect(at, round(4.0), Color32::from_rgb(0x2B, 0x2B, 0x2B), Stroke::new(1.0, RIM), StrokeKind::Inside);
            painter.galley(pos2(at.left() + 9.0, at.center().y - galley.size().y / 2.0), galley, INK);
        }
        if let Some(open) = cover.open {
            end = first(end, self.draw_menu(ui, cover, open, bar));
        }
        end
    }

    /// One button of the bar, and what it does.
    fn draw_cell(&mut self, ui: &egui::Ui, cover: &mut Cover, cell: Cell, rect: Rect, tip: &mut Option<(Rect, String)>) -> End {
        let ctx = ui.ctx().clone();
        let painter = ui.painter();
        let id = Id::unique(("bar", cell));
        if cell == Cell::Grip {
            let answer = ui.interact(rect, id, Sense::drag());
            draw(painter, rect.center(), Icon::Grip, 17.0, 1.8, Color32::from_rgb(0x8A, 0x8D, 0x90).lerp_to_gamma(INK, near(&ctx, &answer)));
            if answer.hovered() {
                ctx.set_cursor_icon(CursorIcon::Grab);
            }
            if answer.drag_started_by(PointerButton::Primary)
                && let Some(at) = ctx.input(|i| i.pointer.press_origin())
            {
                cover.drag = Some(Drag::Bar(at.to_vec2() - cover.bar_by));
            }
            return End::No;
        }
        let name = if cell == Cell::Size { cover.subject().size_is() } else { cell.name() };
        let answer = press(ui, rect, id, name);
        let lit = near(&ctx, &answer);
        let style = self.prefs.style(cover.subject());
        let on = match cell {
            Cell::Tool(tool) => cover.tool == tool && !matches!(cover.job, Job::Words | Job::Colour),
            Cell::Words => cover.job == Job::Words,
            Cell::Pipette => cover.job == Job::Colour,
            Cell::Kind(job) => cover.job == job,
            Cell::Shadow => style.shadow,
            Cell::Shape(shape) => cover.frame.is_some_and(|frame| frame.shape == shape),
            Cell::Done | Cell::Crop => true,
            _ => cover.open.is_some() && cover.open == cell.opens() && cell.wide() < 50.0,
        };
        let there = motion::turn(&ctx, id.with("on"), on, motion::QUICK);
        painter.rect(rect, round(3.0), KEY.lerp_to_gamma(Color32::from_rgb(0x3A, 0x3A, 0x3A), lit), Stroke::new(1.0, RIM), StrokeKind::Outside);
        if there > 0.0 {
            // It grows from its middle.
            chosen(painter, Rect::from_center_size(rect.center(), rect.size() * (0.8 + 0.2 * there)), 3.0, Color32::WHITE.gamma_multiply(there));
        }
        let can = match cell {
            Cell::Undo => !cover.past.is_empty() || cover.reframed(),
            Cell::Redo => !cover.future.is_empty(),
            _ => true,
        };
        // Those that can be on and off without being chosen are blue while they're on, and crossed out or grey while they're not.
        let films = match cell {
            Cell::Hears => Some(self.prefs.film_sound),
            Cell::Mic => Some(self.prefs.film_mic),
            Cell::Pointer => Some(self.prefs.film_pointer),
            Cell::Wait => Some(self.prefs.film_wait > 0),
            Cell::Top => Some(self.prefs.scroll_top),
            _ => None,
        };
        let there_too = motion::turn(&ctx, id.with("lit"), films == Some(true), motion::QUICK);
        let ink = if can { INK.lerp_to_gamma(Color32::WHITE, lit) } else { Color32::from_rgb(0x66, 0x68, 0x6A) }.lerp_to_gamma(DARK, there).lerp_to_gamma(AZURE, there_too);
        // What opens has a small arrow at its end.
        let at = if cell.wide() > 50.0 && cell.opens().is_some() { rect.center() - vec2(9.0, 0.0) } else { rect.center() };
        if at != rect.center() {
            let open = motion::turn(&ctx, id.with("open"), cover.open == cell.opens(), motion::QUICK);
            let (x, y, by) = (rect.right() - 13.0, rect.center().y, 2.2 * (1.0 - 2.0 * open));
            paint::line(painter, &[pos2(x - 4.0, y - by), pos2(x, y + by)], false, 1.5, ink);
            paint::line(painter, &[pos2(x, y + by), pos2(x + 4.0, y - by)], false, 1.5, ink);
        }
        match cell {
            Cell::Tool(tool) => draw(painter, at, tool_icon(tool), 19.0, 1.5, ink),
            Cell::Colour => paint::circle(painter, at, 8.0, 3.5, snap::marks::ink(style.colour)),
            Cell::Fill => {
                let inner = Rect::from_center_size(at, Vec2::splat(18.0));
                if style.fill[3] == 0 {
                    checker(painter, inner);
                } else {
                    painter.rect_filled(inner, round(4.0), snap::marks::ink(style.fill));
                }
                painter.rect_stroke(inner, round(4.0), Stroke::new(1.0, white(90)), StrokeKind::Inside);
            }
            Cell::Size => _ = write_mid(painter, at, &size_words(cover.subject(), style.size), bold(13.0), 40.0, ink),
            Cell::Corners => corner_sign(painter, at, style.round, ink),
            Cell::Done => _ = write_mid(painter, at, if cover.job.takes_time() { "Start" } else { "Done" }, bold(13.5), 60.0, DARK),
            Cell::Rate => _ = write_mid(painter, at, &format!("{} fps", if cover.job == Job::Gif { self.prefs.gif_rate } else { self.prefs.film_rate }), bold(12.5), 60.0, ink),
            Cell::Wait if self.prefs.film_wait > 0 => _ = write_mid(painter, at, &format!("{} s", self.prefs.film_wait), bold(13.0), 40.0, ink),
            Cell::Hears if !self.prefs.film_sound => draw(painter, at, Icon::SpeakerOff, 19.0, 1.5, ink),
            Cell::Mic if !self.prefs.film_mic => draw(painter, at, Icon::MicOff, 19.0, 1.5, ink),
            Cell::Shape(shape) if shape != Shape::Same => _ = write_mid(painter, at, name, bold(13.0), 40.0, ink),
            Cell::Trim => _ = write_mid(painter, at, name, bold(13.0), 90.0, ink),
            _ => draw(painter, at, cell.icon(), 19.0, 1.5, ink),
        }
        // What's written on it needn't be said again.
        if answer.hovered() && cell != Cell::Trim && !matches!(cell, Cell::Shape(shape) if shape != Shape::Same) {
            let key = match cell {
                Cell::Tool(tool) => tool.letter().map(String::from),
                Cell::Undo => Some("Ctrl + Z".into()),
                Cell::Redo => Some("Ctrl + Y".into()),
                // While there's a frame, both of these are about that.
                Cell::Close if cover.frame.is_none() => Some("Esc".into()),
                Cell::Done if cover.frame.is_none() => Some("Enter".into()),
                Cell::Crop => Some("Enter".into()),
                _ => None,
            };
            *tip = Some((rect, key.map_or(name.to_owned(), |key| format!("{name} ({key})"))));
        }
        if !answer.clicked() {
            return End::No;
        }
        self.sound(Sound::Tick);
        if films.is_some() || cell == Cell::Rate {
            let prefs = &mut self.prefs;
            let next = |all: &[u32], now: u32| all.iter().copied().find(|one| *one > now).unwrap_or(all[0]);
            match cell {
                Cell::Hears => prefs.film_sound = !prefs.film_sound,
                Cell::Mic => prefs.film_mic = !prefs.film_mic,
                Cell::Pointer => prefs.film_pointer = !prefs.film_pointer,
                Cell::Top => prefs.scroll_top = !prefs.scroll_top,
                Cell::Wait => prefs.film_wait = next(&film::WAITS, prefs.film_wait),
                _ if cover.job == Job::Gif => prefs.gif_rate = next(&film::GIF_RATES, prefs.gif_rate),
                _ => prefs.film_rate = next(&film::RATES, prefs.film_rate),
            }
            self.keep_prefs();
            return End::No;
        }
        match cell {
            Cell::Kind(job) => {
                // What was dragged out may be just as good for that.
                let pending = cover.pending.take().map(|cut| if job.takes_time() { Cut::Square(cut.around()) } else { cut });
                cover.pick(Tool::Area);
                (cover.job, cover.pending, cover.open) = (job, pending, None);
            }
            Cell::Options if cover.job.takes_time() => return End::Settings,
            Cell::Tool(tool) => {
                cover.pick(tool);
                if matches!(cover.job, Job::Words | Job::Colour) {
                    cover.job = Job::Area;
                }
                cover.open = None;
                if tool.draws() && self.prefs.tool != tool {
                    self.prefs.tool = tool;
                    self.keep_prefs();
                }
            }
            Cell::Undo => cover.undo(&ctx, false),
            Cell::Redo => cover.undo(&ctx, true),
            Cell::Shadow => {
                let on = !style.shadow;
                self.restyle(&ctx, cover, |style| style.shadow = on);
            },
            Cell::Words => {
                cover.job = if cover.job == Job::Words { Job::Area } else { Job::Words };
                cover.pick(Tool::Area);
            }
            Cell::Pipette => {
                cover.job = if cover.job == Job::Colour { Job::Area } else { Job::Colour };
                cover.pick(Tool::Area);
            }
            Cell::Shape(shape) => cover.choose_shape(shape),
            Cell::Trim => {
                if !cover.trim(painter) {
                    self.say("No plain edges");
                }
            }
            Cell::Crop => cover.crop_it(),
            Cell::Done => {
                cover.crop_it();
                return self.take_it(cover);
            }
            Cell::Close => return End::Cancel,
            _ => cover.open = if cover.open == cell.opens() { None } else { cell.opens() },
        }
        End::No
    }

    fn draw_menu(&mut self, ui: &egui::Ui, cover: &mut Cover, open: Open, bar: Rect) -> End {
        let ctx = ui.ctx().clone();
        let painter = ui.painter();
        let mut sheet = self.menu_place(cover, open, bar);
        sheet.min.y += 5.0;
        painter.rect(sheet, round(4.0), KEY, Stroke::new(1.0, RIM), StrokeKind::Inside);
        let inner = sheet.shrink(8.0);
        let line = |at: usize| Rect::from_min_size(inner.min + vec2(0.0, at as f32 * LINE), vec2(inner.width(), LINE));
        let row = |rect: Rect, icon: Icon, words: &str| {
            let answer = press(ui, rect, Id::unique(("menu", words, rect.top() as i32)), words);
            glow(painter, rect, 4.0, 22, near(&ctx, &answer));
            draw(painter, rect.left_center() + vec2(16.0, 0.0), icon, 17.0, 1.5, INK);
            write(painter, rect.left_center() + vec2(35.0, 0.0), words, medium(13.5), rect.width() - 78.0, INK);
            answer
        };
        match open {
            Open::Colour | Open::Fill => {
                let style = self.prefs.style(cover.subject());
                let now = if open == Open::Colour { style.colour } else { style.fill };
                let mut wanted = None;
                for (at, colour) in INKS.into_iter().enumerate() {
                    let middle = inner.min + vec2((at % 6) as f32 * 34.0 + 17.0, (at / 6) as f32 * 34.0 + 17.0);
                    let answer = press(ui, Rect::from_center_size(middle, Vec2::splat(32.0)), Id::unique(("ink", at)), "Colour");
                    let there = motion::turn(&ctx, answer.id.with("on"), now == colour, motion::QUICK);
                    if there > 0.0 {
                        paint::circle(painter, middle, 13.5, 2.0, AZURE.gamma_multiply(there));
                    }
                    swatch(painter, middle, 9.5 + near(&ctx, &answer), colour);
                    if answer.clicked() {
                        wanted = Some(colour);
                    }
                }
                if open == Open::Fill {
                    let rect = Rect::from_min_size(inner.min + vec2(0.0, 68.0), vec2(inner.width(), LINE));
                    if row(rect, Icon::Cross, "No fill").clicked() {
                        wanted = Some(NOTHING);
                    }
                }
                if let Some(colour) = wanted {
                    self.restyle(&ctx, cover, |style| if open == Open::Colour { style.colour = colour } else { style.fill = colour });
                    cover.open = None;
                }
            }
            Open::Size | Open::Corners => {
                let (style, tool) = (self.prefs.style(cover.subject()), cover.subject());
                let all = if open == Open::Size { Style::sizes(tool) } else { &Style::CORNERS };
                let now = if open == Open::Size { style.size } else { style.round };
                for (at, size) in all.iter().enumerate() {
                    let rect = Rect::from_min_size(inner.min + vec2(at as f32 * 40.0 + 2.0, 0.0), Vec2::splat(36.0));
                    let answer = press(ui, rect, Id::unique(("size", at)), "Size");
                    let there = motion::turn(&ctx, answer.id.with("on"), now == *size, motion::QUICK);
                    glow(painter, rect, 3.0, 22, near(&ctx, &answer));
                    if there > 0.0 {
                        chosen(painter, Rect::from_center_size(rect.center(), rect.size() * (0.8 + 0.2 * there)), 3.0, Color32::WHITE.gamma_multiply(there));
                    }
                    let ink = INK.lerp_to_gamma(DARK, there);
                    if open == Open::Corners {
                        corner_sign(painter, rect.center(), *size, ink);
                    } else if matches!(tool, Tool::Square | Tool::Ellipse | Tool::Pen | Tool::Line | Tool::Arrow) {
                        painter.circle_filled(rect.center(), size * 0.72 + 1.0, ink);
                    } else {
                        write_mid(painter, rect.center(), &size_words(tool, *size), bold(13.0), 36.0, ink);
                    }
                    if answer.clicked() {
                        self.restyle(&ctx, cover, |style| if open == Open::Size { style.size = *size } else { style.round = *size });
                        cover.open = None;
                    }
                }
            }
            Open::After => {
                for (at, task) in self.tasks().enumerate() {
                    let answer = row(line(at), task_look(task).0, task.name());
                    tick(&ctx, painter, line(at).right_center() - vec2(18.0, 0.0), 17.0, answer.id, self.prefs.does(task));
                    if answer.clicked() {
                        self.prefs.flip(task);
                        self.keep_prefs();
                    }
                }
            }
            Open::Screens => {
                for (at, (icon, words, area)) in self.places(cover).into_iter().enumerate() {
                    let answer = row(line(at), icon, &words);
                    if answer.hovered() {
                        let painter = ui.ctx().layer_painter(ui.layer_id());
                        ants(&painter, &corners(Rect::from_min_max(area.rect().min / ctx.pixels_per_point(), area.rect().max / ctx.pixels_per_point())));
                    }
                    if answer.clicked() {
                        return End::Take(Cut::Square(area));
                    }
                }
            }
            Open::Options => {
                for (at, (icon, words, which)) in OPTIONS.into_iter().enumerate() {
                    let answer = row(line(at), icon, words);
                    let mut on = *which(&mut self.prefs);
                    toggle(ui, line(at).right_center() - vec2(24.0, 0.0), answer.id, on);
                    if answer.clicked() {
                        on = !on;
                        *which(&mut self.prefs) = on;
                        self.keep_prefs();
                    }
                }
                if row(line(OPTIONS.len()), Icon::Right, "All settings").clicked() {
                    return End::Settings;
                }
            }
        }
        End::No
    }
}

type Switch = (Icon, &'static str, fn(&mut Prefs) -> &mut bool);

const OPTIONS: [Switch; 8] = [
    (Icon::Lens, "Magnifying glass", |prefs| &mut prefs.lens),
    (Icon::Square, "Square glass", |prefs| &mut prefs.lens_square),
    (Icon::Cross2, "Lines across the screen", |prefs| &mut prefs.cross),
    (Icon::Hash, "Position and size", |prefs| &mut prefs.info),
    (Icon::Window, "Pick windows", |prefs| &mut prefs.windows),
    (Icon::Zap, "Take when let go", |prefs| &mut prefs.quick),
    (Icon::Screen, "Stay on one screen", |prefs| &mut prefs.one_screen),
    (Icon::Info, "Names on the bar", |prefs| &mut prefs.tips),
];

pub(super) fn task_look(task: Task) -> (Icon, Color32) {
    match task {
        Task::Draw => (Icon::Pen, BLUE),
        Task::Copy => (Icon::Copy, VIOLET),
        Task::Save => (Icon::Save, LEAF),
        Task::SaveAs => (Icon::Folder, ORANGE),
        Task::Pin => (Icon::Pin, PINK),
        Task::Words => (Icon::Words, ORANGE),
        Task::Path => (Icon::File, GREY),
        Task::Show => (Icon::Open, TEAL),
        Task::Card => (Icon::Card, BLUE),
        Task::Link => (Icon::Link, TEAL),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Cell { Grip, Tool(Tool), Kind(Job), Hears, Mic, Pointer, Rate, Wait, Top, Colour, Fill, Size, Corners, Shadow, Undo, Redo, Words, Pipette, Screens, After, Options, Shape(Shape), Trim, Crop, Done, Close }

impl Cell {
    fn wide(self) -> f32 {
        match self {
            Self::Grip => 34.0,
            Self::Colour | Self::Fill | Self::Size | Self::Corners | Self::Rate => 66.0,
            Self::Done => 2.0 * CELL,
            Self::Trim => 96.0,
            _ => CELL,
        }
    }

    fn opens(self) -> Option<Open> {
        match self {
            Self::Colour => Some(Open::Colour),
            Self::Fill => Some(Open::Fill),
            Self::Size => Some(Open::Size),
            Self::Corners => Some(Open::Corners),
            Self::Screens => Some(Open::Screens),
            Self::After => Some(Open::After),
            Self::Options => Some(Open::Options),
            _ => None,
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Kind(Job::Film) => Icon::Cam,
            Self::Kind(Job::Gif) => Icon::Gif,
            Self::Kind(Job::Scroll) => Icon::Tall,
            Self::Kind(_) => Icon::Camera,
            Self::Hears => Icon::Speaker,
            Self::Mic => Icon::Mic,
            Self::Pointer => Icon::Pointer,
            Self::Wait => Icon::Timer,
            Self::Top => Icon::Up,
            Self::Undo => Icon::Undo,
            Self::Redo => Icon::Redo,
            Self::Shadow => Icon::Shade,
            Self::Words => Icon::Words,
            Self::Pipette => Icon::Pipette,
            Self::Screens => Icon::Screen,
            Self::After => Icon::Zap,
            Self::Options => Icon::Sliders,
            Self::Shape(_) => Icon::Photo,
            Self::Crop => Icon::Tick,
            _ => Icon::Cross,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Grip => "Move the bar",
            Self::Tool(tool) => tool.name(),
            Self::Kind(Job::Film) => "Record a video",
            Self::Kind(Job::Gif) => "Record a GIF",
            Self::Kind(Job::Scroll) => "Scrolling shot",
            Self::Kind(_) => "Take a picture",
            Self::Hears => "The PC’s sound",
            Self::Mic => "Microphone",
            Self::Pointer => "Show the pointer",
            Self::Rate => "Frames a second",
            Self::Wait => "Wait before it starts",
            Self::Top => "Go to the top first",
            Self::Colour => "Colour",
            Self::Fill => "Fill",
            Self::Size => "Size",
            Self::Corners => "Corners",
            Self::Shadow => "Shadow",
            Self::Undo => "Undo",
            Self::Redo => "Redo",
            Self::Words => "Copy text",
            Self::Pipette => "Pick a colour",
            Self::Screens => "Take a screen or window",
            Self::After => "After the shot",
            Self::Options => "Options",
            Self::Shape(shape) => shape.name(),
            Self::Trim => "Trim edges",
            Self::Crop => "Crop",
            Self::Done => "Done",
            Self::Close => "Close",
        }
    }
}

fn size_words(tool: Tool, size: f32) -> String {
    match tool {
        Tool::Magnify => format!("{size}x"),
        Tool::Spot => format!("{size}%"),
        _ => format!("{size}"),
    }
}

/// Nothing there: a small board of light and dark.
fn checker(painter: &Painter, rect: Rect) {
    painter.rect_filled(rect, round(4.0), Color32::from_rgb(0x3C, 0x3C, 0x3C));
    let step = rect.width() / 4.0;
    for i in 0..16 {
        let (x, y) = (i % 4, i / 4);
        // The four in the corners would stick out.
        if (x + y) % 2 == 0 && (x, y) != (0, 0) && (x, y) != (3, 3) {
            painter.rect_filled(Rect::from_min_size(rect.min + vec2(x as f32, y as f32) * step, Vec2::splat(step)), 0.0, Color32::from_rgb(0x5C, 0x5C, 0x5C));
        }
    }
}

/// The corner of a box, this round.
fn corner_sign(painter: &Painter, middle: Pos2, round: f32, ink: Color32) {
    let (corner, far) = (middle + vec2(-7.0, -7.0), 14.0);
    let bend = (round * 0.5).min(far);
    let mut points = vec![corner + vec2(0.0, far)];
    if bend < 1.0 {
        paint::line(painter, &[corner + vec2(0.0, far), corner], false, 2.0, ink);
        paint::line(painter, &[corner, corner + vec2(far, 0.0)], false, 2.0, ink);
        return;
    }
    points.extend((0..=8).map(|i| {
        let turn = i as f32 / 8.0 * std::f32::consts::FRAC_PI_2;
        corner + vec2(bend - bend * turn.cos(), bend - bend * turn.sin())
    }));
    points.push(corner + vec2(far, 0.0));
    points.dedup_by(|a, b| a.distance(*b) < 0.01);
    paint::line(painter, &points, false, 2.0, ink);
}

fn swatch(painter: &Painter, middle: Pos2, radius: f32, colour: Ink) {
    painter.circle(middle, radius, ink(colour), Stroke::new(1.0, white(80)));
}

fn first(end: End, other: End) -> End {
    if matches!(end, End::No) { other } else { end }
}

/// The corners and edges of an area that can be pulled, and which way each of them goes.
fn handles(rect: Rect) -> [(Pos2, (i32, i32)); 8] {
    let at = |x: i32, y: i32| (rect.center() + rect.size() / 2.0 * vec2(x as f32, y as f32), (x, y));
    [at(-1, -1), at(0, -1), at(1, -1), at(-1, 0), at(1, 0), at(-1, 1), at(0, 1), at(1, 1)]
}

/// Where a mark can be pulled, and which way: the start and the end of a line, or the corners and edges of a box.
fn ends(mark: &Mark, view: View) -> Vec<(Pos2, (i32, i32))> {
    match mark.tool {
        Tool::Pen | Tool::Text | Tool::Step => Vec::new(),
        Tool::Line | Tool::Arrow => vec![(view.place(mark.from), (0, 0)), (view.place(mark.to), (2, 2))],
        _ => handles(view.area(mark.rect())).to_vec(),
    }
}
