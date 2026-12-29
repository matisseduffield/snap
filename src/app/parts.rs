//! What every page is made of. Everything's given its place, and nothing here knows about shots.

use super::*;
use egui::{CornerRadius, Response, StrokeKind, epaint::RectShape, text::LayoutJob};

pub const GREEN: Color32 = Color32::from_rgb(0x34, 0xC1, 0x6B);
pub const AMBER: Color32 = Color32::from_rgb(0xFF, 0xC7, 0x5C);
pub const RED: Color32 = Color32::from_rgb(0xFF, 0x6B, 0x5E);
pub const PINK: Color32 = Color32::from_rgb(0xE8, 0x57, 0x8E);
pub const GREY: Color32 = Color32::from_rgb(0x6B, 0x72, 0x80);
pub const LEAF: Color32 = Color32::from_rgb(0x34, 0xA8, 0x53);
pub const ORANGE: Color32 = Color32::from_rgb(0xF0, 0xA3, 0x2E);
pub const TEAL: Color32 = Color32::from_rgb(0x2F, 0xA7, 0xA0);
pub const VIOLET: Color32 = Color32::from_rgb(0x8B, 0x7B, 0xFF);
pub const CARD: Color32 = Color32::from_rgb(0x20, 0x23, 0x25);
pub const RAISED: Color32 = Color32::from_rgb(0x30, 0x34, 0x37);
pub const WARM: Color32 = Color32::from_rgb(0xFF, 0xB0, 0xA4);

pub fn round(radius: f32) -> CornerRadius {
    CornerRadius::same(radius.round() as u8)
}

/// One of the drawings, `size` high.
pub fn draw(painter: &Painter, at: Pos2, icon: Icon, size: f32, width: f32, ink: Color32) {
    let corner = at - Vec2::splat(size / 2.0);
    let width = width * size / 16.0;
    for line in icon.lines() {
        let points: Vec<Pos2> = line.points.iter().map(|(x, y)| corner + vec2(*x, *y) * (size / 16.0)).collect();
        if line.filled {
            // All of these bulge outwards but the star, which does from its middle.
            let middle = points.iter().fold(Vec2::ZERO, |sum, p| sum + p.to_vec2()) / points.len() as f32;
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(middle.to_pos2(), ink);
            for point in &points {
                mesh.colored_vertex(*point, ink);
            }
            for i in 0..points.len() as u32 {
                mesh.add_triangle(0, i + 1, (i + 1) % points.len() as u32 + 1);
            }
            painter.add(mesh);
            // Softens its edge.
            paint::line(painter, &points, true, 0.6, ink);
            continue;
        }
        // A sharp turn is where one stroke ends and the next begins.
        let many = points.len();
        let sharp = |i: usize| {
            let (a, b, c) = (points[(i + many - 1) % many], points[i], points[(i + 1) % many]);
            (b - a).normalized().dot((c - b).normalized()) < 0.75
        };
        let turns: Vec<usize> = if line.closed { (0..many).filter(|i| sharp(*i)).collect() } else { (1..many.saturating_sub(1)).filter(|i| sharp(*i)).collect() };
        if turns.is_empty() {
            paint::line(painter, &points, line.closed, width, ink);
        } else if line.closed {
            for (n, from) in turns.iter().enumerate() {
                let to = turns.get(n + 1).copied().unwrap_or(turns[0] + many);
                let part: Vec<Pos2> = (*from..=to).map(|i| points[i % many]).collect();
                paint::line(painter, &part, false, width, ink);
            }
        } else {
            let mut from = 0;
            for to in turns.into_iter().chain([many - 1]) {
                paint::line(painter, &points[from..=to], false, width, ink);
                from = to;
            }
        }
    }
}

/// A drawing on a coloured tile.
pub fn badge(painter: &Painter, middle: Pos2, icon: Icon, colour: Color32, size: f32) {
    painter.rect_filled(Rect::from_center_size(middle, Vec2::splat(size)), round(size * 0.27), colour);
    draw(painter, middle, icon, size * 0.62, 1.7, Color32::WHITE);
}

