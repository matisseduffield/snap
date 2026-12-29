//! The page for links: which place keeps the pictures, and what it wants to know.

use super::*;
use snap::share::{Accounts, Place};

const HEAD: f32 = 68.0;
const LINE: f32 = 59.0;
const FOOT: f32 = 54.0;

fn look(place: Place) -> (Place, Icon, Color32, &'static str) {
    let (icon, colour) = match place {
        Place::ImgBb => (Icon::Photo, SKY),
        Place::Catbox => (Icon::Cat, ORANGE),
        Place::Imgur => (Icon::Photos, LEAF),
        Place::Storage => (Icon::Layers, TEAL),
        Place::Custom => (Icon::Link, VIOLET),
    };
    (place, icon, colour, place.name())
}

/// What somebody should know before choosing it.
fn about(place: Place) -> &'static str {
    match place {
        Place::ImgBb => "Free, with an account. Pictures and GIFs up to 32 MB",
        Place::Catbox => "Free, no account needed. Videos too, up to 200 MB",
        Place::Imgur => "Free, with an account. Has refused some other apps lately",
        Place::Storage => "Cloudflare R2, Backblaze, MinIO and others like Amazon S3",
        Place::Custom => "Any address that takes files, or an upload file from ShareX",
    }
}

/// A field: what it's called, an example, what's in it, whether it's hidden, and how many halves of a line it takes.
type Field<'a> = (&'static str, &'static str, &'a mut String, bool, u32);

fn fields<'a>(place: Place, all: &'a mut Accounts, pass: &'a mut String) -> Vec<Field<'a>> {
    match place {
        Place::ImgBb => vec![("Your API key", "Paste it here", &mut all.imgbb, true, 2)],
        Place::Catbox => vec![("Your user hash, if you have an account", "Leave it empty to stay anonymous", &mut all.catbox, true, 2)],
        Place::Imgur => vec![("Your client ID", "Paste it here", &mut all.imgur, true, 2)],
        Place::Storage => {
            let one = &mut all.storage;
            vec![
                ("Address", "https://…r2.cloudflarestorage.com", &mut one.address, false, 1), ("Bucket", "shots", &mut one.bucket, false, 1),
                ("Access key ID", "", &mut one.key, false, 1), ("Secret access key", "", &mut one.secret, true, 1),
                ("Address for the links", "https://pics.example.com", &mut one.public, false, 2),
                ("Folder", "None", &mut one.folder, false, 1), ("Region", "auto", &mut one.region, false, 1),
            ]
        }
        Place::Custom => {
            let one = &mut all.custom;
            vec![
                ("Address", "https://example.com/upload", &mut one.url, false, 2),
                ("What it calls the file", "file", &mut one.field, false, 1), ("Password or key, if it wants one", "", pass, true, 1),
                ("Where the link is in the answer", "Leave it empty if the answer is the link", &mut one.link, false, 2),
            ]
        }
    }
}

impl App {
    pub(super) fn link_page(&mut self, stack: &mut Stack) {
        if stack.found.is_some() {
            stack.rows("", |rows| {
                if rows.button(Icon::Link, TEAL, "Where links are made", "Show") {
                    self.panel = Some(window::Panel::at(Section::Link));
                    motion::jump(rows.ui.ctx(), rolled(), 0.0);
                }
            });
        } else {
            self.lay_desk();
            self.choose_place(stack);
        }
        if let Some(place) = self.prefs.link_to {
            stack.rows("Links", |rows| {
                let mut on = self.prefs.does(Task::Link);
                if rows.switch(Icon::Zap, ORANGE, "Make a link for each shot", &mut on) {
                    self.prefs.flip(Task::Link);
                }
                rows.off = !on;
                rows.switch(Icon::Copy, VIOLET, "Copy the link, not the picture", &mut self.prefs.link_first);
                rows.off = false;
                if place.takes_webp() {
                    rows.switch(Icon::Layers, TEAL, "Smaller files for links", &mut self.prefs.link_small);
                }
                if !place.days().is_empty() {
                    rows.choose(Icon::Calendar, BLUE, "Links last", place.days(), &mut self.prefs.link_days);
                }
            });
        }
        if stack.found.is_none() {
            stack.rows("", |rows| {
                if rows.switch(Icon::Sliders, GREY, "Advanced options", &mut self.prefs.advanced)
                    && let Some(panel) = &mut self.panel
                {
                    // Up to the places that just came.
                    panel.scroll = 0.0;
                }
            });
        }
    }

    fn choose_place(&mut self, stack: &mut Stack) {
        let used = self.prefs.link_to;
        let Some(place) = self.desk().map(|desk| desk.place) else { return };
        let rare = |place: &Place| !Place::USUAL.contains(place);
        let chosen = if self.prefs.advanced || rare(&place) || used.as_ref().is_some_and(rare) {
            tiles_with(stack, "", Place::ALL.map(look), Some(place), used)
        } else {
            tiles_with(stack, "", Place::USUAL.map(look), Some(place), used)
        };
        if let (Some(chosen), Some(desk)) = (chosen, self.desk()) {
            desk.place = chosen;
            stack.ui.ctx().memory_mut(|m| m.stop_text_input());
        }
        self.one_place(stack);
        let dropped = stack.ui.ctx().input(|i| i.raw.dropped_files.iter().next().map(|file| file.path().to_owned()));
        if dropped.is_some() {
            self.open_place(dropped);
        }
    }

