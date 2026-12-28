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
use std::collections::HashMap;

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
        ((at - self.at) / self.scale).to_pos2()
    }
}

/// A changed part of the shot, ready to be drawn.
#[derive(Clone)]
pub struct Patch {
    pub area: Box2,
    pub picture: TextureHandle,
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

pub fn patch(ctx: &egui::Context, mark: &Mark, shot: &RgbaImage) -> Option<Patch> {
    effects::patch(mark, shot).map(|(area, picture)| Patch { area, picture: texture(ctx, "patch", &picture) })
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
                let area = view.area(patch.area.rect());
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
                painter.image(patch.picture.id(), view.area(patch.area.rect()), WHOLE, Color32::WHITE);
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
        let input = egui::RawInput { screen_rect: Some(room), ..Default::default() };
        let out = ctx.clone().run_ui(input, |ui| {
            let painter = ui.ctx().layer_painter(egui::LayerId::background());
            spots(&painter, view, whole, marks);
            for mark in marks {
                draw(&painter, view, mark, patch(&ctx, mark, shot).as_ref(), false);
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