pub fn layout(painter: &Painter, words: &str, font: egui::FontId, wide: f32, ink: Color32) -> Arc<egui::Galley> {
    let mut job = LayoutJob::simple_singleline(words.to_owned(), font, ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(wide.max(1.0));
    painter.layout_job(job)
}

/// On one line, starting at `at` and centred on its height. Gives back where it is.
pub fn write(painter: &Painter, at: Pos2, words: &str, font: egui::FontId, wide: f32, ink: Color32) -> Rect {
    let galley = layout(painter, words, font, wide, ink);
    let start = pos2(at.x, motion::near(painter.ctx(), at.y - galley.size().y / 2.0));
    let rect = Rect::from_min_size(start, galley.size());
    painter.galley(start, galley, ink);
    rect
}

/// The same, ending there.
pub fn write_to(painter: &Painter, end: Pos2, words: &str, font: egui::FontId, wide: f32, ink: Color32) -> Rect {
    let galley = layout(painter, words, font, wide, ink);
    let start = pos2(motion::near(painter.ctx(), end.x - galley.size().x), motion::near(painter.ctx(), end.y - galley.size().y / 2.0));
    let rect = Rect::from_min_size(start, galley.size());
    painter.galley(start, galley, ink);
    rect
}

pub fn write_mid(painter: &Painter, middle: Pos2, words: &str, font: egui::FontId, wide: f32, ink: Color32) -> Rect {
    let galley = layout(painter, words, font, wide, ink);
    let start = pos2(motion::near(painter.ctx(), middle.x - galley.size().x / 2.0), motion::near(painter.ctx(), middle.y - galley.size().y / 2.0));
    let rect = Rect::from_min_size(start, galley.size());
    painter.galley(start, galley, ink);
    rect
}

/// Whether it's pointed at or has the keyboard, from 0 to 1.
pub fn near(ctx: &egui::Context, answer: &Response) -> f32 {
    motion::turn(ctx, answer.id.with("near"), answer.hovered() || answer.has_focus(), motion::QUICK)
}

/// The highlight behind something, growing from its middle.
pub fn glow(painter: &Painter, rect: Rect, radius: f32, strong: u8, at: f32) {
    if at > 0.0 {
        let grown = Rect::from_center_size(rect.center(), rect.size() * vec2(0.94 + 0.06 * at, 0.84 + 0.16 * at));
        painter.rect_filled(grown, round(radius), white(strong).gamma_multiply(at));
    }
}

/// For whoever uses the keyboard.
pub fn focused(painter: &Painter, rect: Rect, radius: f32, answer: &Response) {
    if answer.has_focus() {
        painter.rect_stroke(rect, round(radius), Stroke::new(1.5, BLUE), StrokeKind::Inside);
    }
}

pub fn press(ui: &egui::Ui, rect: Rect, id: Id, says: &str) -> Response {
    let answer = ui.interact(rect, id, Sense::click());
    answer.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, says));
    answer
}

/// A small button that's only a drawing.
pub fn icon_button(ui: &egui::Ui, middle: Pos2, size: f32, icon: Icon, says: &str) -> Response {
    let rect = Rect::from_center_size(middle, Vec2::splat(size));
    let answer = press(ui, rect, Id::unique(("icon button", says)), says);
    let lit = near(ui.ctx(), &answer);
    glow(ui.painter(), rect, 8.0, 20, lit);
    focused(ui.painter(), rect, 8.0, &answer);
    draw(ui.painter(), middle, icon, 16.0, 1.5, QUIET.lerp_to_gamma(TEXT, lit));
    answer
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// The one that's meant to be pressed.
    Main,
    /// The same, on something that's mostly pictures.
    Blue,
    Quiet,
    /// It takes something away.
    Danger,
}