    /// The card of the place that's looked at: what it is, its fields, and what can be done with it.
    fn one_place(&mut self, stack: &mut Stack) {
        let used = self.prefs.link_to;
        let Some(desk) = self.desk() else { return };
        let place = desk.place;
        let mut pass = desk.now.custom.pass().to_owned();
        let had = pass.clone();
        let all = fields(place, &mut desk.now, &mut pass);
        let lines = all.iter().map(|field| field.4).sum::<u32>().div_ceil(2);
        let rect = stack.place(HEAD + lines as f32 * LINE + FOOT);
        let ui = stack.ui;
        let painter = ui.painter();
        card(painter, rect);
        let (_, icon, colour, name) = look(place);
        badge(painter, rect.min + vec2(37.0, 36.0), icon, colour, 42.0);

        // The fields, one after the other in halves of a line.
        let (left, wide) = (rect.left() + 16.0, rect.width() - 32.0);
        let (mut at, mut typing) = (0, false);
        for (n, (label, example, value, hidden, halves)) in all.into_iter().enumerate() {
            let half = (wide - 12.0) / 2.0;
            let spot = Rect::from_min_size(pos2(left + (at % 2) as f32 * (half + 12.0), rect.top() + HEAD + (at / 2) as f32 * LINE), vec2(if halves == 2 { wide } else { half }, LINE - 9.0));
            at += halves;
            typing |= field(ui, spot, Id::unique(("place", place, n)), label, example, value, hidden);
        }
        if pass != had {
            desk.now.custom.set_pass(&pass);
        }
        let (changed, stored, testing) = (desk.now != desk.kept, Accounts { ..desk.kept.clone() }, desk.testing);
        let known = {
            let mut without = stored.clone();
            without.forget(place);
            without != stored
        };
        // Where it goes is said before it's used, also what comes along from a file.
        let mut words = about(place).to_owned();
        let mut title = name.to_owned();
        if place == Place::Custom
            && let Ok(host) = desk.now.custom.host()
        {
            title = format!("Goes to {host}");
            let more: Vec<&str> = [&desk.now.custom.words, &desk.now.custom.params, &desk.now.custom.headers].into_iter().flatten().map(|(name, _)| name.as_str()).filter(|name| !name.eq_ignore_ascii_case("authorization")).collect();
            if !more.is_empty() {
                words = format!("Also sends {}", more.join(", "));
            }
        }
        let alone = place == Place::Catbox && desk.now.catbox.trim().is_empty();
        if let Some(panel) = &mut self.panel {
            panel.typing |= typing;
        }

        let mut end = rect.right_top() + vec2(-16.0, 36.0);
        let small = match place {
            Place::Custom => Some("Open a file"),
            Place::Storage => None,
            _ => Some(if place == Place::Catbox { "My account" } else { "Get a key" }),
        };
        if let Some(does) = small {
            let size = button_width(ui, does, true);
            end.x -= size + 12.0;
            if button(ui, Rect::from_min_size(pos2(end.x + 12.0, end.y - 16.0), vec2(size, 32.0)), Id::unique("place page"), does, Some(if place == Place::Custom { Icon::File } else { Icon::Open }), Kind::Quiet, true) {
                match place.page() {
                    Some(page) => self.machine.browse(page),
                    None => self.open_place(None),
                }
            }
        }
        let start = rect.min + vec2(72.0, 26.0);
        write(painter, start, &title, bold(14.5), end.x - start.x, TEXT);
        write(painter, start + vec2(0.0, 21.0), &words, medium(12.5), end.x - start.x, QUIET);

        // What to do with it, and what everyone should know.
        let line = rect.bottom() - 28.0;
        let mut end = rect.right() - 16.0;
        let mut does = |words: &str, kind: Kind, can: bool| {
            let size = button_width(ui, words, false);
            end -= size;
            let pressed = button(ui, Rect::from_min_size(pos2(end, line - 16.0), vec2(size, 32.0)), Id::unique(("place does", words)), words, None, kind, can);
            end -= 8.0;
            pressed
        };
        let now = used == Some(place);
        if (!now || changed) && does(if now { "Save" } else { "Use this" }, Kind::Main, true) {
            self.use_place();
        }
        if does(if testing { "Testing" } else { "Test" }, Kind::Quiet, !testing) {
            self.test_place();
        }
        if now && does("Stop", Kind::Quiet, true) {
            self.stop_links();
        } else if !now && known && does("Forget", Kind::Quiet, true) {
            self.forget_place();
        }
        let room = end - left;
        let first = "Anyone with the link can see it";
        if alone {
            write(painter, pos2(left + 2.0, line - 9.0), first, medium(12.5), room, AMBER);
            write(painter, pos2(left + 2.0, line + 9.0), "Without an account you can’t take it back", medium(12.5), room, AMBER);
        } else {
            write(painter, pos2(left + 2.0, line), first, medium(12.5), room, AMBER);
        }
    }
}
