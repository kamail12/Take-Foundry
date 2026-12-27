// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

mod common;
use common::*;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpStream;

fn raw(port: u16, text: String) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.write_all(text.as_bytes()).unwrap();
    let mut out = vec![];
    s.read_to_end(&mut out).unwrap();
    let out = String::from_utf8_lossy(&out).into_owned();
    (out[9..12].parse().unwrap(), out)
}

fn post(port: u16, name: &str, head: &str, body: Value) -> (u16, String) {
    let body = body.to_string();
    raw(port, format!("POST /api/{name} HTTP/1.1\r\n{head}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()))
}

#[test]
fn only_known_callers_get_in() {
    let d = Desk::with_cut();
    let ui = d.dir.path().join("ui");
    std::fs::create_dir(&ui).unwrap();
    std::fs::write(ui.join("index.html"), "<title>ok</title>").unwrap();
    std::fs::write(d.dir.path().join("outside.txt"), "secret").unwrap();
    let served = tf_engine::server::serve(&d.host, 0, Some(ui)).unwrap();
    let (port, user) = (served.port, &served.user_token);
    let agent = tf_engine::host::find_open(&d.project()).unwrap().token;
    let host = format!("Host: 127.0.0.1:{port}\r\n");
    let auth = |t: &str| format!("{host}Authorization: Bearer {t}\r\n");
    assert_eq!(post(port, "project_summary", &host, json!({})).0, 401);
    assert_eq!(post(port, "project_summary", &auth("wrong"), json!({})).0, 401);
    assert_eq!(post(port, "project_summary", &auth(user), json!({})).0, 200);
    // A web page cannot reach the port through a renamed host or from its own origin.
    assert_eq!(post(port, "project_summary", &auth(user).replace("127.0.0.1", "evil.example"), json!({})).0, 403);
    assert_eq!(post(port, "project_summary", &format!("{}Origin: https://evil.example\r\n", auth(user)), json!({})).0, 403);
    assert_eq!(post(port, "project_summary", &format!("{}Origin: http://127.0.0.1:{port}\r\n", auth(user)), json!({})).0, 200);
    // The agent's token does not turn an agent into the user.
    assert_eq!(post(port, "project_summary", &auth(&agent), json!({})).0, 200);
    let (status, text) = post(port, "access_set", &auth(&agent), json!({ "review": false }));
    assert!(status == 400 && text.contains("not_allowed"));
    assert_eq!(post(port, "host_release", &auth(&agent), json!({})).0, 400, "a window does not give the project away");
    let (status, text) = post(port, "clip_split", &auth(user), json!({ "clipId": 5 }));
    assert!(status == 400 && text.contains("invalid_argument"));
    let get = |path: &str, head: &str| raw(port, format!("GET {path} HTTP/1.1\r\n{head}Connection: close\r\n\r\n"));
    let (status, text) = get("/", &host);
    assert!(status == 200 && text.contains("Content-Security-Policy"));
    for path in ["/../outside.txt", "/%2e%2e/outside.txt", "/..%2foutside.txt"] {
        let (status, text) = get(path, &host);
        assert!(status == 404 && !text.contains("secret"), "{path}");
    }
    assert_eq!(get("/blob/frame?frame=0&size=320", &host).0, 401);
    assert_eq!(get("/blob/frame?frame=0&size=320", &auth(user)).0, 200);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for e in std::fs::read_dir(shared().join("home/Settings/open")).unwrap().flatten() {
            assert_eq!(e.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        }
    }
}

#[test]
fn watching_wakes_up_on_change_and_sends_the_project_once() {
    let d = Desk::with_cut();
    let first = d.user("watch", json!({}));
    assert_eq!(first["project"]["revision"], first["revision"]);
    // Let the preparation of the imported media settle.
    let mut last = first;
    while last["media"].as_object().unwrap().values().any(|m| m["state"] != "ready") {
        assert!(!last["media"].to_string().contains("failed"), "{}", last["media"]);
        last = d.user("watch", json!({ "epoch": last["epoch"], "tick": last["tick"], "revision": last["revision"] }));
        assert!(last.get("project").is_none());
    }
    let (host, revision) = (d.host.clone(), d.revision());
    let later = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(200));
        tf_engine::dispatch(&host, tf_engine::Caller::Agent, "clip_split", json!({ "clipId": "c8", "at": "60f", "expectedRevision": revision })).unwrap();
    });
    let began = std::time::Instant::now();
    let news = d.user("watch", json!({ "epoch": last["epoch"], "tick": last["tick"], "revision": last["revision"] }));
    assert!(began.elapsed().as_millis() < 5000);
    assert_eq!((&news["project"]["revision"], &news["undo"]), (&json!(revision + 1), &json!("Split")));
    later.join().unwrap();
}

#[test]
fn playback_and_sound_come_as_raw_data() {
    let d = Desk::with_cut();
    let q = |list: &[(&str, &str)]| list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let blob = |kind: &str, list: &[(&str, &str)]| tf_engine::picture::blob(&d.host, kind, &q(list)).unwrap().1;
    let p = d.user("play", json!({ "from": 10, "size": 640 }));
    let id = p["player"].as_str().unwrap();
    let mut frame = vec![];
    while frame.is_empty() { frame = blob("due", &[("player", id), ("frame", "10")]); }
    assert_eq!(i64::from_le_bytes(frame[..8].try_into().unwrap()), 10);
    assert_eq!((u32::from_le_bytes(frame[8..12].try_into().unwrap()), frame.len()), (640, 16 + 640 * 360 * 4));
    // The still renderer and the player agree.
    assert!(blob("frame", &[("frame", "10"), ("size", "640")]) == frame);
    let sound = blob("pcm", &[("from", "48000"), ("len", "4800")]);
    assert_eq!(sound.len(), 4800 * 8);
    assert!(sound.chunks(4).any(|b| f32::from_le_bytes(b.try_into().unwrap()).abs() > 0.05));
    d.user("stop", json!({}));
    assert_eq!(tf_engine::picture::blob(&d.host, "due", &q(&[("player", id), ("frame", "11")])).unwrap_err().code, "stopped");
}

/// A browser opens several connections at once and keeps them open.
#[test]
fn every_connection_is_answered_while_the_others_stay_open() {
    use std::time::Duration;
    let d = Desk::with_cut();
    let served = tf_engine::server::serve(&d.host, 0, None).unwrap();
    let ask = |s: &mut TcpStream, body: &str| {
        write!(s, "POST /api/ping HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\nContent-Length: {}\r\n\r\n{body}", served.port, served.user_token, body.len()).unwrap();
        let mut got = String::new();
        while !got.ends_with("{\"ok\":true}") {
            let mut part = [0; 1024];
            let n = s.read(&mut part).expect("an answer in time");
            assert!(n > 0, "closed after {got}");
            got.push_str(&String::from_utf8_lossy(&part[..n]));
        }
        assert!(got.starts_with("HTTP/1.1 200"), "{got}");
    };
    for _ in 0..20 {
        let mut open: Vec<TcpStream> = std::thread::scope(|scope| {
            let started: Vec<_> = (0..12).map(|_| scope.spawn(|| {
                let mut s = TcpStream::connect(("127.0.0.1", served.port)).unwrap();
                s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                ask(&mut s, "{}");
                s
            })).collect();
            started.into_iter().map(|t| t.join().unwrap()).collect()
        });
        for s in &mut open {
            ask(s, "{ }");
        }
    }
}
