//! What can be drawn on a shot, and the area that's cut out of it. Everything is in the shot's own dots.

use eframe::egui::{Color32, Pos2, Rect, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};

/// In the order of the bar, which is ShareX's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tool { Area, AreaEllipse, AreaFree, Select, Square, Ellipse, Pen, Line, Arrow, Text, Balloon, Step, Magnify, Spot, Eraser, Blur, Pixels, Marker, Crop }

impl Tool {
    pub const AREAS: [Self; 3] = [Self::Area, Self::AreaEllipse, Self::AreaFree];
    pub const DRAWS: [Self; 15] = [
        Self::Select, Self::Square, Self::Ellipse, Self::Line, Self::Arrow, Self::Pen, Self::Text, Self::Balloon, Self::Step, Self::Marker, Self::Eraser, Self::Blur, Self::Pixels, Self::Magnify, Self::Spot,
    ];

    pub fn is_area(self) -> bool {
        Self::AREAS.contains(&self)
    }

    pub fn draws(self) -> bool {
        Self::DRAWS.contains(&self)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Area => "Area",
            Self::AreaEllipse => "Round area",
            Self::AreaFree => "Free area",
            Self::Select => "Select and move",
            Self::Square => "Rectangle",
            Self::Ellipse => "Ellipse",
            Self::Pen => "Pen",
            Self::Line => "Line",
            Self::Arrow => "Arrow",
            Self::Text => "Text",
            Self::Balloon => "Speech balloon",
            Self::Step => "Number",
            Self::Magnify => "Magnify",
            Self::Spot => "Spotlight",
            Self::Eraser => "Smart eraser",
            Self::Blur => "Blur",
            Self::Pixels => "Pixelate",
            Self::Marker => "Highlighter",
            Self::Crop => "Crop",
        }
    }

    /// The same letters as in ShareX.
    pub fn letter(self) -> Option<char> {
        Some(match self {
            Self::Select => 'V',
            Self::Square => 'R',
            Self::Ellipse => 'E',
            Self::Pen => 'F',
            Self::Line => 'L',
            Self::Arrow => 'A',
            Self::Text => 'T',
            Self::Balloon => 'O',
            Self::Step => 'N',
            Self::Magnify => 'M',
            Self::Spot => 'S',
            Self::Eraser => 'W',
            Self::Blur => 'B',
            Self::Pixels => 'P',
            Self::Marker => 'H',
            Self::Crop => 'C',
            _ => return None,
        })
    }

    pub fn has_colour(self) -> bool {
        matches!(self, Self::Square | Self::Ellipse | Self::Pen | Self::Line | Self::Arrow | Self::Text | Self::Balloon | Self::Step | Self::Magnify)
    }

    pub fn has_fill(self) -> bool {
        matches!(self, Self::Square | Self::Ellipse | Self::Text | Self::Balloon)
    }

    /// Made by a press alone, or by words, rather than from one corner to the other.
    pub fn has_corners(self) -> bool {
        matches!(self, Self::Square | Self::Balloon)
    }

    /// The word for `size`.
    pub fn size_is(self) -> &'static str {
        match self {
            Self::Text | Self::Balloon | Self::Step => "Size",
            Self::Magnify => "How much bigger",
            Self::Spot | Self::Blur | Self::Pixels => "Strength",
            _ => "Thickness",
        }
    }

    pub fn has_words(self) -> bool {
        matches!(self, Self::Text | Self::Balloon)
    }
}

/// Red, green, blue and how solid.
pub type Ink = [u8; 4];
pub const NOTHING: Ink = [0; 4];

pub fn ink([r, g, b, a]: Ink) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// What a tool draws with. Every tool keeps its own.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub colour: Ink,
    pub fill: Ink,
    /// How thick a line is, how high letters are, how strong a blur: one number that means the right thing for each tool.
    pub size: f32,
    pub round: f32,
    pub shadow: bool,
}

pub const RED: Ink = [0xF2, 0x3C, 0x3C, 0xFF];

impl Default for Style {
    fn default() -> Self {
        Self { colour: RED, fill: NOTHING, size: 4.0, round: 4.0, shadow: false }
    }
}

impl Style {
    pub fn of(tool: Tool) -> Self {
        let usual = Self::default();
        match tool {
            Tool::Text => Self { size: 24.0, ..usual },
            Tool::Balloon => Self { colour: [255; 4], fill: RED, size: 20.0, round: 10.0, ..usual },
            Tool::Step => Self { size: 18.0, ..usual },
            Tool::Magnify => Self { colour: [255; 4], size: 2.0, ..usual },
            Tool::Spot => Self { size: 60.0, ..usual },
            Tool::Blur => Self { size: 14.0, ..usual },
            Tool::Pixels => Self { size: 12.0, ..usual },
            Tool::Marker => Self { colour: [0xFF, 0xE6, 0x00, 0xFF], shadow: false, ..usual },
            _ => usual,
        }
    }

