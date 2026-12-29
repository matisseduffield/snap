//! A picture somewhere online, with a link to it: the places it can go to, what each wants, and what comes back.
//! Nothing here sends anything. The PC does that, and only when it was asked for.

pub mod custom;
pub mod storage;
pub mod web;

use custom::Custom;
use serde::{Deserialize, Serialize};
use storage::Storage;
use web::{Answer, Ask, chance, form};

/// Who keeps the pictures.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Place { #[default] ImgBb, Catbox, Imgur, Storage, Custom }

const MEGA: usize = 1 << 20;
const DAY: u32 = 86_400;

impl Place {
    pub const USUAL: [Self; 3] = [Self::ImgBb, Self::Catbox, Self::Imgur];
    pub const ALL: [Self; 5] = [Self::ImgBb, Self::Catbox, Self::Imgur, Self::Storage, Self::Custom];

    pub fn name(self) -> &'static str {
        match self {
            Self::ImgBb => "ImgBB",
            Self::Catbox => "Catbox",
            Self::Imgur => "Imgur",
            Self::Storage => "Own storage",
            Self::Custom => "Custom",
        }
    }

    /// How many days a link can last there. Nought is for good. Empty if that isn't Snap's to say.
    pub fn days(self) -> &'static [(u32, &'static str)] {
        match self {
            Self::ImgBb => &[(1, "A day"), (7, "A week"), (30, "A month"), (0, "For good")],
            Self::Catbox => &[(1, "A day"), (3, "3 days"), (0, "For good")],
            _ => &[],
        }
    }

    /// The one of those that comes closest without being longer than what was wanted before.
    pub fn nearest(self, days: u32) -> u32 {
        let all = self.days();
        if all.is_empty() || all.iter().any(|(one, _)| *one == days) {
            return days;
        }
        all.iter().map(|(one, _)| *one).filter(|one| *one > 0 && *one < days).max().unwrap_or(all[0].0)
    }

    /// The biggest file with this ending that it takes, or why it takes none.
    pub fn most(self, ending: &str) -> Result<usize, String> {
        match (self, ending) {
            (Self::ImgBb, "mp4") => Err("ImgBB only takes pictures and GIFs".into()),
            (Self::ImgBb, _) => Ok(32 * MEGA),
            (Self::Catbox, "gif") => Ok(20 * MEGA),
            (Self::Imgur, "png" | "jpg") => Ok(20 * MEGA),
            (Self::Catbox | Self::Imgur, _) => Ok(200 * MEGA),
            _ => Ok(1024 * MEGA),
        }
    }

    /// The two that somebody runs or pays for themselves, where every byte counts and nobody else decides what's let in.
    pub fn takes_webp(self) -> bool {
        matches!(self, Self::Storage | Self::Custom)
    }

    /// Where somebody gets what it wants.
    pub fn page(self) -> Option<&'static str> {
        match self {
            Self::ImgBb => Some("https://api.imgbb.com/"),
            Self::Catbox => Some("https://catbox.moe/user/manage.php"),
            Self::Imgur => Some("https://api.imgur.com/oauth2/addclient"),
            _ => None,
        }
    }
}

/// What each place wants to know. All of it is kept in one file that only this Windows account can read.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Accounts {
    pub imgbb: String,
    /// Catbox works without it, but then nothing can be taken back.
    pub catbox: String,
    pub imgur: String,
    pub storage: Storage,
    pub custom: Custom,
}

impl Accounts {
    /// What's still needed before it can be used.
    pub fn lacks(&self, place: Place) -> Option<String> {
        let odd = |key: &str| key.is_empty() || !key.bytes().all(|c| c.is_ascii_alphanumeric());
        match place {
            Place::ImgBb if odd(self.imgbb.trim()) => Some("Paste your key first".into()),
            Place::Catbox if !self.catbox.trim().is_empty() && odd(self.catbox.trim()) => Some("That isn’t a user hash".into()),
            Place::Imgur if odd(self.imgur.trim()) => Some("Paste your client ID first".into()),
            Place::Storage => match self.storage.lacks() {
                Some(what) => Some(format!("Fill in {what} first")),
                None => web::address(self.storage.address.trim()).err().or_else(|| if self.storage.public.trim().is_empty() { None } else { web::address(self.storage.public.trim()).err() }),
            },
            Place::Custom if self.custom.url.trim().is_empty() => Some("Fill in the address first".into()),
            Place::Custom => self.custom.host().err(),
            _ => None,
        }
    }

