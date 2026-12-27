// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! The part of HTTP/1.1 that programs on this computer need: requests with a known length, answers
//! from memory, connections that stay open. Every connection has its own thread, so a client that
//! waits for news never keeps another one from being served.

use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

const MAX_HEAD: usize = 32 << 10;
const MAX_BODY: usize = 16 << 20;
/// Far more than a window and a few agents open.
const MAX_CONNECTIONS: usize = 128;
const IDLE: Duration = Duration::from_secs(90);

pub struct Request {
    pub method: String,
    /// Path and query as sent.
    pub url: String,
    fields: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn field(&self, name: &str) -> Option<&str> {
        self.fields.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

pub struct Response {
    pub status: u16,
    pub fields: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

/// What `admit` gives for one request, kept until its answer is out.
pub type Pass = Box<dyn Send>;

/// Serves until `answer` returns nothing. `admit` is asked before the body of a request is read.
/// Without a pass the connection closes, and a client that waits for `100 Continue` knows that its
/// request did nothing.
pub fn listen(listener: TcpListener, admit: impl Fn() -> Option<Pass> + Send + Sync + 'static, answer: impl Fn(&Request) -> Option<Response> + Send + Sync + 'static) {
    let (admit, answer, open) = (Arc::new(admit), Arc::new(answer), Arc::new(AtomicUsize::new(0)));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            if open.fetch_add(1, Relaxed) >= MAX_CONNECTIONS {
                open.fetch_sub(1, Relaxed);
                continue;
            }
            let (admit, answer, open) = (admit.clone(), answer.clone(), open.clone());
            std::thread::spawn(move || {
                struct Leave(Arc<AtomicUsize>);
                impl Drop for Leave {
                    fn drop(&mut self) {
                        self.0.fetch_sub(1, Relaxed);
                    }
                }
                let _leave = Leave(open);
                let _ = converse(stream, &*admit, &*answer);
            });
        }
    });
}

/// Why a request cannot be read, as a status code. Zero: the client is gone, nothing to say.
type Refusal = u16;

fn converse(mut s: TcpStream, admit: &dyn Fn() -> Option<Pass>, answer: &dyn Fn(&Request) -> Option<Response>) -> std::io::Result<()> {
    s.set_nodelay(true)?;
    s.set_read_timeout(Some(IDLE))?;
    s.set_write_timeout(Some(IDLE))?;
    let mut held = vec![];
    loop {
        let (request, last, _pass) = match read(&mut s, &mut held, admit) {
            Ok(r) => r,
            Err(0) => return Ok(()),
            Err(status) => return write(&mut s, &Response { status, fields: vec![], body: vec![] }, true),
        };
        let Some(response) = answer(&request) else { return Ok(()) };
        write(&mut s, &response, last)?;
        if last {
            return Ok(());
        }
    }
}

/// Reads one request. `held` keeps bytes that arrived after it. Also tells whether it is the last one.
fn read(s: &mut TcpStream, held: &mut Vec<u8>, admit: &dyn Fn() -> Option<Pass>) -> Result<(Request, bool, Pass), Refusal> {
    let mut more = |held: &mut Vec<u8>| -> Result<(), Refusal> {
        let mut part = [0u8; 16 << 10];
        loop {
            match s.read(&mut part) {
                Ok(0) => return Err(0),
                Ok(n) => {
                    held.extend(&part[..n]);
                    return Ok(());
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => return Err(0),
            }
        }
    };
    let (mut request, last, head) = loop {
        let mut fields = [httparse::EMPTY_HEADER; 64];
        let mut r = httparse::Request::new(&mut fields);
        match r.parse(held).map_err(|_| 400u16)? {
            httparse::Status::Complete(head) => {
                let fields = r.headers.iter().map(|h| (h.name.to_string(), String::from_utf8_lossy(h.value).into_owned()));
                let request = Request { method: r.method.unwrap_or_default().into(), url: r.path.unwrap_or_default().into(), fields: fields.collect(), body: vec![] };
                let last = r.version == Some(0) || request.field("Connection").is_some_and(|c| c.eq_ignore_ascii_case("close"));
                break (request, last, head);
            }
            httparse::Status::Partial if held.len() > MAX_HEAD => return Err(431),
            httparse::Status::Partial => more(held)?,
        }
    };
    if request.field("Transfer-Encoding").is_some() {
        return Err(411);
    }
    let mut lengths = request.fields.iter().filter(|(n, _)| n.eq_ignore_ascii_case("Content-Length")).map(|(_, v)| v);
    let length = match (lengths.next(), lengths.next()) {
        (None, _) => 0,
        (Some(v), None) if !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()) => v.parse().unwrap_or(usize::MAX),
        _ => return Err(400),
    };
    if length > MAX_BODY {
        return Err(413);
    }
    let pass = admit().ok_or(0u16)?;
    held.drain(..head);
    if held.len() < length && request.field("Expect").is_some_and(|e| e.eq_ignore_ascii_case("100-continue")) {
        // The client waits for permission before it sends the body.
        (&*s).write_all(b"HTTP/1.1 100 Continue\r\n\r\n").map_err(|_| 0u16)?;
    }
    if held.len() < length {
        let start = held.len();
        held.resize(length, 0);
        s.read_exact(&mut held[start..]).map_err(|_| 0u16)?;
    }
    let rest = held.split_off(length);
    request.body = std::mem::replace(held, rest);
    Ok((request, last, pass))
}

