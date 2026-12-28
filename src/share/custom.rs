//! Any other place: an address that somebody typed in, or one from an upload file as ShareX users share them (`.sxcu`).
//! Such a file is only read for where a picture goes and where its link is in the answer. Nothing in it is ever run.
//! Written from the description at getsharex.com/docs/custom-uploader.

use super::web::{Answer, Ask, address, escape, form, kind_of, whole};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

type Pairs = Vec<(String, String)>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Custom {
    pub name: String,
    pub method: String,
    pub url: String,
    pub params: Pairs,
    pub headers: Pairs,
    /// The file is all that's sent, rather than a form with it.
    pub plain: bool,
    pub words: Pairs,
    /// What the form calls the file.
    pub field: String,
    /// Where the link is in the answer. Empty if the answer is the link.
    pub link: String,
    pub undo: String,
    pub wrong: String,
}

impl Default for Custom {
    fn default() -> Self {
        let none = String::new;
        Self { name: none(), method: "POST".into(), url: none(), params: Vec::new(), headers: Vec::new(), plain: false, words: Vec::new(), field: "file".into(), link: none(), undo: none(), wrong: none() }
    }
}

/// What the words between braces can mean.
struct Known<'a> {
    file: &'a str,
    /// Once there's an answer, and where that came from.
    answer: Option<(&'a Answer, &'a str)>,
}

const CAN: [&str; 8] = ["json", "response", "responseurl", "header", "filename", "random", "base64", "input"];
/// ShareX can do these too.
const CANNOT: [&str; 7] = ["regex", "xml", "select", "prompt", "inputbox", "outputbox", "clipboard"];

/// Something a file asks for that Snap can't do.
fn asks_too_much(words: &str) -> Option<&'static str> {
    let low = words.to_lowercase();
    CANNOT.into_iter().find(|name| [('{', '}'), ('$', '$')].iter().any(|(open, shut)| low.contains(&format!("{open}{name}:")) || low.contains(&format!("{open}{name}{shut}"))))
}

/// The value at a path such as `data.files[0].url`.
fn dig<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    let path = path.trim().trim_start_matches('$').replace("['", ".").replace("']", "").replace('[', ".").replace(']', "");
    path.split('.').filter(|part| !part.is_empty()).try_fold(value, |value, part| match value {
        Value::Array(all) => all.get(part.parse::<usize>().ok()?),
        _ => value.get(part),
    })
}

fn plain(value: &Value) -> Option<String> {
    match value {
        Value::String(words) => Some(words.clone()),
        Value::Number(_) | Value::Bool(_) => Some(value.to_string()),
        _ => None,
    }
}

impl Known<'_> {
    fn call(&self, name: &str, with: &[String]) -> Result<String, String> {
        let first = with.first().map_or("", String::as_str);
        let answer = || self.answer.ok_or("There’s no answer to look in yet");
        Ok(match name {
            "filename" => self.file.to_owned(),
            "input" => String::new(),
            "random" if !with.is_empty() => with[usize::from_str_radix(&super::web::chance()[..8], 16).unwrap_or_default() % with.len()].clone(),
            "base64" => base64(first.as_bytes()),
            "response" => answer()?.0.words(),
            "responseurl" => answer().map(|(answer, asked)| answer.header("location").map_or(asked.to_owned(), |to| whole(asked, to)))?,
            "header" => answer()?.0.header(first).unwrap_or_default().to_owned(),
            "json" => {
                let (all, path) = if let [text, path, ..] = with { (serde_json::from_str(text).unwrap_or_default(), path.as_str()) } else { (answer()?.0.json(), first) };
                dig(&all, path).and_then(plain).unwrap_or_default()
            }
            _ => String::new(),
        })
    }

    /// Fills in what's between braces, or between dollar signs as older files have it.
    fn fill(&self, words: &str) -> Result<String, String> {
        let all: Vec<char> = words.chars().collect();
        let mut at = 0;
        self.read(&all, &mut at, &[], 0)
    }

    /// Up to one of `ends`, which is left there.
    fn read(&self, all: &[char], at: &mut usize, ends: &[char], deep: u32) -> Result<String, String> {
        let mut out = String::new();
        while let Some(&c) = all.get(*at) {
            if ends.contains(&c) {
                break;
            }
            *at += 1;
            match c {
                '\\' if all.get(*at).is_some_and(|next| "{}|\\$".contains(*next)) => {
                    out.push(all[*at]);
                    *at += 1;
                }
                '{' | '$' if deep < 8 => {
                    let start = *at;
                    if let Some(words) = self.one(all, at, if c == '{' { '}' } else { '$' }, deep)? {
                        out.push_str(&words);
                    } else {
                        // Only a sign like any other.
                        *at = start;
                        out.push(c);
                    }
                }
                _ => out.push(c),
            }
        }
        Ok(out)
    }

    fn one(&self, all: &[char], at: &mut usize, shut: char, deep: u32) -> Result<Option<String>, String> {
        let name: String = all[*at..].iter().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>();
        *at += name.len();
        let name = name.to_lowercase();
        if !CAN.contains(&name.as_str()) {
            return Ok(None);
        }
        let mut with = Vec::new();
        while let Some(&c) = all.get(*at) {
            *at += 1;
            if c == shut {
                return self.call(&name, &with).map(Some);
            }
            if c != if with.is_empty() { ':' } else { '|' } {
                return Ok(None);
            }
            // A path may have a dollar sign or a dot in it, but not what ends it.
            with.push(self.read(all, at, &['|', shut], deep + 1)?);
        }
        Ok(None)
    }
}