    pub fn forget(&mut self, place: Place) {
        self.take(place, Self::default());
    }

    /// Only what's known about one place.
    pub fn take(&mut self, place: Place, from: Self) {
        match place {
            Place::ImgBb => self.imgbb = from.imgbb,
            Place::Catbox => self.catbox = from.catbox,
            Place::Imgur => self.imgur = from.imgur,
            Place::Storage => self.storage = from.storage,
            Place::Custom => self.custom = from.custom,
        }
    }

    /// What to send, and under which name. The file's own name stays here: it can say which app it's from and when it was taken.
    pub fn send(&self, place: Place, file: Vec<u8>, ending: &str, life: Life, now: u64) -> Result<(Ask, String), String> {
        if let Some(what) = self.lacks(place) {
            return Err(what);
        }
        let name = format!("{}.{ending}", chance());
        let word = |name: &str, value: &str| (name.to_owned(), value.to_owned());
        let post = |url: String, mut headers: Vec<(String, String)>, words: &[(String, String)], field: &str, file: &[u8]| {
            let (kind, body) = form(words, field, &name, file);
            headers.push(("Content-Type".into(), kind));
            Ask { method: "POST".into(), url, headers, body }
        };
        let ask = match place {
            Place::ImgBb => {
                let ends = match life {
                    Life::Moment => "&expiration=60".into(),
                    Life::Days(0) => String::new(),
                    Life::Days(days) => format!("&expiration={}", days * DAY),
                };
                post(format!("https://api.imgbb.com/1/upload?key={}{ends}", self.imgbb.trim()), Vec::new(), &[], "image", &file)
            }
            // What doesn't stay goes to its sister.
            Place::Catbox if life != Life::Days(0) && (life != Life::Moment || self.catbox.trim().is_empty()) => {
                let time = match life { Life::Moment => "1h", Life::Days(1) => "24h", Life::Days(_) => "72h" };
                post("https://litterbox.catbox.moe/resources/internals/api.php".into(), Vec::new(), &[word("reqtype", "fileupload"), word("time", time)], "fileToUpload", &file)
            }
            Place::Catbox => {
                let mut words = vec![word("reqtype", "fileupload")];
                if !self.catbox.trim().is_empty() {
                    words.push(word("userhash", self.catbox.trim()));
                }
                post("https://catbox.moe/user/api.php".into(), Vec::new(), &words, "fileToUpload", &file)
            }
            Place::Imgur => {
                let field = if ending == "mp4" { "video" } else { "image" };
                post(format!("https://api.imgur.com/3/{}", if ending == "mp4" { "upload" } else { "image" }), vec![word("Authorization", &format!("Client-ID {}", self.imgur.trim()))], &[word("type", "file")], field, &file)
            }
            Place::Storage => self.storage.put(&self.storage.place(&name), file, now)?,
            Place::Custom => self.custom.ask(file, &name)?,
        };
        Ok((ask, name))
    }

    /// The link in what came back, or why there's none.
    pub fn answer(&self, place: Place, asked: &str, name: &str, answer: &Answer) -> Result<Link, String> {
        let safe = |url: &str| if web::address(url).is_ok_and(|at| at.safe) { Ok(url.to_owned()) } else { Err(no(place, answer)) };
        match place {
            Place::ImgBb | Place::Imgur if !answer.went() => Err(no(place, answer)),
            Place::ImgBb => {
                let data = &answer.json()["data"];
                Ok(Link { url: safe(data["url"].as_str().unwrap_or_default())?, undo: safe(data["delete_url"].as_str().unwrap_or_default()).unwrap_or_default() })
            }
            Place::Imgur => {
                let data = &answer.json()["data"];
                let hash = data["deletehash"].as_str().filter(|hash| !hash.is_empty() && hash.bytes().all(|c| c.is_ascii_alphanumeric()));
                Ok(Link { url: safe(data["link"].as_str().unwrap_or_default())?, undo: hash.map(|hash| format!("imgur:{hash}")).unwrap_or_default() })
            }
            Place::Catbox => {
                let url = if answer.went() { safe(&answer.words())? } else { return Err(no(place, answer)) };
                let own = !self.catbox.trim().is_empty() && url.starts_with("https://files.catbox.moe/");
                let undo = url.rsplit('/').next().filter(|_| own).map(|name| format!("catbox:{name}")).unwrap_or_default();
                Ok(Link { url, undo })
            }
            Place::Storage if (200..300).contains(&answer.status) => {
                let place = self.storage.place(name);
                Ok(Link { url: self.storage.link(&place), undo: format!("storage:{place}") })
            }
            Place::Storage => Err(storage::why(answer)),
            Place::Custom => self.custom.answer(asked, name, answer).map(|(url, undo)| Link { url, undo }),
        }
    }