fn write(s: &mut TcpStream, r: &Response, last: bool) -> std::io::Result<()> {
    let reason = match r.status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        411 => "Length Required",
        413 => "Content Too Large",
        431 => "Request Header Fields Too Large",
        _ => "",
    };
    let mut head = format!("HTTP/1.1 {} {reason}\r\nContent-Length: {}\r\n", r.status, r.body.len());
    for (name, value) in &r.fields {
        // A line break would start a field of its own.
        head.extend([name, ": "].into_iter().chain(value.split(['\r', '\n'])));
        head.push_str("\r\n");
    }
    head.push_str(if last { "Connection: close\r\n\r\n" } else { "\r\n" });
    let mut head = head.into_bytes();
    if r.body.len() <= 32 << 10 {
        // Short answers travel in one piece.
        head.extend(&r.body);
        return s.write_all(&head);
    }
    s.write_all(&head)?;
    s.write_all(&r.body)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sends pieces with pauses between them and returns everything that comes back.
    fn talk(pieces: &[&[u8]]) -> String {
        let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let to = l.local_addr().unwrap();
        listen(l, || Some(Box::new(())), |r| {
            let body = format!("[{} {} {} {}]", r.method, r.url, r.field("x-name").unwrap_or("-"), String::from_utf8_lossy(&r.body));
            Some(Response { status: 200, fields: vec![("X-Split", "a\r\nX-Evil: b".into())], body: body.into() })
        });
        let mut s = TcpStream::connect(to).unwrap();
        for p in pieces {
            s.write_all(p).unwrap();
            std::thread::sleep(Duration::from_millis(30));
        }
        s.shutdown(std::net::Shutdown::Write).unwrap();
        let mut out = vec![];
        let _ = s.read_to_end(&mut out);
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn requests_may_arrive_in_pieces_or_together() {
        let got = talk(&[b"POST /a?b=1 HTT", b"P/1.1\r\nX-NAME: n\r\nContent-Le", b"ngth: 5\r\n\r\nhe", b"llo"]);
        assert!(got.starts_with("HTTP/1.1 200 OK\r\n") && got.ends_with("[POST /a?b=1 n hello]"), "{got}");
        assert!(!got.contains("\r\nX-Evil"), "{got}");
        let got = talk(&[b"GET /1 HTTP/1.1\r\n\r\nPOST /2 HTTP/1.1\r\nContent-Length: 2\r\n\r\nokGET /3 HTTP/1.1\r\nConnection: Close\r\n\r\nGET /4 HTTP/1.1\r\n\r\n"]);
        assert_eq!(got.matches("200 OK").count(), 3, "{got}");
        assert!(got.contains("[GET /1 - ]") && got.contains("[POST /2 - ok]") && got.ends_with("Connection: close\r\n\r\n[GET /3 - ]"), "{got}");
        let got = talk(&[b"POST / HTTP/1.1\r\nExpect: 100-continue\r\nContent-Length: 2\r\n\r\n", b"ok"]);
        assert!(got.starts_with("HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200") && got.ends_with("ok]"), "{got}");
    }

    #[test]
    fn a_request_without_a_pass_is_never_taken() {
        let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let to = l.local_addr().unwrap();
        listen(l, || None, |_| panic!("nobody may get here"));
        let mut s = TcpStream::connect(to).unwrap();
        s.write_all(b"POST / HTTP/1.1\r\nExpect: 100-continue\r\nContent-Length: 2\r\n\r\n").unwrap();
        let mut out = vec![];
        s.read_to_end(&mut out).unwrap();
        assert!(out.is_empty(), "{}", String::from_utf8_lossy(&out));
    }

    #[test]
    fn unclear_and_oversized_requests_are_refused() {
        let long = format!("GET / HTTP/1.1\r\nX: {}", "a".repeat(MAX_HEAD + 1000));
        for (sent, status) in [
            ("nonsense\r\n\r\n", "400"),
            ("POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n", "411"),
            ("POST / HTTP/1.1\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\n", "400"),
            ("POST / HTTP/1.1\r\nContent-Length: +5\r\n\r\n", "400"),
            ("POST / HTTP/1.1\r\nContent-Length: 99999999999999999999999\r\n\r\n", "413"),
            (long.as_str(), "431"),
        ] {
            let got = talk(&[sent.as_bytes()]);
            assert!(got.starts_with(&format!("HTTP/1.1 {status} ")) && got.contains("Connection: close"), "{sent:.60} gave {got}");
        }
        assert_eq!(talk(&[b"GET / HTTP/1.1\r\n"]), "", "half a request gets no answer");
    }
}
