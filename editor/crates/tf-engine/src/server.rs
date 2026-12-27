// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Local HTTP access for the command line, agents and the browser version of the editor. Bound to
//! the loopback address. Every request needs a token; there is one for the person and one for agents.

use crate::commands::dispatch;
use crate::host::Host;
use crate::http::{Pass, Request, Response, listen};
use crate::picture::blob;
use crate::session::Caller;
use crate::store::random_hex;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Weak};
use tf_core::{CoreError, Result};

pub struct Served {
    pub port: u16,
    /// For the browser. Whoever holds it acts as the person.
    pub user_token: String,
}

struct Keys {
    user: String,
    agent: String,
    port: u16,
    ui: Option<PathBuf>,
}

pub use tf_scene::base64;

pub fn unbase64(text: &str) -> Vec<u8> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        _ => 63,
    } as u32;
    let mut out = vec![];
    for c in text.trim_end_matches('=').as_bytes().chunks(4) {
        let n = (0..4).fold(0, |n, i| n << 6 | c.get(i).map_or(0, |c| value(*c)));
        out.extend(&n.to_be_bytes()[1..c.len()]);
    }
    out
}

/// Comparison time does not depend on where the strings differ.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

fn unescape(text: &str) -> String {
    let mut out = vec![];
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        match b {
            b'%' => {
                let hex = [bytes.next().unwrap_or(b'0'), bytes.next().unwrap_or(b'0')];
                out.push(u8::from_str_radix(&String::from_utf8_lossy(&hex), 16).unwrap_or(b'?'));
            }
            b'+' => out.push(b' '),
            b => out.push(b),
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Starts serving on `port` (0 picks a free one). `ui` is a folder with the built interface.
pub fn serve(host: &Arc<Host>, port: u16, ui: Option<PathBuf>) -> Result<Served> {
    let open = |e| CoreError::new("io_error", format!("Cannot open a local port: {e}"));
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(open)?;
    let port = listener.local_addr().map_err(open)?.port();
    let keys = Keys { user: random_hex(24), agent: random_hex(24), port, ui };
    host.served(port, keys.agent.clone());
    let served = Served { port, user_token: keys.user.clone() };
    let host: Weak<Host> = Arc::downgrade(host);
    let door = host.clone();
    listen(listener, move || door.upgrade()?.admit().map(|g| Box::new(g) as Pass), move |r| host.upgrade().map(|host| answer(&host, &keys, r)));
    Ok(served)
}

fn answer(host: &Arc<Host>, keys: &Keys, r: &Request) -> Response {
    let (status, mime, body) = route(host, keys, r);
    let mut fields = vec![("X-Content-Type-Options", "nosniff".into()), ("Cache-Control", "no-store".into())];
    if mime.starts_with("text/html") {
        let policy = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' blob: data:; font-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
        fields.extend([("Referrer-Policy", "no-referrer".into()), ("Content-Security-Policy", policy.into())]);
    }
    fields.push(("Content-Type", mime));
    Response { status, fields, body }
}

type Answer = (u16, String, Vec<u8>);

fn error(status: u16, e: &CoreError) -> Answer {
    (status, "application/json".into(), json!({ "error": e }).to_string().into_bytes())
}

fn route(host: &Arc<Host>, keys: &Keys, r: &Request) -> Answer {
    // A page on the internet can make the browser call this address, so the names must match too.
    let names = [format!("127.0.0.1:{}", keys.port), format!("localhost:{}", keys.port)];
    let refuse = |what: &str| error(403, &CoreError::new("forbidden", what));
    if !r.field("Host").is_some_and(|h| names.iter().any(|n| n == h)) {
        return refuse("Unexpected host");
    }
    if let Some(o) = r.field("Origin")
        && !names.iter().any(|n| o == format!("http://{n}"))
    {
        return refuse("Unexpected origin");
    }
    let (path, query) = r.url.split_once('?').unwrap_or((&r.url, ""));
    let api = path.strip_prefix("/api/");
    let data = path.strip_prefix("/blob/");
    if api.is_none() && data.is_none() {
        return if r.method == "GET" { page(keys, path) } else { refuse("Unexpected method") };
    }
    let token = r.field("Authorization").and_then(|a| a.strip_prefix("Bearer ")).unwrap_or_default();
    let caller = match () {
        _ if same(token, &keys.user) => Caller::User,
        _ if same(token, &keys.agent) => Caller::Agent,
        _ => return error(401, &CoreError::new("unauthorized", "The access token is missing or wrong")),
    };
    if let Some(kind) = data {
        let q: HashMap<String, String> = query.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (unescape(k), unescape(v))).collect();
        return match blob(host, kind, &q) {
            Ok((mime, bytes)) => (200, mime.into(), bytes),
            Err(e) => error(400, &e),
        };
    }
    if r.method != "POST" {
        return refuse("Unexpected method");
    }
    let args: Value = match serde_json::from_slice(if r.body.is_empty() { b"{}" } else { &r.body }) {
        Ok(v) => v,
        Err(e) => return error(400, &CoreError::invalid(e.to_string())),
    };
    let ok = |v: Value| (200, "application/json".to_string(), v.to_string().into_bytes());
    match api.unwrap() {
        "ping" => ok(json!({ "ok": true })),
        // A background process hands the project over to a window that wants to open it.
        "host_release" if host.headless => match host.hand_over() {
            Ok(()) => ok(json!({ "ok": true })),
            Err(e) => error(400, &e),
        },
        name => match dispatch(host, caller, name, args) {
            Ok(reply) => ok(match reply.image {
                Some(i) => json!({ "result": reply.value, "image": base64(&i) }),
                None => json!({ "result": reply.value }),
            }),
            Err(e) => error(400, &e),
        },
    }
}

fn page(keys: &Keys, path: &str) -> Answer {
    let missing = || (404, "text/plain; charset=utf-8".to_string(), b"Not found".to_vec());
    let Some(root) = &keys.ui else { return missing() };
    let name = unescape(path.trim_start_matches('/'));
    let name = if name.is_empty() { "index.html".to_string() } else { name };
    if !Path::new(&name).components().all(|c| matches!(c, Component::Normal(_))) {
        return missing();
    }
    let (Ok(root), Ok(file)) = (root.canonicalize(), root.join(&name).canonicalize()) else { return missing() };
    if !file.starts_with(&root) {
        return missing();
    }
    let mime = match file.extension().and_then(|e| e.to_str()).unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "json" => "application/json",
        _ => "application/octet-stream",
    };
    std::fs::read(&file).map_or_else(|_| missing(), |b| (200, mime.into(), b))
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_matches_the_standard() {
        for (raw, coded) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
            assert_eq!(super::base64(raw.as_bytes()), coded);
            assert_eq!(super::unbase64(coded), raw.as_bytes());
        }
    }
}
