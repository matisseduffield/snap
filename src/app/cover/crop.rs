//! Cropping a picture that was taken before. The whole picture stays: what's kept is only a box, so it can always be made wider again.

use super::*;
use snap::crop::{self, Shape};

/// How close to an edge of the frame still pulls it.
const GRIP: f32 = 10.0;

fn cropping() -> Id {
    Id::unique("cropping")
}

/// Which part of the frame is there: a corner or an edge, with the way it goes, or its inside.
fn grip(rect: Rect, at: Pos2) -> Option<(i32, i32)> {
    // Something small still has an inside to move it by.
    let side = |at: f32, from: f32, to: f32| {
        let near = GRIP.min((to - from) / 4.0);
        if at < from + near { -1 } else if at > to - near { 1 } else { 0 }
    };
    rect.expand(GRIP).contains(at).then(|| (side(at.x, rect.left(), rect.right()), side(at.y, rect.top(), rect.bottom())))
}

/// Goes from one box to the next, or is there at once.
fn glide(ctx: &egui::Context, name: &str, to: Box2, now: bool) -> Rect {
    let side = |which: &str, to: i32| {
        let id = Id::unique((name, which));
        if now {
            motion::jump(ctx, id, to as f32);
        }
        motion::follow(ctx, id, to as f32, motion::QUICK)
    };
    Rect::from_min_max(pos2(side("left", to.left), side("top", to.top)), pos2(side("right", to.right), side("bottom", to.bottom)))
}

impl Cover {
    /// The part of the picture that's seen: what's kept of it, or everything while that's being chosen.
    fn seen(&self) -> Box2 {
        if self.frame.is_some() { self.grab.whole() } else { self.crop }
    }

    /// Where a picture that was taken before is, and the part of it that's seen.
    pub(super) fn laid(&self, ctx: &egui::Context, room: Rect) -> (View, Rect) {
        let seen = glide(ctx, "seen", self.seen(), self.frames == 0);
        // The frame is pulled by its edge, so that has to stay clear of the bar's second row.
        let above = egui::lerp(76.0..=112.0, motion::turn(ctx, cropping(), self.frame.is_some(), motion::QUICK));
        // As big as it is, unless that doesn't fit.
        let free = Rect::from_min_max(room.min + vec2(40.0, above), room.max - vec2(40.0, 40.0));
        let scale = (free.width() / seen.width()).min(free.height() / seen.height()).min(1.0 / ctx.pixels_per_point());
        let at = free.center() - seen.center().to_vec2() * scale;
        (View { at: pos2(motion::near(ctx, at.x), motion::near(ctx, at.y)), scale }, seen)
    }

    /// Keeps what's in the frame, and goes back to drawing.
    pub(super) fn crop_it(&mut self) {
        let Some(frame) = self.frame else { return };
        if frame.area != self.crop {
            self.note();
            self.crop = frame.area;
        }
        self.leave_crop();
    }

    fn leave_crop(&mut self) {
        (self.frame, self.tool) = (None, self.before);
        if matches!(self.drag, Some(Drag::Crop(..))) {
            self.drag = None;
        }
    }

    /// A drag of the frame is taken back.
    fn drop_frame(&mut self) -> bool {
        if let (Some(Drag::Crop(_, was, _)), Some(frame)) = (&self.drag, &mut self.frame) {
            frame.set(*was);
            self.drag = None;
            return true;
        }
        false
    }

    /// What a key does to the frame. False if it means what it always does.
    pub(super) fn crop_key(&mut self, key: Key, held: Modifiers) -> bool {
        let whole = self.grab.whole();
        let Some(frame) = &mut self.frame else { return false };
        let far = if held.shift { 10 } else { 1 };
        let by = match key {
            Key::ArrowLeft => (-far, 0),
            Key::ArrowRight => (far, 0),
            Key::ArrowUp => (0, -far),
            Key::ArrowDown => (0, far),
            Key::Enter => {
                self.crop_it();
                return true;
            }
            Key::Escape => {
                if !self.drop_frame() && self.open.take().is_none() {
                    self.leave_crop();
                }
                return true;
            }
            _ => return false,
        };
        frame.set(crop::slid(frame.area, by, whole));
        true
    }

    /// The mouse while there's a frame.
    pub(super) fn crop_pointer(&mut self, ctx: &egui::Context, view: View, held: Modifiers) {
        let (down, right, middle, twice, now_down) = ctx.input(|i| {
            let p = &i.pointer;
            (p.primary_pressed(), p.secondary_pressed(), p.button_pressed(PointerButton::Middle), p.button_double_clicked(PointerButton::Primary), p.primary_down())
        });
        let Some(frame) = &mut self.frame else { return };
        let (whole, at) = (self.grab.whole(), self.pointer);
        let way = grip(view.area(frame.area.rect()), view.place(at));
        if middle {
            return self.swap();
        }
        if right {
            if !self.drop_frame() && self.open.take().is_none() {
                self.leave_crop();
            }
            return;
        }
        if twice && way.is_some() {
            return self.crop_it();
        }
        if down {
            self.open = None;
            // All of the picture can't be moved, so in there a new one begins, as it does with Ctrl.
            let new = way == Some((0, 0)) && (frame.area == whole || held.ctrl);
            self.drag = Some(Drag::Crop(at, frame.area, way.filter(|_| !new)));
            return;
        }
        if let Some(Drag::Crop(from, was, way)) = self.drag {
            if !now_down {
                self.drag = None;
                return;
            }
            let steady = held.shift.then(|| if way.is_some() { crop::ratio(was) } else { 1.0 });
            let ratio = frame.shape.ratio(whole).or(steady);
            let by = ((at.x - from.x).round() as i32, (at.y - from.y).round() as i32);
            let area = match way {
                None if from.distance(at) * view.scale > SHAKE => crop::drawn(from, at, whole, ratio),
                Some((0, 0)) => crop::slid(was, by, whole),
                Some(way) if by != (0, 0) => crop::pulled(was, way, by, whole, ratio),
                _ => was,
            };
            if area != frame.area {
                frame.set(area);
            }
        }
    }

