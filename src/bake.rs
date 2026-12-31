//! How marks look, on the screen and in the finished picture alike: both are made of the same triangles, here filled in by hand the way
//! the graphics card does it. That way what's saved is what was seen.

use crate::{
    effects,
    marks::{Box2, Cut, Mark, Tool, ink},
};
use eframe::{
    egui::{
        self, Align2, ClippedPrimitive, Color32, CornerRadius, FontId, ImageData, Mesh, Painter, Pos2, Rect, Stroke, StrokeKind, TextureHandle, TextureId, TextureOptions, Vec2,
        epaint::{ClippedShape, Primitive, Vertex, textures::{TextureFilter, TexturesDelta}},
        pos2, vec2,
    },
};
use image::{Rgba, RgbaImage};
use popup::{look::{self, bold}, paint};
use std::{collections::HashMap, sync::Arc};

/// Where the shot is on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Its top left corner.
    pub at: Pos2,
    /// Points of the screen for each of its dots.
    pub scale: f32,
}

impl View {
    pub fn place(&self, at: Pos2) -> Pos2 {
        self.at + at.to_vec2() * self.scale
    }

    pub fn area(&self, area: Rect) -> Rect {
        Rect::from_min_max(self.place(area.min), self.place(area.max))
    }

    /// Back to the shot's dots.
    pub fn back(&self, at: Pos2) -> Pos2 {
        // On a screen that's scaled, a whole dot comes back as a tiny bit less than itself, and would count as the one before it.
        let whole = |at: f32| if (at - at.round()).abs() < 1.0 / 64.0 { at.round() } else { at };
        let at = (at - self.at) / self.scale;
        pos2(whole(at.x), whole(at.y))
    }
}

/// What an effect made of a part of the shot.
pub struct Change {
    area: Box2,
    picture: RgbaImage,
    /// The marks it came from: those below it, and itself.
    of: Vec<Mark>,
}

/// A changed part of the shot, ready to be drawn.
#[derive(Clone)]
pub struct Patch {
    change: Arc<Change>,
    picture: TextureHandle,
}

pub fn texture(ctx: &egui::Context, name: &str, picture: &RgbaImage) -> TextureHandle {
    // The graphics card has a limit, and going over it would end the program. It's only what's seen that gets coarser.
    let part = ctx.input(|i| i.max_texture_side) as f32 / picture.width().max(picture.height()) as f32;
    let smaller;
    let picture = if part < 1.0 {
        let less = |many: u32| ((many as f32 * part) as u32).max(1);
        smaller = image::imageops::thumbnail(picture, less(picture.width()), less(picture.height()));
        &smaller
    } else {
        picture
    };
    let size = [picture.width() as usize, picture.height() as usize];
    // Close by, each dot of the screen is a square.
    let how = TextureOptions { magnification: TextureFilter::Nearest, ..TextureOptions::LINEAR };
    ctx.load_texture(name, egui::ColorImage::from_rgba_unmultiplied(size, picture.as_raw()), how)
}

/// What each effect makes of what's below it: the shot, and everything that was drawn on it before. Made from the shot alone, a second
/// effect would bring back what the first one hid. What's in `known` and still right isn't made again.
fn changes(shot: &RgbaImage, marks: &[Mark], known: &[Option<Patch>]) -> Vec<Option<Arc<Change>>> {
    let known = |at: usize| known.get(at).and_then(Option::as_ref).map(|patch| &patch.change);
    let mut all: Vec<Option<Arc<Change>>> = Vec::with_capacity(marks.len());
    for (at, mark) in marks.iter().enumerate() {
        let change = effects::looks_at(mark, shot).and_then(|around| {
            // Spotlights don't count, as the dark is below every effect.
            let below: Vec<usize> = (0..at).filter(|at| marks[*at].tool != Tool::Spot && !marks[*at].reach().meet(around).is_empty()).collect();
            let of: Vec<Mark> = below.iter().map(|at| &marks[*at]).chain([mark]).cloned().collect();
            let as_before = |at: usize| match (known(at), &all[at]) {
                (Some(was), Some(is)) => Arc::ptr_eq(was, is),
                (was, is) => was.is_none() && is.is_none(),
            };
            if let Some(was) = known(at).filter(|was| was.of == of && below.iter().all(|at| as_before(*at))) {
                return Some(was.clone());
            }
            let (area, picture) = if below.is_empty() {
                effects::patch(mark, shot)?
            } else {
                let under: Vec<_> = below.iter().map(|at| (&marks[*at], all[*at].clone())).collect();
                let mut mark = mark.clone();
                mark.moved(vec2(-around.left as f32, -around.top as f32));
                let (area, picture) = effects::patch_of(&mark, &painted(shot, around, &[], &under, true), (around.left, around.top))?;
                (area.moved(around.left, around.top), picture)
            };
            Some(Arc::new(Change { area, picture, of }))
        });
        all.push(change);
    }
    all
}

