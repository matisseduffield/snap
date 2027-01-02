//! Sending something to a web address.

use super::*;
use crate::share::web::address;
use std::cell::Cell;

/// No honest answer is longer than that.
const LONGEST: u64 = 4 << 20;
const BROKE: &str = "The connection broke, so there’s no link";

/// Tells how much of it is on its way.
struct Told<'a> { body: &'a [u8], at: usize, gone: &'a Cell<usize>, sent: &'a dyn Fn(u32) }

impl Read for Told<'_> {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        let many = into.len().min(128 << 10).min(self.body.len() - self.at);
        into[..many].copy_from_slice(&self.body[self.at..self.at + many]);
        self.at += many;
        self.gone.set(self.at);
        if many > 0 {
            (self.sent)((self.at * 100 / self.body.len()) as u32);
        }
        Ok(many)
    }
}

fn why(wrong: &ureq::Error) -> String {
    use std::io::ErrorKind as Kind;
    match wrong {
        ureq::Error::HostNotFound | ureq::Error::ConnectionFailed => "No internet, so there’s no link".into(),
        ureq::Error::Io(e) if matches!(e.kind(), Kind::ConnectionRefused | Kind::HostUnreachable | Kind::NetworkUnreachable | Kind::AddrNotAvailable) => "No internet, so there’s no link".into(),
        ureq::Error::Tls(_) | ureq::Error::Rustls(_) => "The connection isn’t safe, so nothing was sent".into(),
        ureq::Error::Io(e) if e.to_string().to_lowercase().contains("certificate") => "The connection isn’t safe, so nothing was sent".into(),
        ureq::Error::Protocol(_) | ureq::Error::Http(_) => "There was no proper answer, so there’s no link".into(),
        _ => BROKE.into(),
    }
}

/// Encrypted on its way, unless it stays in the house. It follows no one who says it should go elsewhere.
pub fn send(what: &Ask, sent: &dyn Fn(u32)) -> Result<Answer, String> {
    address(&what.url)?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .user_agent("Snap")
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(90)))
        .timeout_recv_body(Some(Duration::from_secs(120)))
        .tls_config(ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        .build().into();
    let mut ask = ureq::http::Request::builder().method(what.method.as_str()).uri(&what.url);
    for (name, value) in &what.headers {
        ask = ask.header(name, value);
    }
    let gone = Cell::new(0);
    let odd = |_| "That couldn’t be sent".to_owned();
    let mut answer = if what.body.is_empty() && matches!(what.method.as_str(), "GET" | "DELETE" | "HEAD") {
        agent.run(ask.body(()).map_err(odd)?)
    } else {
        let mut told = Told { body: &what.body, at: 0, gone: &gone, sent };
        ask = ask.header("content-length", what.body.len());
        agent.run(ask.body(ureq::SendBody::from_reader(&mut told)).map_err(odd)?)
    }.map_err(|wrong| why(&wrong))?;
    let headers = answer.headers().iter().map(|(name, value)| (name.as_str().to_owned(), String::from_utf8_lossy(value.as_bytes()).into_owned())).collect();
    let status = answer.status().as_u16().into();
    if gone.get() < what.body.len() && status < 400 && !what.body.is_empty() {
        return Err(BROKE.into());
    }
    let mut body = Vec::new();
    answer.body_mut().as_reader().take(LONGEST).read_to_end(&mut body).map_err(|_| BROKE)?;
    Ok(Answer { status, headers, body })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A server on this computer that takes one thing and answers.
    fn once(answer: &'static str) -> (String, std::thread::JoinHandle<Vec<u8>>) {
        let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/up?a=1", door.local_addr().unwrap());
        let heard = std::thread::spawn(move || {
            let (mut line, _) = door.accept().unwrap();
            line.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
            let (mut all, mut part) = (Vec::new(), [0; 65_536]);
            while !all.windows(5).any(|end| end == b"-end-") {
                match line.read(&mut part) {
                    Ok(many) if many > 0 => all.extend_from_slice(&part[..many]),
                    _ => break,
                }
            }
            line.write_all(answer.as_bytes()).unwrap();
            all
        });
        (url, heard)
    }

    fn ask(url: String) -> Ask {
        Ask { method: "POST".into(), url, headers: vec![("X-Key".into(), "made up".into())], body: [vec![7; 300_000], b"-end-".to_vec()].concat() }
    }

    #[test]
    fn it_goes_there_whole_and_the_answer_comes_back() {
        let (url, heard) = once("HTTP/1.1 201 Made\r\nX-Where: here\r\nContent-Length: 4\r\n\r\nlink");
        let last = Cell::new(0);
        let answer = send(&ask(url), &|part| last.set(part)).unwrap();
        assert_eq!((answer.status, answer.words().as_str(), answer.header("x-where"), last.get()), (201, "link", Some("here"), 100));
        let heard = heard.join().unwrap();
        let text = String::from_utf8_lossy(&heard[..400]).to_lowercase();
        assert!(text.starts_with("post /up?a=1 ") && text.contains("x-key: made up") && !text.contains("chunked"));
        assert!(heard.len() > 300_000);
    }

    #[test]
    fn nobody_sends_it_elsewhere_and_half_an_answer_is_none() {
        let (url, _) = once("HTTP/1.1 302 Over there\r\nLocation: http://127.0.0.1:1/\r\nContent-Length: 0\r\n\r\n");
        assert_eq!(send(&ask(url), &|_| {}).unwrap().status, 302);
        let (url, _) = once("HTTP/1.1 200 Fine\r\nContent-Length: 400\r\n\r\nhttps://half");
        assert_eq!(send(&ask(url), &|_| {}).unwrap_err(), BROKE);
        assert!(send(&ask("http://127.0.0.1:1/".into()), &|_| {}).unwrap_err().starts_with("No internet"));
    }
}