/// A button with words, and maybe a drawing in front, filling `rect`.
pub fn button(ui: &egui::Ui, rect: Rect, id: Id, words: &str, icon: Option<Icon>, kind: Kind, can: bool) -> bool {
    let answer = ui.interact(rect, id, if can { Sense::click() } else { Sense::hover() });
    answer.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, can, words));
    let (ctx, painter) = (ui.ctx(), ui.painter());
    let ready = motion::turn(ctx, id.with("ready"), can, motion::QUICK);
    let lit = if can { near(ctx, &answer) } else { 0.0 };
    let down = motion::turn(ctx, id.with("down"), answer.is_pointer_button_down_on(), 0.08);
    let (fill, ink) = match kind {
        Kind::Main => (white(22).lerp_to_gamma(TEXT.lerp_to_gamma(Color32::from_rgb(0xD8, 0xDB, 0xDE), lit), ready), white(90).lerp_to_gamma(look::PANEL, ready)),
        Kind::Blue => (white(22).lerp_to_gamma(BLUE.lerp_to_gamma(Color32::WHITE, 0.12 * lit), ready), white(90).lerp_to_gamma(Color32::WHITE, ready)),
        Kind::Quiet => (white((26.0 + 14.0 * lit) as u8), TEXT),
        Kind::Danger => (RED.gamma_multiply(0.16 + 0.1 * lit), WARM),
    };
    let rect = rect.shrink(down);
    painter.rect_filled(rect, round(rect.height() / 2.0), fill);
    focused(painter, rect.expand(2.0), rect.height() / 2.0 + 2.0, &answer);
    let galley = layout(painter, words, bold(13.5), rect.width() - 16.0, ink);
    let before = if icon.is_some() { 22.0 } else { 0.0 };
    let start = rect.center().x - (galley.size().x + before) / 2.0;
    if let Some(icon) = icon {
        draw(painter, pos2(start + 7.5, rect.center().y), icon, 16.0, 1.8, ink);
    }
    painter.galley(pos2(motion::near(ctx, start + before), motion::near(ctx, rect.center().y - galley.size().y / 2.0)), galley, ink);
    answer.clicked()
}

/// How wide a button has to be for these words.
pub fn button_width(ui: &egui::Ui, words: &str, icon: bool) -> f32 {
    layout(ui.painter(), words, bold(13.5), f32::INFINITY, TEXT).size().x + if icon { 22.0 + 28.0 } else { 34.0 }
}

pub fn toggle(ui: &egui::Ui, middle: Pos2, id: Id, on: bool) {
    let at = motion::turn(ui.ctx(), id.with("on"), on, motion::QUICK);
    let track = Rect::from_center_size(middle, vec2(34.0, 20.0));
    ui.painter().rect_filled(track, round(10.0), white(38).lerp_to_gamma(BLUE, at));
    ui.painter().circle_filled(pos2(egui::lerp(track.min.x + 10.0..=track.max.x - 10.0, at), middle.y), 8.0, Color32::WHITE);
}


/// Fills a rounded box with a picture, cutting off what doesn't fit its shape.
pub fn cover(painter: &Painter, rect: Rect, radius: CornerRadius, picture: &TextureHandle, ink: Color32) {
    let (have, want) = (picture.resolution_vec2(), rect.size());
    let scale = (want.x / have.x).max(want.y / have.y);
    let part = want / (have * scale);
    let uv = Rect::from_center_size(pos2(0.5, 0.5), part);
    painter.add(RectShape::filled(rect, radius, ink).with_texture(picture.id(), uv));
}

/// Lights up the corner of a card in this colour, and lets it run out towards the other.
pub fn tint(ctx: &egui::Context, colour: Color32) -> TextureHandle {
    let id = Id::unique(("tint", colour.to_array()));
    if let Some(made) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return made;
    }
    const WIDE: usize = 96;
    const HIGH: usize = 48;
    let dots = (0..WIDE * HIGH).map(|i| {
        let (x, y) = ((i % WIDE) as f32 / (WIDE - 1) as f32 / 1.2, (i / WIDE) as f32 / (HIGH - 1) as f32 / 1.7);
        let far = x.hypot(y);
        let strong = if far < 0.62 { egui::lerp(0.80..=0.28, far / 0.62) } else { egui::lerp(0.28..=0.17, ((far - 0.62) / 0.38).min(1.0)) };
        look::PANEL.lerp_to_gamma(colour, strong)
    });
    let made = ctx.load_texture("tint", egui::ColorImage::new([WIDE, HIGH], dots.collect()), egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, made.clone()));
    made
}