    pub(super) fn crop_cursor(&self, view: View) -> CursorIcon {
        let Some(frame) = self.frame else { return CursorIcon::Default };
        let way = match self.drag {
            Some(Drag::Crop(_, _, way)) => way,
            _ => grip(view.area(frame.area.rect()), view.place(self.pointer)).filter(|way| *way != (0, 0) || frame.area != self.grab.whole()),
        };
        match way {
            None => CursorIcon::Crosshair,
            Some((0, 0)) => CursorIcon::Move,
            Some((0, _)) => CursorIcon::ResizeVertical,
            Some((_, 0)) => CursorIcon::ResizeHorizontal,
            Some((x, y)) => if x == y { CursorIcon::ResizeNwSe } else { CursorIcon::ResizeNeSw },
        }
    }

    pub(super) fn choose_shape(&mut self, shape: Shape) {
        let whole = self.grab.whole();
        if let Some(frame) = &mut self.frame {
            frame.choose(shape, whole);
        }
    }

    /// Leaves out plain borders, as far as nothing is drawn on them. False if there are none.
    pub(super) fn trim(&mut self, painter: &Painter) -> bool {
        let Some(frame) = &mut self.frame else { return false };
        let Some(area) = crop::trimmed(&self.grab.picture, frame.area) else { return false };
        let drawn = self.marks.iter().filter(|mark| mark.tool != Tool::Spot).map(|mark| {
            let covers = mark.covers(bake::words_size(painter, mark));
            Box2::between(covers.min, covers.max).meet(frame.area)
        });
        let area = drawn.filter(|mark| !mark.is_empty()).fold(area, |all, mark| Box2::new(all.left.min(mark.left), all.top.min(mark.top), all.right.max(mark.right), all.bottom.max(mark.bottom)));
        let changed = area != frame.area;
        if changed {
            *frame = Frame::of(area);
        }
        changed
    }
}

impl App {
    /// The frame, with what's outside of it darker.
    pub(super) fn draw_crop(&self, painter: &Painter, cover: &Cover, view: View, seen: Rect, room: Rect) {
        let ctx = painter.ctx();
        let area = cover.frame.map_or(cover.crop, |frame| frame.area);
        let dragged = matches!(cover.drag, Some(Drag::Crop(..)));
        let frame = glide(ctx, "frame", area, dragged || cover.frames == 0);
        let there = motion::turn(ctx, cropping(), cover.frame.is_some(), motion::QUICK);
        let thirds = motion::turn(ctx, Id::unique("thirds"), dragged, motion::QUICK);
        if there == 0.0 {
            return;
        }
        let mut painter = painter.clone();
        painter.multiply_opacity(there);
        let near = |at: Pos2| pos2(motion::near(ctx, at.x), motion::near(ctx, at.y));
        let (all, rect) = (view.area(seen), view.area(frame));
        let rect = Rect::from_min_max(near(rect.min), near(rect.max));
        for (min, max) in [(all.min, pos2(all.right(), rect.top())), (pos2(all.left(), rect.bottom()), all.max), (pos2(all.left(), rect.top()), rect.left_bottom()), (rect.right_top(), pos2(all.right(), rect.bottom()))] {
            let dark = Rect::from_min_max(min, max);
            if dark.is_positive() {
                painter.rect_filled(dark, 0.0, Color32::from_black_alpha(140));
            }
        }
        if thirds > 0.0 && rect.width().min(rect.height()) > 40.0 {
            // Light and dark side by side, so they're seen on anything.
            for (by, ink) in [(0.5, white(110)), (1.5, Color32::from_black_alpha(60))] {
                let line = Stroke::new(1.0, ink.gamma_multiply(thirds));
                for part in [1.0 / 3.0, 2.0 / 3.0] {
                    let at = near(rect.min + rect.size() * part) + Vec2::splat(by);
                    painter.hline(rect.x_range(), at.y, line);
                    painter.vline(at.x, rect.y_range(), line);
                }
            }
        }
        ants(&painter, &corners(rect));
        for (at, way) in handles(rect) {
            // Where there's no room for all of them the corners are enough.
            let long = if way.0 == 0 { rect.width() } else if way.1 == 0 { rect.height() } else { f32::INFINITY };
            if long > 50.0 {
                knob(&painter, at);
            }
        }
        if self.prefs.info {
            let at = pos2(rect.left().min(room.right() - 130.0), rect.bottom() + 12.0);
            label(&painter, at, false, None, &format!("W: {} H: {}", area.wide(), area.high()));
        }
    }
}
