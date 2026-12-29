//! Sending something to a web address, and keeping a key so that only this Windows account can read it.

use super::*;
use crate::share::web::address;
use std::time::Instant;
use windows_sys::Win32::{Networking::WinHttp::*, Security::Cryptography::*};

/// How long an answer can take from its first letter to its last.
const TALKS: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 120 });
/// No honest answer is longer than that.
const LONGEST: usize = 4 << 20;

/// Closed when it's done with.
struct Line(*mut std::ffi::c_void);

impl Line {
    fn of(line: *mut std::ffi::c_void) -> Result<Self, String> {
        if line.is_null() { Err(why()) } else { Ok(Self(line)) }
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

const BROKE: &str = "The connection broke, so there’s no link";

/// What went wrong last, in words.
fn why() -> String {
    match unsafe { GetLastError() } {
        ERROR_WINHTTP_NAME_NOT_RESOLVED | ERROR_WINHTTP_CANNOT_CONNECT => "No internet, so there’s no link".into(),
        ERROR_WINHTTP_TIMEOUT | ERROR_WINHTTP_CONNECTION_ERROR => BROKE.into(),
        ERROR_WINHTTP_INVALID_SERVER_RESPONSE => "There was no proper answer, so there’s no link".into(),
        ERROR_WINHTTP_SECURE_FAILURE => "The connection isn’t safe, so nothing was sent".into(),
        code => format!("Windows couldn’t send it ({code})"),
    }
}

/// Encrypted on its way, unless it stays in the house. It follows no one who says it should go elsewhere, and says nothing about who's
/// signed in to Windows.
pub fn send(what: &Ask, sent: &dyn Fn(u32)) -> Result<Answer, String> {
    let went = |yes: i32| if yes == 0 { Err(why()) } else { Ok(()) };
    let to = address(&what.url)?;
    unsafe {
        let all = Line::of(WinHttpOpen(wide("Snap").as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0))?;
        went(WinHttpSetTimeouts(all.0, 10_000, 10_000, 60_000, 90_000))?;
        let there = Line::of(WinHttpConnect(all.0, wide(&to.host).as_ptr(), to.port, 0))?;
        let ask = Line::of(WinHttpOpenRequest(there.0, wide(&what.method).as_ptr(), wide(&to.path).as_ptr(), null(), null(), null(), if to.safe { WINHTTP_FLAG_SECURE } else { 0 }))?;
        let never = WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
        went(WinHttpSetOption(ask.0, WINHTTP_OPTION_DISABLE_FEATURE, (&raw const never).cast(), 4))?;
        let long = u32::try_from(what.body.len()).map_err(|_| "Too big to send")?;
        let lines: String = what.headers.iter().map(|(name, value)| format!("{name}: {value}\r\n")).collect();
        let lines = if lines.is_empty() { None } else { Some(wide(&lines)) };
        went(WinHttpSendRequest(ask.0, lines.as_ref().map_or(null(), |lines| lines.as_ptr()), if lines.is_some() { u32::MAX } else { 0 }, null(), 0, long, 0))?;
        let (mut gone, mut broke) = (0_u64, None);
        for part in what.body.chunks(128 << 10) {
            let mut many = 0;
            if let Err(why) = went(WinHttpWriteData(ask.0, part.as_ptr().cast(), part.len() as u32, &mut many)) {
                // Some hang up before they've heard all of it, when it's too big for them. What they said first says more.
                broke = Some(why);
                break;
            }
            if many as usize != part.len() {
                return Err(BROKE.into());
            }
            gone += u64::from(many);
            sent((gone * 100 / u64::from(long)) as u32);
        }
        went(WinHttpReceiveResponse(ask.0, null_mut())).map_err(|why| broke.clone().unwrap_or(why))?;
        let (mut status, mut size) = (0_u32, 4);
        went(WinHttpQueryHeaders(ask.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(), (&raw mut status).cast(), &mut size, null_mut()))?;
        // Nobody has a picture that didn't get there.
        if let Some(why) = broke.filter(|_| status < 400) {
            return Err(why);
        }
        // The first time it only says how long they are.
        let mut size = 0;
        WinHttpQueryHeaders(ask.0, WINHTTP_QUERY_RAW_HEADERS_CRLF, null(), null_mut(), &mut size, null_mut());
        let mut lines = vec![0_u16; size as usize / 2 + 1];
        went(WinHttpQueryHeaders(ask.0, WINHTTP_QUERY_RAW_HEADERS_CRLF, null(), lines.as_mut_ptr().cast(), &mut size, null_mut()))?;
        let headers = text(&lines).lines().skip(1).filter_map(|line| line.split_once(':')).map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned())).collect();
        let mut answer = Answer { status, headers, body: Vec::new() };
        let (mut part, since) = ([0_u8; 8192], Instant::now());
        while answer.body.len() < LONGEST {
            if since.elapsed() > TALKS {
                return Err(BROKE.into());
            }
            // Only as much as is there: it would wait until all of `part` is full.
            let (mut there, mut many) = (0, 0);
            went(WinHttpQueryDataAvailable(ask.0, &mut there))?;
            went(WinHttpReadData(ask.0, part.as_mut_ptr().cast(), there.min((LONGEST - answer.body.len()).min(part.len()) as u32), &mut many))?;
            if many == 0 {
                break;
            }
            answer.body.extend_from_slice(&part[..many as usize]);
        }
        if is_cut_off(&answer) { Err(BROKE.into()) } else { Ok(answer) }
    }
}