/// The changed parts for these marks. Those from before that are still right stay as they are.
pub fn patches(ctx: &egui::Context, shot: &RgbaImage, marks: &[Mark], known: &[Option<Patch>]) -> Vec<Option<Patch>> {
    let all = changes(shot, marks, known).into_iter().enumerate();
    all.map(|(at, change)| {
        let change = change?;
        match known.get(at) {
            Some(Some(was)) if Arc::ptr_eq(&was.change, &change) => Some(was.clone()),
            _ => Some(Patch { picture: texture(ctx, "patch", &change.picture), change }),
        }
    })
    .collect()
}

const WHOLE: Rect = Rect { min: Pos2::ZERO, max: pos2(1.0, 1.0) };

fn letters(mark: &Mark, scale: f32) -> FontId {
    bold(mark.style.size * scale)
}

/// How big its words are, in dots.
pub fn words_size(painter: &Painter, mark: &Mark) -> Vec2 {
    if mark.words.is_empty() {
        return Vec2::ZERO;
    }
    painter.layout_no_wrap(mark.words.clone(), letters(mark, 1.0), Color32::WHITE).size()
}

/// Black or white, whichever can be read on it.
pub fn readable(on: Color32) -> Color32 {
    let light = 0.299 * f32::from(on.r()) + 0.587 * f32::from(on.g()) + 0.114 * f32::from(on.b());
    if light > 170.0 { look::PANEL } else { Color32::WHITE }
}

fn ring(area: Rect) -> Vec<Pos2> {
    const MANY: usize = 96;
    (0..MANY).map(|i| area.center() + area.size() / 2.0 * Vec2::angled(i as f32 / MANY as f32 * std::f32::consts::TAU)).collect()
}

fn round_area(painter: &Painter, area: Rect, colour: Color32) {
    if colour.a() > 0 {
        painter.add(egui::Shape::convex_polygon(ring(area), colour, Stroke::NONE));
    }
}

/// `caret` shows where the next letter goes.
pub fn draw(painter: &Painter, view: View, mark: &Mark, patch: Option<&Patch>, caret: bool) {
    if mark.style.shadow && !matches!(mark.tool, Tool::Blur | Tool::Pixels | Tool::Eraser | Tool::Marker | Tool::Spot) {
        let far = (1.0 + mark.style.size * 0.06).min(3.0) * view.scale;
        shape(painter, View { at: view.at + vec2(far * 0.6, far), ..view }, mark, None, false, Some(Color32::from_black_alpha(90)));
    }
    shape(painter, view, mark, patch, caret, None);
}