    /// How a picture is taken away again.
    pub fn undo(&self, link: &Link, now: u64) -> Result<Undo, String> {
        let undo = &link.undo;
        let gone = "That place isn’t set up any more, so Snap can’t take it back";
        match undo.split_once(':') {
            Some(("https" | "http", _)) => Ok(Undo::Page(undo.clone())),
            Some(("imgur", hash)) if self.lacks(Place::Imgur).is_none() => {
                Ok(Undo::Ask(Ask { method: "DELETE".into(), url: format!("https://api.imgur.com/3/image/{hash}"), headers: vec![("Authorization".into(), format!("Client-ID {}", self.imgur.trim()))], body: Vec::new() }))
            }
            Some(("catbox", name)) if !self.catbox.trim().is_empty() => {
                let body = format!("reqtype=deletefiles&userhash={}&files={}", web::escape(self.catbox.trim(), ""), web::escape(name, "")).into_bytes();
                Ok(Undo::Ask(Ask { method: "POST".into(), url: "https://catbox.moe/user/api.php".into(), headers: vec![("Content-Type".into(), "application/x-www-form-urlencoded".into())], body }))
            }
            // Another storage would say it's gone although it never had it.
            Some(("storage", place)) if self.lacks(Place::Storage).is_none() && self.storage.link(place) == link.url => self.storage.delete(place, now).map(Undo::Ask),
            _ => Err(gone.into()),
        }
    }
}

/// How long something is to stay.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Life {
    /// Only to see if it works.
    Moment,
    Days(u32),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Link {
    pub url: String,
    /// The page where it can be taken away again, or what Snap has to know to do that itself. Empty if nobody can.
    pub undo: String,
}

#[derive(Debug, PartialEq)]
pub enum Undo { Page(String), Ask(Ask) }

/// Whether it's gone now.
pub fn is_gone(answer: &Answer) -> bool {
    (200..300).contains(&answer.status) || answer.status == 404
}