/// A card in one colour.
pub fn coloured(painter: &Painter, rect: Rect, radius: f32, colour: Color32) {
    let texture = tint(painter.ctx(), colour);
    painter.add(RectShape::filled(rect, round(radius), Color32::WHITE).with_texture(texture.id(), Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0))));
    painter.rect_stroke(rect, round(radius), Stroke::new(1.0, white(23)), StrokeKind::Inside);
}


/// A texture that's made once.
fn made(ctx: &egui::Context, name: &'static str, size: [usize; 2], dot: impl Fn(f32, f32) -> Color32) -> TextureHandle {
    let id = Id::unique(("made", name));
    ctx.data(|d| d.get_temp::<TextureHandle>(id)).unwrap_or_else(|| {
        let part = |at: usize, of: usize| if of > 1 { at as f32 / (of - 1) as f32 } else { 0.0 };
        let dots = (0..size[0] * size[1]).map(|i| dot(part(i % size[0], size[0]), part(i / size[0], size[1]))).collect();
        let made = ctx.load_texture(name, egui::ColorImage::new(size, dots), egui::TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp(id, made.clone()));
        made
    })
}

/// What's chosen on the bar, in ShareX's blue.
pub fn chosen(painter: &Painter, rect: Rect, radius: f32, ink: Color32) {
    let from_to = made(painter.ctx(), "chosen", [16, 16], |x, y| Color32::from_rgb(0x09, 0xAA, 0xFF).lerp_to_gamma(Color32::from_rgb(0x08, 0x9C, 0xEA), (x + y) / 2.0));
    painter.add(RectShape::filled(rect, round(radius), ink).with_texture(from_to.id(), WHOLE));
}

const WHOLE: Rect = Rect { min: Pos2::ZERO, max: pos2(1.0, 1.0) };

/// The app's own picture: the corners of a frame with a sun in it, on a square of 64.
pub fn frame_and_sun(painter: &Painter, rect: Rect) {
    let scale = rect.width() / 64.0;
    let at = |x: f32, y: f32| rect.min + vec2(x, y) * scale;
    for (way, colour) in [(vec2(-1.0, -1.0), SKY), (vec2(1.0, -1.0), VIOLET), (vec2(1.0, 1.0), VIOLET), (vec2(-1.0, 1.0), SKY)] {
        let place = |x: f32, y: f32| at(32.0 + way.x * x, 32.0 + way.y * y);
        let mut points = vec![place(17.0, 7.0)];
        points.extend((0..=8).map(|i| {
            let turn = i as f32 / 8.0 * std::f32::consts::FRAC_PI_2;
            place(12.0 + 5.0 * turn.cos(), 12.0 + 5.0 * turn.sin())
        }));
        points.push(place(7.0, 17.0));
        paint::line(painter, &points, false, 5.4 * scale, colour);
    }
    painter.circle_filled(at(32.0, 32.0), 8.6 * scale, AMBER);
}

pub const SKY: Color32 = Color32::from_rgb(0x4F, 0x92, 0xFF);

pub fn mark(painter: &Painter, middle: Pos2, size: f32) {
    let rect = Rect::from_center_size(middle, Vec2::splat(size));
    let back = made(painter.ctx(), "mark", [1, 32], |_, y| Color32::from_rgb(0x34, 0x38, 0x3C).lerp_to_gamma(Color32::from_rgb(0x17, 0x19, 0x1B), y));
    painter.add(RectShape::filled(rect, round(size * 0.235), Color32::WHITE).with_texture(back.id(), WHOLE));
    frame_and_sun(painter, rect);
}

/// A part of a page that cuts off what's beyond its edges.
pub fn part(ui: &egui::Ui, area: Rect) -> egui::Ui {
    let mut part = egui::Ui::new(ui.ctx().clone(), ui.scope_id().with(("part", area.min.x as i32, area.min.y as i32)), egui::UiBuilder::new().layer_id(ui.layer_id()).max_rect(area));
    part.set_clip_rect(area.intersect(ui.clip_rect()));
    part.set_opacity(ui.opacity());
    part
}