fn shape(painter: &Painter, view: View, mark: &Mark, patch: Option<&Patch>, caret: bool, all: Option<Color32>) {
    let style = mark.style;
    let colour = all.unwrap_or(ink(style.colour));
    let fill = if style.fill[3] == 0 { Color32::TRANSPARENT } else { all.unwrap_or(ink(style.fill)) };
    let wide = style.size * view.scale;
    let area = view.area(mark.rect());
    let round = style.round * view.scale;
    match mark.tool {
        Tool::Square => {
            painter.rect_filled(area, CornerRadius::same(round as u8), fill);
            painter.rect_stroke(area, CornerRadius::same(round as u8), Stroke::new(wide, colour), StrokeKind::Middle);
        }
        Tool::Ellipse => {
            round_area(painter, area, fill);
            paint::line(painter, &ring(area), true, wide, colour);
        }
        Tool::Pen => paint::line(painter, &smooth(&mark.path).iter().map(|at| view.place(*at)).collect::<Vec<_>>(), false, wide, colour),
        Tool::Line => paint::line(painter, &[view.place(mark.from), view.place(mark.to)], false, wide, colour),
        Tool::Arrow => {
            let (from, to) = (view.place(mark.from), view.place(mark.to));
            let way = (to - from).normalized();
            let long = (wide * 4.2 + 6.0 * view.scale).min(from.distance(to) * 0.8);
            let half = long * 0.46;
            paint::line(painter, &[from, to - way * long * 0.82], false, wide, colour);
            let back = to - way * long;
            painter.add(egui::Shape::convex_polygon(vec![to, back + way.rot90() * half, back - way.rot90() * half], colour, Stroke::NONE));
        }
        Tool::Text => {
            let galley = painter.layout_no_wrap(mark.words.clone(), letters(mark, view.scale), colour);
            let start = view.place(mark.from);
            let size = galley.size();
            if fill.a() > 0 && !mark.words.is_empty() {
                let room = Rect::from_min_size(start, size).expand2(vec2(9.0, 4.0) * view.scale);
                painter.rect_filled(room, CornerRadius::same((8.0 * view.scale) as u8), fill);
            }
            // On a box the letters need no shadow of their own.
            if all.is_none() || fill.a() == 0 {
                let end = galley.rows.last().map_or(start, |row| start + vec2(row.rect().right(), row.rect().top()));
                painter.galley(start, galley, colour);
                if caret {
                    painter.vline(end.x + 1.0, end.y..=end.y + wide * 1.2, Stroke::new((1.5 * view.scale).max(1.0), colour));
                }
            }
        }
        Tool::Balloon => {
            let tail = 16.0f32.min(area.height() * 0.4) * view.scale.max(0.5);
            let foot = pos2(area.left() + area.width() * 0.22, area.bottom() - 1.0);
            painter.rect_filled(area, CornerRadius::same(round as u8), fill);
            painter.add(egui::Shape::convex_polygon(vec![foot - vec2(tail * 0.5, 0.0), foot + vec2(tail * 0.6, 0.0), foot + vec2(-tail * 0.7, tail)], fill, Stroke::NONE));
            if all.is_none() {
                let mut job = egui::text::LayoutJob::simple(mark.words.clone(), letters(mark, view.scale), colour, (area.width() - 16.0 * view.scale).max(1.0));
                job.halign = egui::Align::Center;
                let galley = painter.layout_job(job);
                let start = pos2(area.center().x, area.center().y - galley.size().y / 2.0);
                let end = galley.rows.last().map_or(start, |row| start + vec2(row.rect().right(), row.rect().top()));
                painter.galley(start, galley, colour);
                if caret {
                    painter.vline(end.x + 1.0, end.y..=end.y + wide * 1.2, Stroke::new((1.5 * view.scale).max(1.0), colour));
                }
            }
        }
        Tool::Step => {
            let middle = view.place(mark.from);
            painter.circle_filled(middle, wide, colour);
            if all.is_none() {
                painter.text(middle, Align2::CENTER_CENTER, &mark.words, bold(wide * if mark.words.len() > 1 { 0.95 } else { 1.15 }), readable(colour));
            }
        }
        Tool::Magnify => {
            if let Some(patch) = patch {
                let area = view.area(patch.change.area.rect());
                let mut mesh = Mesh::with_texture(patch.picture.id());
                mesh.vertices.push(Vertex { pos: area.center(), uv: pos2(0.5, 0.5), color: Color32::WHITE });
                for at in ring(area) {
                    mesh.vertices.push(Vertex { pos: at, uv: ((at - area.min) / area.size()).to_pos2(), color: Color32::WHITE });
                }
                let many = mesh.vertices.len() as u32 - 1;
                (0..many).for_each(|i| mesh.add_triangle(0, i + 1, (i + 1) % many + 1));
                painter.add(mesh);
            }
            paint::line(painter, &ring(area), true, 3.0 * view.scale, colour);
        }
        Tool::Blur | Tool::Pixels | Tool::Eraser | Tool::Marker => {
            if let Some(patch) = patch {
                painter.image(patch.picture.id(), view.area(patch.change.area.rect()), WHOLE, Color32::WHITE);
            }
        }
        // All of these are done at once, see `spots`.
        Tool::Spot | Tool::Select | Tool::Area | Tool::AreaEllipse | Tool::AreaFree | Tool::Crop => {}
    }
}

/// A hand shakes a little.
fn smooth(path: &[Pos2]) -> Vec<Pos2> {
    if path.len() < 4 {
        return path.to_vec();
    }
    (0..path.len())
        .map(|i| {
            let near = &path[i.saturating_sub(2)..(i + 3).min(path.len())];
            if i == 0 || i == path.len() - 1 { path[i] } else { (near.iter().fold(Vec2::ZERO, |sum, at| sum + at.to_vec2()) / near.len() as f32).to_pos2() }
        })
        .collect()
}