/// Why one of the ready-made places said no.
fn no(place: Place, answer: &Answer) -> String {
    let name = place.name();
    let all = answer.json();
    let said = [&all["error"]["message"], &all["data"]["error"], &all["data"]["error"]["message"]].into_iter().find_map(|value| value.as_str()).unwrap_or_default().to_lowercase();
    match answer.status {
        _ if said.contains("key") || said.contains("client") || said.contains("auth") => format!("{name} doesn’t know that key"),
        401 | 403 => format!("{name} doesn’t know that key"),
        413 => format!("Too big for {name}"),
        429 => format!("{name} takes nothing right now. Try again later, or choose another place"),
        500.. => format!("{name} isn’t working right now"),
        200 => format!("{name} took it, but gave no link"),
        status => format!("{name} didn’t take it ({status})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accounts() -> Accounts {
        Accounts { imgbb: " made0up0key\n".into(), imgur: "made0up".into(), ..Default::default() }
    }

    fn said(status: u32, body: &str) -> Answer {
        Answer { status, body: body.into(), ..Default::default() }
    }

    #[test]
    fn each_place_gets_the_file_the_way_it_wants_it() {
        let mut all = accounts();
        let sent = |all: &Accounts, place, ending: &str, life| all.send(place, b"dots".to_vec(), ending, life, 0).unwrap().0;
        assert_eq!(sent(&all, Place::ImgBb, "png", Life::Days(7)).url, "https://api.imgbb.com/1/upload?key=made0up0key&expiration=604800");
        assert_eq!(sent(&all, Place::ImgBb, "png", Life::Days(0)).url, "https://api.imgbb.com/1/upload?key=made0up0key");
        let imgur = sent(&all, Place::Imgur, "mp4", Life::Days(0));
        assert_eq!((imgur.url.as_str(), imgur.headers[0].1.as_str()), ("https://api.imgur.com/3/upload", "Client-ID made0up"));
        let body = |ask: Ask| String::from_utf8(ask.body).unwrap();
        let short = sent(&all, Place::Catbox, "png", Life::Days(3));
        assert!(short.url.contains("litterbox") && body(short).contains("72h"));
        assert!(!body(sent(&all, Place::Catbox, "png", Life::Days(0))).contains("userhash"));
        all.catbox = "made0up0hash".into();
        assert!(body(sent(&all, Place::Catbox, "png", Life::Moment)).contains("made0up0hash"));
    }

    #[test]
    fn nothing_can_be_sent_before_a_place_knows_enough() {
        let none = Accounts::default();
        assert_eq!(Place::ALL.map(|place| none.lacks(place).is_none()), [false, true, false, false, false]);
        for place in [Place::ImgBb, Place::Imgur, Place::Storage, Place::Custom] {
            assert!(none.send(place, Vec::new(), "png", Life::Days(0), 0).is_err());
        }
        let odd = Accounts { imgbb: "key&expiration=1".into(), imgur: "a\r\nb".into(), ..Default::default() };
        assert!(odd.lacks(Place::ImgBb).is_some() && odd.lacks(Place::Imgur).is_some());
        let mut all = accounts();
        all.forget(Place::ImgBb);
        assert!(all.lacks(Place::ImgBb).is_some() && all.lacks(Place::Imgur).is_none());
    }

    #[test]
    fn a_link_comes_with_the_way_to_take_it_back() {
        let mut all = accounts();
        let link = all.answer(Place::ImgBb, "", "", &said(200, r#"{"data": {"url": "https://i.example/a.png", "delete_url": "https://example/a/b"}}"#)).unwrap();
        assert_eq!((link.url.as_str(), all.undo(&link, 0)), ("https://i.example/a.png", Ok(Undo::Page("https://example/a/b".into()))));
        let link = all.answer(Place::Imgur, "", "", &said(200, r#"{"data": {"link": "https://i.example/a.png", "deletehash": "x9"}}"#)).unwrap();
        let Ok(Undo::Ask(ask)) = all.undo(&link, 0) else { panic!("Snap does that itself") };
        assert_eq!((ask.method.as_str(), ask.url.as_str()), ("DELETE", "https://api.imgur.com/3/image/x9"));
        let file = said(200, "https://files.catbox.moe/ab12.png");
        assert_eq!(all.answer(Place::Catbox, "", "", &file).unwrap().undo, "");
        all.catbox = "made0up".into();
        let link = all.answer(Place::Catbox, "", "", &file).unwrap();
        let Ok(Undo::Ask(ask)) = all.undo(&link, 0) else { panic!("Snap does that itself") };
        assert_eq!(ask.body, b"reqtype=deletefiles&userhash=made0up&files=ab12.png");
        all.catbox.clear();
        assert!(all.undo(&link, 0).is_err() && ["odd", ""].iter().all(|undo| all.undo(&Link { undo: (*undo).into(), ..Default::default() }, 0).is_err()));
    }

    #[test]
    fn another_storage_is_not_asked_to_delete_what_it_never_had() {
        let mut all = accounts();
        all.storage = Storage { address: "https://one.example".into(), bucket: "shots".into(), key: "k".into(), secret: "s".into(), public: "https://pics.example".into(), ..Default::default() };
        let link = all.answer(Place::Storage, "", "a.png", &said(200, "")).unwrap();
        assert!(matches!(all.undo(&link, 0), Ok(Undo::Ask(_))));
        all.storage.public = "https://other.example".into();
        assert!(all.undo(&link, 0).is_err());
    }

    #[test]
    fn only_a_safe_address_is_taken_for_a_link() {
        for odd in ["file:///c:/a.exe", "http://example/a", "https://example/a b", "calc.exe", ""] {
            assert!(accounts().answer(Place::ImgBb, "", "", &said(200, &format!(r#"{{"data": {{"url": "{odd}"}}}}"#))).is_err(), "{odd}");
            assert!(accounts().answer(Place::Catbox, "", "", &said(200, odd)).is_err(), "{odd}");
        }
    }

    #[test]
    fn a_no_is_said_in_plain_words() {
        let no = |status, body: &str| accounts().answer(Place::ImgBb, "", "", &said(status, body)).unwrap_err();
        assert!(no(400, r#"{"error": {"message": "Invalid API v1 key."}}"#).contains("key") && no(503, "<html>").contains("right now") && no(429, "").contains("later"));
        assert!(Place::ImgBb.most("mp4").is_err() && Place::Catbox.most("mp4").is_ok());
    }

    #[test]
    fn another_place_never_keeps_a_picture_longer_than_was_wanted() {
        assert_eq!([30, 7, 3, 1, 0].map(|days| Place::Catbox.nearest(days)), [3, 3, 3, 1, 0]);
        assert_eq!([3, 0].map(|days| Place::ImgBb.nearest(days)), [1, 0]);
        assert_eq!(Place::Imgur.nearest(30), 30);
    }
}