    /// What the wheel or the bar can choose for it.
    pub fn sizes(tool: Tool) -> &'static [f32] {
        match tool {
            Tool::Text | Tool::Balloon => &[14.0, 18.0, 24.0, 32.0, 44.0, 64.0],
            Tool::Step => &[14.0, 18.0, 24.0, 32.0],
            Tool::Magnify => &[1.5, 2.0, 3.0, 4.0],
            Tool::Spot => &[30.0, 45.0, 60.0, 75.0],
            Tool::Blur => &[6.0, 14.0, 24.0, 40.0],
            Tool::Pixels => &[6.0, 12.0, 20.0, 32.0],
            Tool::Eraser | Tool::Marker | Tool::Select | Tool::Area | Tool::AreaEllipse | Tool::AreaFree | Tool::Crop => &[],
            _ => &[2.0, 4.0, 6.0, 9.0, 14.0],
        }
    }

    pub const CORNERS: [f32; 5] = [0.0, 4.0, 8.0, 16.0, 28.0];
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub tool: Tool,
    pub from: Pos2,
    pub to: Pos2,
    /// Only for the pen.
    pub path: Vec<Pos2>,
    pub words: String,
    pub number: u32,
    pub style: Style,
}

impl Mark {
    pub fn new(tool: Tool, at: Pos2, style: Style) -> Self {
        Self { tool, from: at, to: at, path: if tool == Tool::Pen { vec![at] } else { Vec::new() }, words: String::new(), number: 0, style }
    }

    pub fn rect(&self) -> Rect {
        Rect::from_two_pos(self.from, self.to)
    }

    /// Everything it covers, more or less. `words` is how big its words are.
    pub fn covers(&self, words: Vec2) -> Rect {
        match self.tool {
            Tool::Pen => Rect::from_points(&self.path).expand(self.style.size / 2.0),
            Tool::Text => Rect::from_min_size(self.from, words.max(vec2(self.style.size * 0.5, self.style.size * 1.2))).expand(6.0),
            Tool::Step => Rect::from_center_size(self.from, Vec2::splat(self.style.size * 2.0)),
            _ => self.rect().expand(self.style.size / 2.0),
        }
    }

    /// No dot that's drawn for it is outside of this. It may well be too much.
    pub fn reach(&self) -> Box2 {
        let (letter, more) = match self.tool {
            Tool::Blur | Tool::Pixels | Tool::Marker | Tool::Eraser | Tool::Magnify => (0.0, 4.0),
            _ => (self.style.size * 1.5, self.style.size * 3.0 + 24.0),
        };
        let room = match self.tool {
            Tool::Pen => Rect::from_points(&self.path),
            Tool::Text => {
                let (long, many) = self.words.split('\n').fold((0, 0), |(long, many), line| (line.chars().count().max(long), many + 1));
                Rect::from_min_size(self.from, vec2(long as f32, many as f32) * letter)
            }
            // At worst each letter has a line of its own.
            Tool::Balloon => self.rect().expand2(vec2(0.0, self.words.chars().count() as f32 * letter)),
            _ => self.rect(),
        };
        let room = room.expand(more);
        Box2::between(room.min, room.max)
    }

    pub fn moved(&mut self, by: Vec2) {
        self.from += by;
        self.to += by;
        self.path.iter_mut().for_each(|at| *at += by);
    }

    /// Whether it's worth keeping once the button is let go.
    pub fn counts(&self) -> bool {
        match self.tool {
            Tool::Text => !self.words.trim().is_empty(),
            Tool::Step => true,
            Tool::Pen => self.path.len() > 1,
            Tool::Line | Tool::Arrow => self.from.distance(self.to) > 3.0,
            _ => self.rect().width() > 3.0 && self.rect().height() > 3.0,
        }
    }

    pub fn touches(&self, at: Pos2, words: Vec2) -> bool {
        let near = 6.0 + self.style.size / 2.0;
        match self.tool {
            Tool::Pen => self.path.windows(2).any(|two| from_line(at, two[0], two[1]) < near),
            Tool::Line | Tool::Arrow => from_line(at, self.from, self.to) < near,
            _ => self.covers(words).expand(2.0).contains(at),
        }
    }
}