/// Everything but what's in a spotlight gets darker.
pub fn spots(painter: &Painter, view: View, whole: Box2, marks: &[Mark]) {
    let lit: Vec<&Mark> = marks.iter().filter(|mark| mark.tool == Tool::Spot).collect();
    let Some(last) = lit.last() else { return };
    let mut dark = vec![whole];
    for mark in &lit {
        dark = dark.into_iter().flat_map(|piece| piece.without(Box2::between(mark.from, mark.to))).collect();
    }
    let shade = Color32::from_black_alpha((last.style.size.clamp(0.0, 95.0) * 2.55) as u8);
    for piece in dark {
        painter.rect_filled(view.area(piece.rect()), 0.0, shade);
    }
}

/// This part of the shot with these marks on it, each with what it changed, and with the spotlights that are among `lit`.
fn painted(shot: &RgbaImage, around: Box2, lit: &[Mark], marks: &[(&Mark, Option<Arc<Change>>)], clear: bool) -> RgbaImage {
    let size = (around.wide() as u32, around.high() as u32);
    let mut picture = image::imageops::crop_imm(shot, around.left as u32, around.top as u32, size.0, size.1).to_image();
    if clear {
        // What's drawn is laid over colours that are as dim as they're see-through.
        picture.pixels_mut().for_each(|dot| (0..3).for_each(|c| dot[c] = (u16::from(dot[c]) * u16::from(dot[3]) / 255) as u8));
    } else {
        // Whatever was there before, a screen isn't see-through.
        picture.pixels_mut().for_each(|dot| dot[3] = 255);
    }
    if !marks.is_empty() {
        let ctx = egui::Context::default();
        look::style(&ctx);
        let room = Rect::from_min_size(Pos2::ZERO, vec2(size.0 as f32, size.1 as f32));
        let view = View { at: pos2(-around.left as f32, -around.top as f32), scale: 1.0 };
        // No graphics card has a say in this, so no effect is too wide for it.
        let input = egui::RawInput { screen_rect: Some(room), max_texture_side: Some(shot.width().max(shot.height()).max(2048) as usize), ..Default::default() };
        let out = ctx.clone().run_ui(input, |ui| {
            let painter = ui.ctx().layer_painter(egui::LayerId::background());
            spots(&painter, view, Box2::new(0, 0, shot.width() as i32, shot.height() as i32), lit);
            for (mark, change) in marks {
                let patch = change.clone().map(|change| Patch { picture: texture(&ctx, "patch", &change.picture), change });
                draw(&painter, view, mark, patch.as_ref(), false);
            }
        });
        let mut paper = Paper::default();
        paper.take(out.textures_delta, out.shapes);
        paper.over(&ctx, &mut picture, 1.0);
    }
    if clear {
        for dot in picture.pixels_mut().filter(|dot| dot[3] > 0) {
            let solid = u16::from(dot[3]);
            (0..3).for_each(|c| dot[c] = (u16::from(dot[c]) * 255 / solid).min(255) as u8);
        }
    }
    picture
}

/// The finished picture: what's cut out of the shot, with everything that was drawn on it.
pub fn bake(shot: &RgbaImage, cut: &Cut, marks: &[Mark]) -> RgbaImage {
    bake_on(shot, cut, marks, false)
}

/// The same on a picture that may be see-through in places, and stays that way.
pub fn bake_on(shot: &RgbaImage, cut: &Cut, marks: &[Mark], clear: bool) -> RgbaImage {
    let whole = Box2::new(0, 0, shot.width() as i32, shot.height() as i32);
    let around = cut.around().meet(whole);
    if around.is_empty() {
        return RgbaImage::new(1, 1);
    }
    let all: Vec<_> = marks.iter().zip(changes(shot, marks, &[])).collect();
    let mut picture = painted(shot, around, marks, &all, clear);
    if !matches!(cut, Cut::Square(_)) {
        for (x, y, dot) in picture.enumerate_pixels_mut() {
            // Four looks at each dot make a soft edge.
            let (x, y) = (x as f32 + around.left as f32, y as f32 + around.top as f32);
            let inside = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)].iter().filter(|(a, b)| cut.holds(x + a, y + b)).count();
            dot[3] = (inside * 255 / 4) as u8;
            if inside == 0 {
                *dot = Rgba([0; 4]);
            }
        }
    }
    picture
}

/// What a frame drew, and the pictures and letters it was drawn with.
#[derive(Default)]
pub struct Paper {
    textures: HashMap<TextureId, ([usize; 2], Vec<Color32>, bool)>,
    pub shapes: Vec<ClippedShape>,
}