/// Whether less came than was said. Half a link can look like a whole one.
fn is_cut_off(answer: &Answer) -> bool {
    let long: Option<usize> = answer.header("content-length").and_then(|long| long.parse().ok());
    // Those have none, whatever they say, and one that comes in pieces says for itself where it ends.
    let has_none = matches!(answer.status, 204 | 304) || answer.header("transfer-encoding").is_some();
    !has_none && long.is_some_and(|long| answer.body.len() < long.min(LONGEST))
}

fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr().cast_mut() }
}

/// Takes over what Windows made, and wipes its own copy.
unsafe fn taken(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    unsafe {
        let made = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let bytes = made.to_vec();
        made.fill(0);
        LocalFree(out.pbData.cast());
        bytes
    }
}

pub fn lock(bytes: &[u8]) -> Result<Vec<u8>, String> {
    unsafe {
        let mut out = blob(&[]);
        let went = CryptProtectData(&blob(bytes), null(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out);
        if went == 0 { Err("Windows couldn’t lock the key away".into()) } else { Ok(taken(out)) }
    }
}

pub fn unlock(bytes: &[u8]) -> Result<Vec<u8>, String> {
    unsafe {
        let mut out = blob(&[]);
        let went = CryptUnprotectData(&blob(bytes), null_mut(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out);
        if went == 0 { Err("The key can’t be read any more. Paste it again".into()) } else { Ok(taken(out)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_can_be_locked_and_read_again() {
        let locked = lock(b"made0up0key").unwrap();
        assert!(!locked.windows(11).any(|part| part == b"made0up0key"));
        assert_eq!(unlock(&locked).unwrap(), b"made0up0key");
        assert!(unlock(b"something else").is_err());
    }

    /// A server on this PC that takes one thing and answers.
    fn once(answer: &'static str) -> (String, JoinHandle<Vec<u8>>) {
        use std::io::{Read, Write};
        let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/up?a=1", door.local_addr().unwrap());
        let heard = std::thread::spawn(move || {
            let (mut line, _) = door.accept().unwrap();
            line.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let (mut all, mut part) = (Vec::new(), [0; 65_536]);
            loop {
                let head = all.windows(4).position(|four| four == b"\r\n\r\n");
                let long = head.map_or(0, |at| String::from_utf8_lossy(&all[..at]).lines().find_map(|line| line.to_lowercase().strip_prefix("content-length:").and_then(|long| long.trim().parse::<usize>().ok())).unwrap_or(0));
                if head.is_some_and(|at| all.len() >= at + 4 + long) {
                    break;
                }
                let many = line.read(&mut part).unwrap();
                assert!(many > 0);
                all.extend_from_slice(&part[..many]);
            }
            line.write_all(answer.as_bytes()).unwrap();
            all
        });
        (url, heard)
    }

    #[test]
    fn a_file_arrives_whole_and_the_answer_comes_back() {
        let (url, heard) = once("HTTP/1.1 201 Created\r\nX-Id: a7\r\nContent-Length: 4\r\nConnection: close\r\n\r\ndone");
        let body: Vec<u8> = (0..400_000_u32).map(|n| (n * 7) as u8).collect();
        let part = std::cell::RefCell::new(Vec::new());
        let answer = send(&Ask { method: "PUT".into(), url, headers: vec![("X-Made".into(), "up".into())], body: body.clone() }, &|percent| part.borrow_mut().push(percent)).unwrap();
        assert_eq!((answer.status, answer.header("x-id"), answer.words().as_str()), (201, Some("a7"), "done"));
        let heard = heard.join().unwrap();
        assert!(heard.starts_with(b"PUT /up?a=1 HTTP/1.1\r\n") && heard.ends_with(&body) && String::from_utf8_lossy(&heard).contains("X-Made: up\r\n"));
        assert_eq!(part.borrow().last(), Some(&100));
        assert!(part.borrow().len() == 4);
    }

    #[test]
    fn nobody_can_send_it_elsewhere() {
        let (url, heard) = once("HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:9/other\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let answer = send(&Ask { method: "GET".into(), url, ..Default::default() }, &|_| {}).unwrap();
        assert_eq!((answer.status, answer.header("location")), (302, Some("http://127.0.0.1:9/other")));
        heard.join().unwrap();
        assert!(send(&Ask { method: "POST".into(), url: "http://example.com/".into(), ..Default::default() }, &|_| {}).is_err());
        assert!(send(&Ask { method: "GET".into(), url: "http://127.0.0.1:9/".into(), ..Default::default() }, &|_| {}).is_err());
    }

    /// A server that does with a line whatever it's told, once.
    fn odd(does: impl FnOnce(&mut std::net::TcpStream) + Send + 'static) -> String {
        let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/up", door.local_addr().unwrap());
        std::thread::spawn(move || does(&mut door.accept().unwrap().0));
        url
    }

    fn post(url: String, size: usize) -> Result<Answer, String> {
        send(&Ask { method: "POST".into(), url, headers: vec![("Authorization".into(), "made up".into())], body: vec![7; size] }, &|_| {})
    }

    #[test]
    fn whatever_a_server_does_there_is_an_end_to_it() {
        use std::io::{Read, Write};
        // The first thousand of what's in the body: hanging up on something unheard would lose the answer as well.
        let hears = |line: &mut std::net::TcpStream| {
            let (mut many, mut part) = (0, [0; 65_536]);
            while many < 1000 {
                let more = line.read(&mut part).unwrap();
                many += part[..more].iter().filter(|byte| **byte == 7).count();
            }
        };
        // Says no before it has heard all of it, and hangs up.
        let url = odd(move |line| {
            hears(line);
            line.write_all(b"HTTP/1.1 413 Too Large\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
        });
        // Whether that's still heard depends on how far it was.
        assert!(post(url, 30 << 20).map_or(true, |answer| answer.status == 413));
        // The same, but as if it had gone well.
        let url = odd(move |line| {
            hears(line);
            line.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
        });
        assert!(post(url, 30 << 20).is_err());
        // Hangs up without a word.
        assert!(post(odd(hears), 1000).is_err());
        // Hangs up in the middle of its answer.
        let url = odd(move |line| {
            hears(line);
            line.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nhttps://a.example/1").unwrap();
        });
        assert_eq!(post(url, 1000).unwrap_err(), BROKE);
        let url = odd(move |line| {
            hears(line);
            line.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhttps\r\n3\r\n://\r\n0\r\n\r\n").unwrap();
        });
        assert_eq!(post(url, 1000).unwrap().words(), "https://");
        let url = odd(move |line| {
            hears(line);
            line.write_all(b"nonsense\r\n\r\n").unwrap();
        });
        assert!(post(url, 1000).unwrap_err().contains("no link"));
        // Never stops talking.
        let url = odd(move |line| {
            hears(line);
            line.write_all(b"HTTP/1.1 200 OK\r\n\r\n").unwrap();
            while line.write_all(&[b'a'; 65_536]).is_ok() {}
        });
        assert_eq!(post(url, 1000).unwrap().body.len(), LONGEST);
        // A letter now and then, for ever.
        let url = odd(move |line| {
            hears(line);
            line.write_all(b"HTTP/1.1 200 OK\r\n\r\n").unwrap();
            let since = Instant::now();
            while since.elapsed() < Duration::from_secs(20) && line.write_all(b"a").is_ok() {
                std::thread::sleep(Duration::from_millis(200));
            }
        });
        let since = Instant::now();
        assert_eq!(post(url, 1000).unwrap_err(), BROKE);
        assert!(since.elapsed() < TALKS + Duration::from_secs(3));
    }
}