pub fn card(painter: &Painter, rect: Rect) {
    painter.rect_filled(rect, round(13.0), CARD);
}

/// The round tick of something that's picked, or the empty ring of what isn't.
pub fn tick(ctx: &egui::Context, painter: &Painter, middle: Pos2, size: f32, id: Id, on: bool) {
    let there = motion::turn(ctx, id.with("tick"), on, motion::QUICK);
    paint::circle(painter, middle, size / 2.0 - 0.8, 1.5, white(56).gamma_multiply(1.0 - there));
    painter.circle_filled(middle, size / 2.0 * (0.7 + 0.3 * there), BLUE.gamma_multiply(there));
    draw(painter, middle, Icon::Tick, size * 0.62, 2.3, Color32::WHITE.gamma_multiply(there));
}

/// A field to type into, with its name above it. A hidden one shows only dots. Whether it has the keyboard.
pub fn field(ui: &egui::Ui, rect: Rect, id: Id, label: &str, example: &str, value: &mut String, hidden: bool) -> bool {
    write(ui.painter(), rect.left_top() + vec2(2.0, 6.0), label, medium(12.5), rect.width() - 4.0, QUIET);
    let sheet = Rect::from_min_max(rect.min + vec2(0.0, 16.0), rect.max);
    let ctx = ui.ctx().clone();
    let back = ui.painter().add(egui::Shape::Noop);
    // Where there's nothing yet, a press can put in what was copied.
    let paste = if hidden && value.is_empty() { button_width(ui, "Paste", false) } else { 0.0 };
    let inside = Rect::from_min_max(sheet.min + vec2(12.0, 0.0), sheet.max - vec2(12.0 + paste, 0.0));
    // Below the text, so a press beside it counts as one on it.
    let whole = ui.interact(sheet, id.with("around"), Sense::click()).on_hover_cursor(egui::CursorIcon::Text);
    let mut place = part(ui, sheet);
    let hint = egui::RichText::new(example).font(medium(13.5)).color(QUIET.gamma_multiply(0.6));
    let edit = egui::TextEdit::singleline(value).id(id).frame(egui::Frame::NONE).margin(egui::Margin::ZERO).font(medium(13.5)).text_color(TEXT).hint_text(hint).password(hidden).align(egui::Align2::LEFT_CENTER).desired_width(inside.width());
    let answer = place.put(inside, edit);
    if whole.clicked() {
        answer.request_focus();
    }
    if paste > 0.0 && button(ui, Rect::from_min_max(pos2(sheet.right() - paste - 4.0, sheet.top() + 4.0), sheet.max - Vec2::splat(4.0)), id.with("paste"), "Paste", None, Kind::Quiet, true) {
        answer.request_focus();
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
    }
    let on = motion::turn(&ctx, id.with("on"), answer.has_focus(), motion::QUICK);
    let edge = Stroke::new(1.0 + 0.5 * on, white(20).lerp_to_gamma(BLUE, on));
    ui.painter().set(back, egui::Shape::from(egui::epaint::RectShape::new(sheet, round(9.0), Color32::from_black_alpha(80), edge, StrokeKind::Inside)));
    answer.has_focus()
}

/// A few words next to each other, one of which counts. Gives back what was pressed.
pub fn segments(ui: &egui::Ui, end: Pos2, name: &str, words: &[&str], on: usize) -> Option<usize> {
    let sizes: Vec<f32> = words.iter().map(|w| layout(ui.painter(), w, bold(12.5), 200.0, TEXT).size().x.ceil() + 22.0).collect();
    let all = Rect::from_min_max(pos2(end.x - sizes.iter().sum::<f32>() - 6.0, end.y - 15.0), pos2(end.x, end.y + 15.0));
    ui.painter().rect_filled(all, round(9.0), Color32::from_black_alpha(90));
    let (mut left, mut pressed) = (all.left() + 3.0, None);
    for (at, (word, wide)) in words.iter().zip(sizes).enumerate() {
        let rect = Rect::from_min_size(pos2(left, all.top() + 3.0), vec2(wide, 24.0));
        left += wide;
        let answer = press(ui, rect, Id::unique((name, at)), word);
        let there = motion::turn(ui.ctx(), answer.id.with("on"), at == on, motion::QUICK);
        if there > 0.0 {
            let grown = Rect::from_center_size(rect.center(), rect.size() * (0.8 + 0.2 * there));
            ui.painter().rect_filled(grown, round(7.0), Color32::from_rgb(0x4A, 0x50, 0x54).gamma_multiply(there));
        }
        focused(ui.painter(), rect, 7.0, &answer);
        write_mid(ui.painter(), rect.center(), word, bold(12.5), wide, QUIET.lerp_to_gamma(TEXT, there.max(near(ui.ctx(), &answer))));
        if answer.clicked() {
            pressed = Some(at);
        }
    }
    pressed
}