impl Paper {
    pub fn take(&mut self, mut delta: TexturesDelta, shapes: Vec<ClippedShape>) {
        for (id, changes) in delta.set.drain() {
            for change in changes {
                let ImageData::Color(image) = change.image;
                let Some([left, top]) = change.pos else {
                    self.textures.insert(id, (image.resolution(), image.pixels().to_vec(), change.options.magnification == TextureFilter::Nearest));
                    continue;
                };
                let (size, dots, _) = self.textures.get_mut(&id).expect("a part of a texture that isn't there");
                for (y, line) in image.pixels().chunks_exact(image.resolution()[0]).enumerate() {
                    let start = (top + y) * size[0] + left;
                    dots[start..start + line.len()].copy_from_slice(line);
                }
            }
        }
        for id in delta.free.drain() {
            // Something may have been drawn with it in this very frame.
            if !shapes.iter().any(|shape| shape.shape.texture_id() == id) {
                self.textures.remove(&id);
            }
        }
        self.shapes = shapes;
    }

    /// The frame on top of a picture, `scale` dots to a point.
    pub fn over(&self, ctx: &egui::Context, picture: &mut RgbaImage, scale: f32) {
        for ClippedPrimitive { clip_rect, primitive } in ctx.tessellate(self.shapes.clone(), scale) {
            let Primitive::Mesh(mesh) = primitive else { continue };
            let Some(texture) = self.textures.get(&mesh.texture_id) else { continue };
            let clip = Rect::from_min_max((clip_rect.min.to_vec2() * scale).round().to_pos2(), (clip_rect.max.to_vec2() * scale).round().to_pos2());
            fill(picture, &mesh, clip, scale, texture);
        }
    }
}

fn floats(colour: Color32) -> [f32; 4] {
    colour.to_array().map(f32::from)
}

fn fill(picture: &mut RgbaImage, mesh: &Mesh, clip: Rect, scale: f32, texture: &([usize; 2], Vec<Color32>, bool)) {
    let clip = clip.intersect(Rect::from_min_size(Pos2::ZERO, vec2(picture.width() as f32, picture.height() as f32)));
    for three in mesh.indices.chunks_exact(3) {
        let mut corners = [0, 1, 2].map(|i| &mesh.vertices[three[i] as usize]);
        let mut at = corners.map(|corner| corner.pos * scale);
        let cross = |a: Pos2, b: Pos2, p: Pos2| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
        let mut size = cross(at[0], at[1], at[2]);
        if size == 0.0 {
            continue;
        }
        if size < 0.0 {
            corners.swap(1, 2);
            at.swap(1, 2);
            size = -size;
        }
        let colours = corners.map(|corner| floats(corner.color));
        let around = Rect::from_points(&at).intersect(clip);
        if !around.is_positive() {
            continue;
        }
        for y in around.top().floor() as u32..(around.bottom().ceil() as u32).min(picture.height()) {
            for x in around.left().floor() as u32..(around.right().ceil() as u32).min(picture.width()) {
                let middle = pos2(x as f32 + 0.5, y as f32 + 0.5);
                if !clip.contains(middle) {
                    continue;
                }
                // How much each corner counts. A dot right on the edge of two triangles belongs to only one of them.
                let part = [(1, 2), (2, 0), (0, 1)].map(|(a, b)| {
                    let (way, much) = (at[b] - at[a], cross(at[a], at[b], middle));
                    let mine = way.y < 0.0 || (way.y == 0.0 && way.x > 0.0);
                    if much > 0.0 || (much == 0.0 && mine) { much / size } else { -1.0 }
                });
                if part.iter().any(|part| *part < 0.0) {
                    continue;
                }
                let mix = |of: [f32; 3]| of[0] * part[0] + of[1] * part[1] + of[2] * part[2];
                let dot = looked_up(texture, mix(corners.map(|c| c.uv.x)), mix(corners.map(|c| c.uv.y)));
                let ink: [f32; 4] = std::array::from_fn(|i| dot[i] / 255.0 * mix([colours[0][i], colours[1][i], colours[2][i]]));
                let under = picture.get_pixel_mut(x, y);
                let left = 1.0 - ink[3] / 255.0;
                *under = Rgba(std::array::from_fn(|i| (ink[i] + f32::from(under[i]) * left).round().clamp(0.0, 255.0) as u8));
            }
        }
    }
}