fn base64(bytes: &[u8]) -> String {
    const ALL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for three in bytes.chunks(3) {
        let whole = three.iter().fold(0_u32, |all, byte| all << 8 | u32::from(*byte)) << (8 * (3 - three.len()));
        for at in 0..4 {
            out.push(if at <= three.len() { ALL[(whole >> (18 - 6 * at) & 63) as usize].into() } else { '=' });
        }
    }
    out
}

impl Custom {
    /// What an upload file says, or why it can't be used.
    pub fn from_file(bytes: &[u8]) -> Result<Self, String> {
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
        let Ok(Value::Object(all)) = serde_json::from_slice(bytes) else { return Err("That isn’t an upload file".into()) };
        let words = |name: &str| all.get(name).and_then(Value::as_str).unwrap_or_default().trim().to_owned();
        let pairs = |name: &str| all.get(name).and_then(Value::as_object).map(|all: &Map<_, _>| all.iter().filter_map(|(name, value)| Some((name.clone(), plain(value)?))).collect()).unwrap_or_default();
        let to = words("DestinationType").to_lowercase();
        if !to.is_empty() && to != "none" && !to.contains("image") && !to.contains("file") {
            return Err("That one is for words or addresses, not for pictures".into());
        }
        let body = words("Body").to_lowercase();
        let plain = match body.as_str() {
            "binary" => true,
            "" | "multipartformdata" => false,
            _ => return Err("That one doesn’t send a file".into()),
        };
        // Older files call it the type.
        let method = [words("RequestMethod"), words("RequestType"), "POST".into()].into_iter().find(|method| !method.is_empty()).unwrap_or_default().to_uppercase();
        if !["POST", "PUT", "PATCH"].contains(&method.as_str()) {
            return Err("That one doesn’t send a file".into());
        }
        let field = Some(words("FileFormName")).filter(|field| !field.is_empty()).unwrap_or_else(|| "file".into());
        let made = Self { name: words("Name"), method, url: words("RequestURL"), params: pairs("Parameters"), headers: pairs("Headers"), plain, words: pairs("Arguments"), field, link: words("URL"), undo: words("DeletionURL"), wrong: words("ErrorMessage") };
        let every = [&made.url, &made.link].into_iter().chain([&made.params, &made.headers, &made.words].into_iter().flatten().map(|(_, value)| value));
        if let Some(name) = every.into_iter().find_map(|words| asks_too_much(words)) {
            return Err(format!("That one uses “{name}”, which Snap can’t do"));
        }
        made.host()?;
        Ok(Self {
            // They're nice to have, so without them it's still good.
            undo: Some(made.undo.clone()).filter(|words| asks_too_much(words).is_none()).unwrap_or_default(),
            wrong: Some(made.wrong.clone()).filter(|words| asks_too_much(words).is_none()).unwrap_or_default(),
            ..made
        })
    }

    /// Who gets the pictures.
    pub fn host(&self) -> Result<String, String> {
        let known = Known { file: "snap.png", answer: None };
        address(&known.fill(self.url.trim())?).map(|at| at.host)
    }

    /// What proves who somebody is, if it's sent the usual way.
    pub fn pass(&self) -> &str {
        self.headers.iter().find(|(name, _)| name.eq_ignore_ascii_case("authorization")).map_or("", |(_, value)| value)
    }

    pub fn set_pass(&mut self, pass: &str) {
        self.headers.retain(|(name, _)| !name.eq_ignore_ascii_case("authorization"));
        if !pass.trim().is_empty() {
            self.headers.push(("Authorization".into(), pass.into()));
        }
    }

