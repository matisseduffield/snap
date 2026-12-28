//! A small place for pictures on this PC, to try links without sending anything anywhere. It takes a file at the address it says, gives
//! back a link, shows the file there and takes it away again. Everything stays in memory and is gone when it ends, after 30 minutes at
//! the latest. In Snap: Link to share, Custom, that address, and `{json:link}` as the place of the link.

use std::{
    collections::HashMap,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    time::{Duration, Instant},
};

fn main() -> std::io::Result<()> {
    let door = TcpListener::bind(("127.0.0.1", std::env::args().nth(1).and_then(|port| port.parse().ok()).unwrap_or(8765)))?;
    let here = door.local_addr()?;
    println!("Send pictures to http://{here}/upload");
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(30 * 60));
        std::process::exit(0);
    });
    let mut kept = HashMap::new();
    for line in door.incoming() {
        if let Err(why) = line.and_then(|line| answer(line, &here.to_string(), &mut kept)) {
            println!("Broken off: {why}");
        }
    }
    Ok(())
}

fn answer(mut line: TcpStream, here: &str, kept: &mut HashMap<String, Vec<u8>>) -> std::io::Result<()> {
    line.set_read_timeout(Some(Duration::from_secs(20)))?;
    let since = Instant::now();
    let (mut all, mut part) = (Vec::new(), vec![0; 1 << 16]);
    let (head, body) = loop {
        if let Some(at) = find(&all, b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&all[..at]).into_owned();
            let long = head.lines().find_map(|line| line.to_ascii_lowercase().strip_prefix("content-length:")?.trim().parse().ok()).unwrap_or(0);
            if all.len() >= at + 4 + long {
                break (head, all.split_off(at + 4));
            }
        }
        match line.read(&mut part)? {
            0 => return Ok(()),
            many => all.extend_from_slice(&part[..many]),
        }
    };
    let mut first = head.split(' ');
    let (way, path) = (first.next().unwrap_or_default(), first.next().unwrap_or_default().trim_start_matches('/'));
    let (status, kind, says) = match (way, path, kept.get(path)) {
        ("POST", "upload", _) => match file(&body) {
            Some(file) => {
                let name = format!("{}.{}", kept.len() + 1, if file.starts_with(b"GIF8") { "gif" } else if file.starts_with(b"\x89PNG") { "png" } else if file.starts_with(b"\xFF\xD8") { "jpg" } else { "mp4" });
                let says = format!(r#"{{"link": "http://{here}/{name}"}}"#);
                kept.insert(name, file.to_vec());
                ("200 OK", "application/json", says.into_bytes())
            }
            None => ("400 Bad Request", "text/plain", b"There's no file in it".to_vec()),
        },
        ("GET", _, Some(file)) => ("200 OK", if path.ends_with("png") { "image/png" } else { "application/octet-stream" }, file.clone()),
        ("DELETE", _, Some(_)) => {
            kept.remove(path);
            ("204 No Content", "text/plain", Vec::new())
        }
        _ => ("404 Not Found", "text/plain", Vec::new()),
    };
    println!("{way} /{path}: {} bytes came, {status}, {} ms", body.len(), since.elapsed().as_millis());
    write!(line, "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", says.len())?;
    line.write_all(&says)
}

/// The file inside what a form sends.
fn file(body: &[u8]) -> Option<&[u8]> {
    let edge = &body[..find(body, b"\r\n")?];
    let start = find(body, b"filename=")?;
    let start = start + find(&body[start..], b"\r\n\r\n")? + 4;
    let end = find(&body[start..], &[b"\r\n", edge].concat())?;
    Some(&body[start..start + end])
}

fn find(all: &[u8], what: &[u8]) -> Option<usize> {
    all.windows(what.len()).position(|part| part == what)
}