/// Between the four nearest dots of a texture, or the nearest one.
fn looked_up((size, dots, sharp): &([usize; 2], Vec<Color32>, bool), u: f32, v: f32) -> [f32; 4] {
    let dot = |x: f32, y: f32| floats(dots[(y.max(0.0) as usize).min(size[1] - 1) * size[0] + (x.max(0.0) as usize).min(size[0] - 1)]);
    if *sharp {
        return dot(u * size[0] as f32, v * size[1] as f32);
    }
    let (x, y) = (u * size[0] as f32 - 0.5, v * size[1] as f32 - 0.5);
    let (left, top) = (x.floor(), y.floor());
    let (right, down) = (x - left, y - top);
    let four = [(dot(left, top), (1.0 - right) * (1.0 - down)), (dot(left + 1.0, top), right * (1.0 - down)), (dot(left, top + 1.0), (1.0 - right) * down), (dot(left + 1.0, top + 1.0), right * down)];
    std::array::from_fn(|i| four.iter().map(|(dot, part)| dot[i] * part).sum())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::marks::{NOTHING, Style};

    fn shot() -> RgbaImage {
        RgbaImage::from_fn(300, 200, |x, y| Rgba([(x % 256) as u8, (y % 256) as u8, 40, 255]))
    }

    fn mark(tool: Tool, from: (f32, f32), to: (f32, f32)) -> Mark {
        Mark { to: pos2(to.0, to.1), style: Style { shadow: false, ..Style::of(tool) }, ..Mark::new(tool, pos2(from.0, from.1), Style::of(tool)) }
    }

    #[test]
    fn a_picture_that_is_see_through_in_places_stays_that_way() {
        let shot = RgbaImage::from_fn(60, 60, |x, _| Rgba(if x < 30 { [0; 4] } else { [200, 100, 40, 128] }));
        let mut mark = Mark::new(Tool::Line, pos2(5.0, 30.0), Default::default());
        mark.to = pos2(55.0, 30.0);
        let done = bake_on(&shot, &Cut::Square(Box2::new(0, 0, 60, 60)), &[mark], true);
        assert_eq!(done.get_pixel(10, 5), &Rgba([0; 4]));
        let half = done.get_pixel(50, 5);
        assert!(half[3] == 128 && half[0].abs_diff(200) < 3 && half[1].abs_diff(100) < 3, "{half:?}");
        assert!(done.get_pixel(10, 30)[3] > 250);
    }

    #[test]
    fn an_untouched_shot_is_the_screen_dot_for_dot() {
        let picture = bake(&shot(), &Cut::Square(Box2::new(20, 30, 120, 90)), &[]);
        assert_eq!(picture.dimensions(), (100, 60));
        assert!(picture.enumerate_pixels().all(|(x, y, dot)| dot == shot().get_pixel(x + 20, y + 30)));
        // Beyond the edge of the screen there's nothing to take.
        assert_eq!(bake(&shot(), &Cut::Square(Box2::new(250, 150, 400, 400)), &[]).dimensions(), (50, 50));
    }

    #[test]
    fn the_pointer_is_on_the_dot_that_windows_says() {
        for percent in [100, 125, 150, 175, 200, 225, 250, 300, 350] {
            let scale = percent as f32 / 100.0;
            let view = View { at: Pos2::ZERO, scale: 1.0 / scale };
            assert!((0..15_360).all(|dot| view.back(pos2(dot as f32 / scale, 0.0)).x as i32 == dot), "{percent}%");
        }
        // Between two dots of a picture that's bigger than itself it stays there.
        let view = View { at: Pos2::ZERO, scale: 4.0 };
        assert_eq!(view.back(pos2(9.0, 3.0)), pos2(2.25, 0.75));
    }

    #[test]
    fn a_wide_effect_is_as_sharp_as_a_small_one() {
        let shot = RgbaImage::from_fn(3000, 40, |x, _| Rgba(if x % 2 == 0 { [255; 4] } else { [0, 0, 0, 255] }));
        for (wide, high) in [(3000, 40), (40, 3000)] {
            let shot = if wide > high { shot.clone() } else { image::imageops::rotate90(&shot) };
            let over = mark(Tool::Marker, (0.0, 0.0), (wide as f32 - 1.0, high as f32 - 1.0));
            let done = bake(&shot, &Cut::Square(Box2::new(0, 0, wide, high)), &[over]);
            assert!(done.enumerate_pixels().all(|(x, y, dot)| dot.0 == if shot.get_pixel(x, y)[0] == 255 { [255, 0xE6, 0, 255] } else { [0, 0, 0, 255] }), "{wide} x {high}");
        }
    }

    #[test]
    fn marks_go_where_they_were_drawn_and_nowhere_else() {
        let arrow = mark(Tool::Arrow, (60.0, 60.0), (160.0, 60.0));
        let picture = bake(&shot(), &Cut::Square(Box2::new(20, 30, 220, 130)), &[arrow]);
        let red = Rgba(crate::marks::RED);
        assert_eq!(*picture.get_pixel(60, 30), red, "on its line");
        assert_eq!(*picture.get_pixel(130, 30), red, "in its head");
        assert_eq!(picture.get_pixel(60, 60), shot().get_pixel(80, 90), "below it");
    }

    #[test]
    fn effects_end_exactly_at_their_edge() {
        let hide = mark(Tool::Pixels, (50.0, 50.0), (89.0, 79.0));
        let picture = bake(&shot(), &Cut::Square(Box2::new(0, 0, 300, 200)), &[hide]);
        for (x, y, dot) in picture.enumerate_pixels() {
            let inside = (50..90).contains(&x) && (50..80).contains(&y);
            assert!(inside || dot == shot().get_pixel(x, y), "{x} {y}");
        }
        assert_eq!(picture.get_pixel(50, 50), picture.get_pixel(61, 61), "the same block");
    }

    const EFFECTS: [Tool; 5] = [Tool::Blur, Tool::Pixels, Tool::Marker, Tool::Eraser, Tool::Magnify];

    #[test]
    fn the_finished_picture_is_the_same_whatever_was_hidden() {
        let whole = Cut::Square(Box2::new(0, 0, 200, 100));
        let paper = RgbaImage::from_pixel(200, 100, Rgba([255; 4]));
        let words = |words: &str| Mark { words: words.into(), style: Style { size: 16.0, ..Style::of(Tool::Text) }, ..mark(Tool::Text, (30.0, 40.0), (30.0, 40.0)) };
        let hidden = ["", "hunter2", "Maple-4821", "iiiiiiiiii", "WWWWWWWW"];
        for hides in [Tool::Blur, Tool::Pixels] {
            for then in EFFECTS.map(Some).into_iter().chain([None]) {
                let over: Vec<Mark> = [Some(hides), then].into_iter().flatten().map(|tool| mark(tool, (20.0, 30.0), (180.0, 80.0))).collect();
                // On the shot, and drawn on it before.
                let on = hidden.map(|secret| bake(&bake(&paper, &whole, &[words(secret)]), &whole, &over));
                let below = hidden.map(|secret| bake(&paper, &whole, &[&[words(secret)], &over[..]].concat()));
                assert!(on.iter().chain(&below).all(|picture| *picture == on[0]), "{then:?} over {hides:?}");
            }
        }
    }

    #[test]
    fn nothing_shines_through_on_a_picture_that_is_see_through() {
        let whole = Cut::Square(Box2::new(0, 0, 200, 100));
        let shot = |every: u32| RgbaImage::from_fn(200, 100, |x, y| Rgba([200, 200, 200, if (30..170).contains(&x) && (40..70).contains(&y) && x % every == 0 { 255 } else { 0 }]));
        for hides in [Tool::Blur, Tool::Pixels] {
            let [a, b] = [2, 7].map(|every| bake_on(&shot(every), &whole, &[mark(hides, (20.0, 30.0), (180.0, 80.0))], true));
            assert!(a == b, "{hides:?}");
        }
    }

    #[test]
    fn an_effect_is_also_about_what_was_drawn_before_it() {
        let whole = Cut::Square(Box2::new(0, 0, 300, 200));
        let plain = RgbaImage::from_pixel(300, 200, Rgba([255; 4]));
        let line = mark(Tool::Line, (60.0, 100.0), (240.0, 100.0));
        let over = |tool| bake(&plain, &whole, &[line.clone(), mark(tool, (40.0, 60.0), (260.0, 140.0))]);
        // A highlighter leaves the line where it is, in both of their colours.
        assert_eq!(over(Tool::Marker).get_pixel(150, 100), &Rgba([0xF2, 0x36, 0, 255]));
        assert_eq!(over(Tool::Marker).get_pixel(150, 80), &Rgba([0xFF, 0xE6, 0, 255]));
        // The others change it as they change the shot. Those that hide leave nothing of its red.
        for hides in [Tool::Blur, Tool::Pixels] {
            assert!(over(hides).get_pixel(150, 100)[1] > 150, "{hides:?}");
        }
        assert_eq!(over(Tool::Eraser).get_pixel(150, 100), &Rgba([255; 4]));
        assert!(over(Tool::Magnify).get_pixel(150, 103)[1] < 70, "twice as thick");
    }

    #[test]
    fn only_effects_that_something_changed_below_are_made_again() {
        let ctx = egui::Context::default();
        let shot = shot();
        let mut marks = vec![mark(Tool::Pixels, (20.0, 20.0), (60.0, 60.0)), mark(Tool::Marker, (40.0, 40.0), (90.0, 60.0)), mark(Tool::Blur, (80.0, 50.0), (120.0, 90.0)), mark(Tool::Blur, (200.0, 150.0), (240.0, 190.0))];
        let first = patches(&ctx, &shot, &marks, &[]);
        let same = |a: &[Option<Patch>], b: &[Option<Patch>]| a.iter().zip(b).map(|(a, b)| Arc::ptr_eq(&a.as_ref().unwrap().change, &b.as_ref().unwrap().change)).collect::<Vec<_>>();
        assert_eq!(same(&first, &patches(&ctx, &shot, &marks, &first)), [true; 4]);
        // The third doesn't touch the first, but the one between them.
        marks[0].style.size = 6.0;
        let then = patches(&ctx, &shot, &marks, &first);
        assert_eq!(same(&first, &then), [false, false, false, true]);
        let fresh = patches(&ctx, &shot, &marks, &[]);
        assert!(then.iter().zip(&fresh).all(|(a, b)| a.as_ref().unwrap().change.picture == b.as_ref().unwrap().change.picture));
    }

    #[test]
    fn nothing_that_is_drawn_is_out_of_a_marks_reach() {
        let plain = RgbaImage::from_pixel(1400, 900, Rgba([0, 0, 0, 255]));
        for tool in Tool::DRAWS.into_iter().filter(|tool| *tool != Tool::Spot && *tool != Tool::Select) {
            for size in Style::sizes(tool).iter().copied().chain([4.0]) {
                for words in ["WWWW\nW\nWWWWWWWW", "W W W W W W W W W W W W W W W W W W W"] {
                    let style = Style { size, colour: [255; 4], fill: [255; 4], shadow: false, ..Style::of(tool) };
                    let mark = Mark { to: pos2(560.0, 460.0), words: if tool == Tool::Step { "100" } else { words }.into(), style, ..Mark::new(tool, pos2(500.0, 400.0), style) };
                    let around = mark.reach();
                    let done = bake(&plain, &Cut::Square(Box2::new(0, 0, 1400, 900)), &[mark]);
                    assert!(done.enumerate_pixels().all(|(x, y, dot)| dot[0] == 0 || around.holds(x as i32, y as i32)), "{tool:?} {size} {around:?}");
                }
            }
        }
    }

    #[test]
    fn words_and_numbers_are_there() {
        let mut words = mark(Tool::Text, (40.0, 40.0), (40.0, 40.0));
        words.words = "Here".into();
        let mut step = mark(Tool::Step, (200.0, 100.0), (200.0, 100.0));
        step.words = "1".into();
        let picture = bake(&shot(), &Cut::Square(Box2::new(0, 0, 300, 200)), &[words, step]);
        let red = |area: Box2| (area.left..area.right).flat_map(|x| (area.top..area.bottom).map(move |y| (x, y))).filter(|(x, y)| picture.get_pixel(*x as u32, *y as u32)[0] > 240).count();
        assert!(red(Box2::new(40, 40, 110, 70)) > 150);
        assert_eq!(*picture.get_pixel(186, 100), Rgba(crate::marks::RED));
    }

    #[test]
    fn a_round_area_has_clear_corners() {
        let picture = bake(&shot(), &Cut::Ellipse(Box2::new(0, 0, 100, 60)), &[]);
        assert_eq!((picture.get_pixel(0, 0)[3], picture.get_pixel(50, 30)[3]), (0, 255));
    }

    #[test]
    fn a_spotlight_darkens_the_rest() {
        let picture = bake(&shot(), &Cut::Square(Box2::new(0, 0, 300, 200)), &[mark(Tool::Spot, (100.0, 50.0), (199.0, 99.0))]);
        assert_eq!(picture.get_pixel(150, 80), shot().get_pixel(150, 80));
        assert!(picture.get_pixel(250, 150)[0] < 120);
        assert_eq!(NOTHING[3], 0);
    }
}