fn from_line(at: Pos2, a: Pos2, b: Pos2) -> f32 {
    let along = b - a;
    let part = if along.length_sq() > 0.0 { ((at - a).dot(along) / along.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
    at.distance(a + along * part)
}

/// With Shift: as wide as high, or a line in steps of 45 degrees.
pub fn steady(tool: Tool, from: Pos2, to: Pos2) -> Pos2 {
    let way = to - from;
    if matches!(tool, Tool::Line | Tool::Arrow) {
        let step = std::f32::consts::FRAC_PI_4;
        return from + Vec2::angled((way.angle() / step).round() * step) * way.length();
    }
    let long = way.x.abs().max(way.y.abs());
    from + vec2(long.copysign(way.x), long.copysign(way.y))
}

/// Dots of the screen, the right and bottom ones not included.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Box2 { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }

impl Box2 {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self { left, top, right, bottom }
    }

    pub fn wide(self) -> i32 {
        self.right - self.left
    }

    pub fn high(self) -> i32 {
        self.bottom - self.top
    }

    pub fn is_empty(self) -> bool {
        self.wide() <= 0 || self.high() <= 0
    }

    pub fn holds(self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    pub fn meet(self, other: Self) -> Self {
        Self::new(self.left.max(other.left), self.top.max(other.top), self.right.min(other.right), self.bottom.min(other.bottom))
    }

    pub fn moved(self, x: i32, y: i32) -> Self {
        Self::new(self.left + x, self.top + y, self.right + x, self.bottom + y)
    }

    /// What's left of it where `other` isn't, in up to four pieces.
    pub fn without(self, other: Self) -> Vec<Self> {
        let hole = self.meet(other);
        if hole.is_empty() {
            return vec![self];
        }
        [
            Self::new(self.left, self.top, self.right, hole.top),
            Self::new(self.left, hole.bottom, self.right, self.bottom),
            Self::new(self.left, hole.top, hole.left, hole.bottom),
            Self::new(hole.right, hole.top, self.right, hole.bottom),
        ]
        .into_iter()
        .filter(|piece| !piece.is_empty())
        .collect()
    }

    pub fn rect(self) -> Rect {
        Rect::from_min_max(pos2(self.left as f32, self.top as f32), pos2(self.right as f32, self.bottom as f32))
    }

    /// From the dot under one corner to the dot under the other, both included.
    pub fn between(a: Pos2, b: Pos2) -> Self {
        let whole = |at: f32| at.floor() as i32;
        Self::new(whole(a.x.min(b.x)), whole(a.y.min(b.y)), whole(a.x.max(b.x)) + 1, whole(a.y.max(b.y)) + 1)
    }
}

/// What's cut out.
#[derive(Clone, Debug, PartialEq)]
pub enum Cut {
    Square(Box2),
    Ellipse(Box2),
    Free(Vec<Pos2>),
}

impl Cut {
    pub fn around(&self) -> Box2 {
        match self {
            Self::Square(area) | Self::Ellipse(area) => *area,
            Self::Free(path) => {
                let all = Rect::from_points(path);
                Box2::between(all.min, all.max)
            }
        }
    }

    /// Whether the middle of this dot is part of it.
    pub fn holds(&self, x: f32, y: f32) -> bool {
        match self {
            Self::Square(area) => area.rect().contains(pos2(x, y)),
            Self::Ellipse(area) => {
                let far = (pos2(x, y) - area.rect().center()) / (area.rect().size() / 2.0);
                far.length_sq() <= 1.0
            }
            Self::Free(path) => {
                let mut inside = false;
                for (i, a) in path.iter().enumerate() {
                    let b = path[(i + 1) % path.len()];
                    if (a.y > y) != (b.y > y) && x < (b.x - a.x) * (y - a.y) / (b.y - a.y) + a.x {
                        inside = !inside;
                    }
                }
                inside
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_with_a_hole_is_everything_but_the_hole() {
        let all = Box2::new(0, 0, 10, 8);
        for hole in [Box2::new(2, 2, 5, 5), Box2::new(-3, -3, 4, 4), Box2::new(0, 0, 10, 8), Box2::new(20, 20, 30, 30), Box2::new(9, 0, 12, 20)] {
            let left = all.without(hole);
            for x in 0..10 {
                for y in 0..8 {
                    assert_eq!(left.iter().filter(|piece| piece.holds(x, y)).count(), usize::from(!hole.holds(x, y)), "{hole:?} {x} {y}");
                }
            }
        }
    }

    #[test]
    fn shift_makes_squares_and_straight_lines() {
        let from = pos2(10.0, 10.0);
        assert_eq!(steady(Tool::Square, from, pos2(-20.0, 15.0)), pos2(-20.0, 40.0));
        let line = steady(Tool::Arrow, from, pos2(110.0, 14.0));
        assert!((line.y - 10.0).abs() < 0.01);
    }

    #[test]
    fn a_free_area_knows_its_inside() {
        let cut = Cut::Free(vec![pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(0.0, 10.0)]);
        assert!(cut.holds(2.0, 2.0) && !cut.holds(8.0, 8.0));
        assert!(!Cut::Ellipse(Box2::new(0, 0, 10, 10)).holds(0.5, 0.5));
    }

    #[test]
    fn no_two_tools_share_a_letter() {
        let letters: Vec<char> = Tool::DRAWS.iter().chain(&[Tool::Crop]).filter_map(|tool| tool.letter()).collect();
        let different: std::collections::HashSet<_> = letters.iter().collect();
        assert_eq!((letters.len(), different.len()), (Tool::DRAWS.len() + 1, Tool::DRAWS.len() + 1));
    }
}