    pub fn ask(&self, file: Vec<u8>, name: &str) -> Result<Ask, String> {
        let known = Known { file: name, answer: None };
        let fill = |pairs: &Pairs| pairs.iter().map(|(name, value)| Ok((name.clone(), known.fill(value)?))).collect::<Result<Pairs, String>>();
        let mut url = known.fill(self.url.trim())?;
        for (name, value) in fill(&self.params)? {
            url.push(if url.contains('?') { '&' } else { '?' });
            url.push_str(&format!("{}={}", escape(&name, ""), escape(&value, "")));
        }
        address(&url)?;
        let mut headers = Vec::new();
        for (name, value) in fill(&self.headers)? {
            let fits = !name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c)) && !value.contains(['\r', '\n', '\0']);
            if !fits {
                return Err("One of its headers makes no sense".into());
            }
            // Those follow from what's sent.
            if !["host", "content-length", "content-type", "transfer-encoding", "connection"].contains(&name.to_lowercase().as_str()) {
                headers.push((name, value.trim().to_owned()));
            }
        }
        let (kind, body) = if self.plain { (kind_of(name.rsplit('.').next().unwrap_or_default()).to_owned(), file) } else { form(&fill(&self.words)?, &self.field, name, &file) };
        headers.push(("Content-Type".into(), kind));
        Ok(Ask { method: self.method.clone(), url, headers, body })
    }

    /// The link and the page that takes it away again, which may be empty.
    pub fn answer(&self, asked: &str, name: &str, answer: &Answer) -> Result<(String, String), String> {
        let known = Known { file: name, answer: Some((answer, asked)) };
        if !answer.went() {
            let said = known.fill(&self.wrong).unwrap_or_default();
            // It's somebody else's words, so not too many of them.
            let said: String = said.chars().map(|c| if c.is_control() { ' ' } else { c }).take(80).collect();
            return Err(match answer.status {
                _ if !said.trim().is_empty() => format!("It said: {}", said.trim()),
                401 | 403 => "It didn’t accept your key".into(),
                404 => "There’s nothing at that address".into(),
                413 => "Too big for that place".into(),
                status => format!("It didn’t take it ({status})"),
            });
        }
        let link = if self.link.trim().is_empty() { answer.words() } else { known.fill(self.link.trim())?.trim().to_owned() };
        let is_link = |url: &str| url.len() < 2000 && (url.starts_with("https://") || url.starts_with("http://")) && url.bytes().all(|c| c.is_ascii_graphic());
        if !is_link(&link) {
            return Err("It was sent, but there’s no link in the answer".into());
        }
        let undo = known.fill(self.undo.trim()).unwrap_or_default().trim().to_owned();
        Ok((link, if address(&undo).is_ok() { undo } else { String::new() }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(body: &str) -> Answer {
        Answer { status: 200, body: body.into(), headers: vec![("X-Id".into(), "a7".into())] }
    }

    #[test]
    fn what_is_between_braces_is_filled_in() {
        let answer = said(r#"{"data": {"url": "https://a.example/1.png", "n": 5}, "files": [{"id": "x"}, {"id": "y"}]}"#);
        let known = Known { file: "snap.png", answer: Some((&answer, "https://up.example/")) };
        for (words, want) in [
            ("{json:data.url}", "https://a.example/1.png"),
            ("$json:data.url$", "https://a.example/1.png"),
            ("https://b.example/{json:files[1].id}/{json:data.n}?f={filename}", "https://b.example/y/5?f=snap.png"),
            ("{json:$.files[0]['id']}{header:x-id}", "xa7"),
            ("{responseurl}", "https://up.example/"),
            ("{json:\\{\"a\": \"b\"\\}|a}", "b"),
            ("Basic {base64:me:{filename}}", "Basic bWU6c25hcC5wbmc="),
            ("\\{json\\} {odd} 5$ {json:data", "{json} {odd} 5$ {json:data"),
            ("{random:a}{json:not.there}", "a"),
        ] {
            assert_eq!(known.fill(words).unwrap(), want, "{words}");
        }
        assert_eq!([&b""[..], b"a", b"ab", b"abc"].map(base64), ["", "YQ==", "YWI=", "YWJj"]);
    }

    #[test]
    fn a_link_that_says_only_where_on_the_same_place_is_made_whole() {
        let custom = Custom { url: "https://up.example:8443/api/new".into(), link: "{responseurl}".into(), ..Default::default() };
        let of = |asked: &str, to: &str| custom.answer(asked, "a.png", &Answer { status: 303, headers: vec![("Location".into(), to.into())], ..Default::default() }).unwrap().0;
        for (to, want) in [
            ("/abc.png", "https://up.example:8443/abc.png"),
            ("//pics.example/abc.png", "https://pics.example/abc.png"),
            ("abc.png?a=1", "https://up.example:8443/api/abc.png?a=1"),
            ("?id=7", "https://up.example:8443/api/new?id=7"),
            ("/see?of=https://b.example/", "https://up.example:8443/see?of=https://b.example/"),
            ("https://pics.example/abc.png", "https://pics.example/abc.png"),
        ] {
            assert_eq!(of("https://up.example:8443/api/new?to=/a/b", to), want, "{to}");
        }
        assert_eq!(of("https://up.example", "abc.png"), "https://up.example/abc.png");
        assert_eq!(of("https://up.example?a=1", "/abc.png"), "https://up.example/abc.png");
        assert!(custom.answer("https://up.example/", "a.png", &Answer { status: 303, headers: vec![("Location".into(), "file:///c:/a.exe".into())], ..Default::default() }).is_err());
    }

    const NEW: &str = r#"{"Version": "17.0.0", "Name": "Made up", "DestinationType": "ImageUploader, FileUploader", "RequestMethod": "POST", "RequestURL": "https://up.example/api",
        "Parameters": {"album": "my shots"}, "Headers": {"Authorization": "made up pass", "Content-Type": "odd"}, "Body": "MultipartFormData", "Arguments": {"keep": 7, "name": "{filename}"},
        "FileFormName": "image", "URL": "{json:data.link}", "DeletionURL": "https://up.example/gone/{json:data.gone}", "ErrorMessage": "{json:why}"}"#;

    #[test]
    fn a_file_from_sharex_says_where_a_picture_goes() {
        let custom = Custom::from_file(NEW.as_bytes()).unwrap();
        assert_eq!((custom.host().unwrap().as_str(), custom.name.as_str(), custom.pass()), ("up.example", "Made up", "made up pass"));
        let ask = custom.ask(b"dots".to_vec(), "a.png").unwrap();
        assert_eq!((ask.method.as_str(), ask.url.as_str()), ("POST", "https://up.example/api?album=my%20shots"));
        assert_eq!(ask.headers.len(), 2);
        let body = String::from_utf8(ask.body).unwrap();
        assert!(body.contains("name=\"keep\"\r\n\r\n7\r\n") && body.contains("name=\"name\"\r\n\r\na.png\r\n") && body.contains("name=\"image\"; filename=\"a.png\""));
        assert_eq!(custom.answer("", "a.png", &said(r#"{"data": {"link": "https://a.example/1.png", "gone": 9}}"#)).unwrap(), ("https://a.example/1.png".into(), "https://up.example/gone/9".into()));
        let no = custom.answer("", "a.png", &Answer { status: 400, body: br#"{"why": "Too\nmany"}"#.to_vec(), ..Default::default() });
        assert_eq!(no.unwrap_err(), "It said: Too many");
        assert!(custom.answer("", "a.png", &said("{}")).is_err());
    }

    #[test]
    fn an_older_file_and_one_that_only_sends_the_file_work_too() {
        let old = Custom::from_file(br#"{"Name": "Old", "RequestType": "POST", "RequestURL": "https://up.example/api/upload", "FileFormName": "file", "Arguments": {"apikey": "made up"}, "ResponseType": "Text", "URL": "$json:url$"}"#).unwrap();
        assert_eq!(old.answer("", "a.png", &said(r#"{"url": "https://a.example/1.png"}"#)).unwrap().0, "https://a.example/1.png");
        let plain = Custom::from_file("\u{FEFF}{\"RequestMethod\": \"put\", \"RequestURL\": \"https://up.example/{filename}\", \"Body\": \"Binary\"}".as_bytes()).unwrap();
        let ask = plain.ask(b"dots".to_vec(), "a.gif").unwrap();
        assert_eq!((ask.method.as_str(), ask.url.as_str(), ask.body.as_slice()), ("PUT", "https://up.example/a.gif", &b"dots"[..]));
        assert_eq!(ask.headers, [("Content-Type".to_owned(), "image/gif".to_owned())]);
        assert_eq!(plain.answer("", "a.gif", &said(" https://a.example/1.gif\n")).unwrap().0, "https://a.example/1.gif");
    }

    #[test]
    fn what_it_cannot_do_is_said_before_anything_is_sent() {
        let with = |from: &str, to: &str| Custom::from_file(NEW.replace(from, to).as_bytes()).unwrap_err();
        assert!(with("{json:data.link}", "{regex:1}").contains("regex") && with("made up pass", "{inputbox:Pass}").contains("inputbox"));
        assert!(with("https://up.example/api", "http://up.example/api").contains("https"));
        assert!(with("ImageUploader, FileUploader", "URLShortener").contains("not for pictures"));
        assert!(with("\"POST\"", "\"GET\"").contains("send a file") && with("MultipartFormData", "JSON").contains("send a file"));
        for odd in [&b""[..], b"[]", b"{}", b"MZ\x90\0"] {
            assert!(Custom::from_file(odd).is_err());
        }
        // A header can't bring another one with it.
        let mut custom = Custom::from_file(NEW.as_bytes()).unwrap();
        custom.set_pass("a\r\nHost: b");
        assert!(custom.ask(Vec::new(), "a.png").is_err());
        custom.set_pass(" ");
        assert_eq!(custom.pass(), "");
    }
}