/// From 5 to 100 in steps of 5. Gives back where it is, also while it's being dragged, and whether it was let go there just now.
pub fn slider(ui: &egui::Ui, rect: Rect, id: Id, says: &str, now: u8) -> (u8, bool) {
    let answer = ui.interact(rect, id, if ui.is_enabled() { Sense::click_and_drag() } else { Sense::hover() });
    answer.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), f64::from(now), says));
    let (ctx, painter) = (ui.ctx(), ui.painter());
    let track = Rect::from_center_size(rect.center(), vec2(rect.width() - 16.0, 4.0));
    let held = id.with("held");
    let mut to = ctx.data(|d| d.get_temp::<u8>(held)).unwrap_or(now);
    let mut let_go = false;
    if let Some(at) = answer.interact_pointer_pos().filter(|_| answer.is_pointer_button_down_on() || answer.dragged() || answer.clicked() || answer.drag_stopped()) {
        to = (egui::remap_clamp(at.x, track.x_range(), 5.0..=100.0) / 5.0).round() as u8 * 5;
        ctx.data_mut(|d| d.insert_temp(held, to));
    }
    if answer.has_focus() {
        // Otherwise the arrows would go on to the next button.
        ctx.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
        let step = ctx.input(|i| i.num_presses(egui::Key::ArrowRight) as i32 - i.num_presses(egui::Key::ArrowLeft) as i32);
        if step != 0 {
            (to, let_go) = ((i32::from(to) + step * 5).clamp(5, 100) as u8, true);
        }
    }
    if answer.clicked() || answer.drag_stopped() || let_go {
        ctx.data_mut(|d| d.remove::<u8>(held));
        let_go = true;
    }
    let along = motion::follow(ctx, id.with("at"), (f32::from(to) - 5.0) / 95.0, 0.08);
    let at = pos2(egui::lerp(track.x_range(), along), track.center().y);
    painter.rect_filled(track, round(2.0), white(38));
    painter.rect_filled(Rect::from_min_max(track.min, pos2(at.x, track.bottom())), round(2.0), BLUE);
    let lit = near(ctx, &answer);
    painter.circle_filled(at, 7.0 + lit, Color32::WHITE);
    focused(painter, rect, 8.0, &answer);
    (to, let_go)
}

/// What's behind it can be played.
pub fn play_sign(painter: &Painter, middle: Pos2, radius: f32, lit: f32) {
    painter.circle_filled(middle, radius, Color32::from_black_alpha(150).lerp_to_gamma(BLUE, lit));
    let by = radius * 0.4;
    let points = [vec2(-0.7, -1.0), vec2(1.05, 0.0), vec2(-0.7, 1.0)].map(|at| middle + at * by);
    painter.add(egui::Shape::convex_polygon(points.to_vec(), Color32::WHITE, Stroke::new(radius * 0.1, Color32::WHITE)));
}

/// How long a recording is, on its picture. `end` is its corner at the bottom right.
pub fn time_chip(painter: &Painter, end: Pos2, words: &str) {
    let galley = painter.layout_no_wrap(words.to_owned(), bold(12.0), Color32::WHITE);
    let chip = Rect::from_min_max(end - galley.size() - vec2(18.0, 9.0), end);
    painter.rect_filled(chip, round(12.0), Color32::from_black_alpha(178));
    painter.galley(chip.center() - galley.size() / 2.0, galley, Color32::WHITE);
}
