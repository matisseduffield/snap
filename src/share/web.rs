//! What's asked of a web address and what it answers. Sending it is the PC's.

/// Something to send.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ask {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    pub status: u32,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Answer {
    pub fn went(&self) -> bool {
        (200..400).contains(&self.status)
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(other, _)| other.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }

    pub fn words(&self) -> String {
        String::from_utf8_lossy(&self.body).trim().to_owned()
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).unwrap_or_default()
    }
}

/// A web address, taken apart.
#[derive(Clone, Debug, PartialEq)]
pub struct Address {
    /// Encrypted on its way.
    pub safe: bool,
    pub host: String,
    pub port: u16,
    /// With what comes after the question mark.
    pub path: String,
}

/// This PC, or something in the same house.
fn is_near(host: &str) -> bool {
    // With a nought before it a number can mean another one.
    let numbers: Vec<u8> = host.split('.').filter(|part| *part == "0" || !part.starts_with('0')).filter_map(|part| part.parse().ok()).collect();
    match numbers[..] {
        [127 | 10, _, _, _] | [192, 168, _, _] | [172, 16..=31, _, _] => host.split('.').count() == 4,
        _ => !host.contains('.') && !is_number(host) || host.to_ascii_lowercase().ends_with(".local"),
    }
}

/// One number can stand for any address there is, so it's no name.
fn is_number(host: &str) -> bool {
    match host.strip_prefix("0x").or_else(|| host.strip_prefix("0X")) {
        Some(rest) => rest.bytes().all(|c| c.is_ascii_hexdigit()),
        None => host.bytes().all(|c| c.is_ascii_digit()),
    }
}

/// Only `https`, so that nobody on the way can read along. Without it only to something in the same house.
pub fn address(url: &str) -> Result<Address, String> {
    let odd = || "That isn’t a web address".to_owned();
    if !url.bytes().all(|c| c.is_ascii_graphic()) {
        return Err(odd());
    }
    let (kind, rest) = url.split_once("://").ok_or_else(odd)?;
    let safe = match kind.to_ascii_lowercase().as_str() {
        "https" => true,
        "http" => false,
        _ => return Err(odd()),
    };
    let rest = rest.split('#').next().unwrap_or_default();
    let (place, path) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
    let (host, port) = match place.split_once(':') {
        Some((host, port)) => (host, port.parse().map_err(|_| odd())?),
        None => (place, if safe { 443 } else { 80 }),
    };
    if host.is_empty() || !host.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_')) {
        return Err(odd());
    }
    if !safe && !is_near(host) {
        return Err("The address has to start with https://".into());
    }
    let path = if path.starts_with('/') { path.to_owned() } else { format!("/{path}") };
    Ok(Address { safe, host: host.to_ascii_lowercase(), port, path })
}

/// Where an answer leads, which may only say what's different from the address that was asked.
pub fn whole(asked: &str, to: &str) -> String {
    let until = |words: &str, ends: &[char]| words.find(ends).unwrap_or(words.len());
    let to = to.trim();
    if to[..until(to, &['/', '?', '#'])].contains(':') {
        return to.to_owned();
    }
    let asked = &asked[..until(asked, &['?', '#'])];
    let (kind, rest) = asked.split_once("://").unwrap_or(("https", asked));
    let (host, path) = rest.split_at(until(rest, &['/']));
    match to {
        "" => asked.to_owned(),
        _ if to.starts_with("//") => format!("{kind}:{to}"),
        _ if to.starts_with('/') => format!("{kind}://{host}{to}"),
        _ if to.starts_with(['?', '#']) => format!("{asked}{to}"),
        // Beside what was asked for.
        _ => format!("{kind}://{host}{}/{to}", path.rsplit_once('/').map_or("", |(folder, _)| folder)),
    }
}

/// For a part of an address: everything that could mean something else becomes a % and its number. `keep` stays as it is.
pub fn escape(words: &str, keep: &str) -> String {
    let mut out = String::new();
    for c in words.bytes() {
        if c.is_ascii_alphanumeric() || b"-._~".contains(&c) || keep.as_bytes().contains(&c) {
            out.push(c.into());
        } else {
            out.push_str(&format!("%{c:02X}"));
        }
    }
    out
}

