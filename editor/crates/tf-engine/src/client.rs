// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Minimal HTTP client for talking to an open TakeFoundry on this computer.

use crate::host::Beacon;
use serde_json::{Value, json};
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::time::Duration;
use tf_core::{CoreError, Result};

/// Why there is no answer.
enum Lost {
    /// The command was never taken, so it may be given again.
    Refused,
    /// It may have been carried out.
    Broken(std::io::Error),
}

fn send(b: &Beacon, path: &str, body: &str, wait: Duration) -> std::result::Result<Vec<u8>, Lost> {
    let mut s = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, b.port).into(), Duration::from_millis(500)).map_err(|_| Lost::Refused)?;
    s.set_read_timeout(Some(wait)).map_err(Lost::Broken)?;
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nExpect: 100-continue\r\nConnection: close\r\n\r\n",
        b.port, b.token, body.len()
    );
    // The command itself goes out only after the other side has said that it stays for it.
    s.write_all(head.as_bytes()).map_err(|_| Lost::Refused)?;
    let mut out = vec![];
    let end = |out: &[u8]| out.windows(4).position(|w| w == b"\r\n\r\n").map(|n| n + 4);
    while end(&out).is_none() {
        let mut part = [0u8; 4096];
        match s.read(&mut part) {
            Ok(0) => return Err(Lost::Refused),
            Ok(n) => out.extend(&part[..n]),
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) if [ErrorKind::ConnectionReset, ErrorKind::ConnectionAborted, ErrorKind::BrokenPipe].contains(&e.kind()) => return Err(Lost::Refused),
            Err(e) => return Err(Lost::Broken(e)),
        }
    }
    if out.starts_with(b"HTTP/1.1 100") {
        out.drain(..end(&out).unwrap_or(0));
        s.write_all(body.as_bytes()).map_err(Lost::Broken)?;
    }
    s.read_to_end(&mut out).map_err(Lost::Broken)?;
    let start = end(&out).ok_or_else(|| Lost::Broken(ErrorKind::UnexpectedEof.into()))?;
    Ok(out.split_off(start))
}

pub fn alive(b: &Beacon) -> bool {
    send(b, "/api/ping", "{}", Duration::from_secs(2)).is_ok_and(|r| r.starts_with(b"{\"ok\""))
}

/// Answer of a remote command: its JSON and the picture that may come with it. The error `not_open`
/// means that the command did nothing and may be given again.
pub fn call(b: &Beacon, name: &str, args: &Value) -> Result<Value> {
    let gone = |e: Lost| match e {
        Lost::Refused => CoreError::new("not_open", "The project was closed a moment ago"),
        Lost::Broken(e) => CoreError::new("unreachable", format!("The open project does not answer: {e}")),
    };
    let bytes = send(b, &format!("/api/{name}"), &args.to_string(), Duration::from_secs(120)).map_err(gone)?;
    serde_json::from_slice(&bytes).map_err(|_| CoreError::new("unreachable", "The open project gave an unreadable answer").with(json!({ "command": name })))
}