/// What kind of file an ending means.
pub fn kind_of(ending: &str) -> &'static str {
    match ending {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "mp4" => "video/mp4",
        _ => "application/octet-stream",
    }
}

/// A form with some words and one file. Gives back what kind of body it is, and the body.
pub fn form(words: &[(String, String)], field: &str, name: &str, file: &[u8]) -> (String, Vec<u8>) {
    // Long enough by chance never to be in the file.
    let line = format!("----Snap{}{}", chance(), chance());
    // A name can't end its own line.
    let tidy = |name: &str| name.replace('"', "%22").replace(['\r', '\n'], " ");
    let mut body = Vec::with_capacity(file.len() + 1024);
    for (name, value) in words {
        body.extend_from_slice(format!("--{line}\r\nContent-Disposition: form-data; name=\"{}\"\r\n\r\n{value}\r\n", tidy(name)).as_bytes());
    }
    let kind = kind_of(name.rsplit('.').next().unwrap_or_default());
    body.extend_from_slice(format!("--{line}\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: {kind}\r\n\r\n", tidy(field), tidy(name)).as_bytes());
    body.extend_from_slice(file);
    body.extend_from_slice(format!("\r\n--{line}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={line}"), body)
}

/// Sixteen letters and numbers that nobody can guess: Rust gets what they come from out of the system's own source of chance.
pub fn chance() -> String {
    use std::hash::{BuildHasher, Hasher};
    format!("{:016x}", std::hash::RandomState::new().build_hasher().finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_safe_addresses_are_used_unless_they_are_in_the_house() {
        let of = |url: &str| address(url).map(|at| (at.safe, at.host, at.port, at.path));
        assert_eq!(of("https://Example.com/up?a=1#b"), Ok((true, "example.com".into(), 443, "/up?a=1".into())));
        assert_eq!(of("https://example.com?a=1"), Ok((true, "example.com".into(), 443, "/?a=1".into())));
        for near in ["http://localhost:3000/up", "http://192.168.1.4/", "http://10.0.0.2", "http://nas/up", "http://box.local/up", "http://172.20.1.1/", "http://3dprinter:8080/up", "http://0xbox/", "http://127.0.0.1/"] {
            assert!(of(near).is_ok(), "{near}");
        }
        for far in ["http://example.com/", "http://172.40.1.1/", "http://10.example.com/", "http://1.127.0.0.1.example.com", "http://8.8.8.8/", "http://134744072/up", "http://0x08080808/up", "http://0X8080808/", "http://01002004010/", "http://010.8.8.8/", "http://0127.0.0.1/"] {
            assert!(of(far).unwrap_err().contains("https"), "{far}");
        }
        for odd in ["", "example.com", "file:///c:/a.txt", "https://", "https://a b/", "https://me:word@example.com/", "https://example.com:99999/", "https://example.com\r\nHost: b/"] {
            assert!(of(odd).is_err(), "{odd}");
        }
    }

    #[test]
    fn a_form_holds_the_file_as_it_is() {
        let (kind, body) = form(&[("key\"\r\nx".into(), "made up".into())], "image", "snap.png", &[0, 13, 10, 255]);
        let line = kind.strip_prefix("multipart/form-data; boundary=").unwrap();
        let mut whole = format!("--{line}\r\nContent-Disposition: form-data; name=\"key%22  x\"\r\n\r\nmade up\r\n--{line}\r\nContent-Disposition: form-data; name=\"image\"; filename=\"snap.png\"\r\nContent-Type: image/png\r\n\r\n").into_bytes();
        whole.extend([0, 13, 10, 255]);
        whole.extend(format!("\r\n--{line}--\r\n").bytes());
        assert_eq!(body, whole);
        assert!(chance() != chance() && chance().len() == 16);
    }

    #[test]
    fn what_means_something_in_an_address_is_escaped() {
        assert_eq!(escape("my shots/é+1.png", "/"), "my%20shots/%C3%A9%2B1.png");
    }
}
