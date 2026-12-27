// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Drives the real binary the way an agent does: JSON-RPC over standard input and output.
use serde_json::json;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use tf_media::os::{Codec, Quality, Spec};

mod common;
use common::*;

fn desk() -> (tempfile::TempDir, PathBuf, String) {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let film = dir.path().join("film").to_string_lossy().into_owned();
    let clip = dir.path().join("clip.mp4");
    let spec = Spec { codec: Codec::H264, width: 640, height: 360, rate: tf_core::Rate::new(30, 1), quality: Quality::Standard, bitrate: None, sound: true, careful: false };
    tf_media::sample::film(&clip, spec, 300, Some(|_| 1.0)).unwrap();
    cli(&home, &["new", &film, "--size", "640x360", "--fps", "30"]);
    cli(&home, &["add", &film, clip.to_str().unwrap()]);
    (dir, home, film)
}

#[test]
fn an_agent_edits_a_project_without_a_window() {
    let (_dir, home, film) = desk();
    let mut a = Agent::start(&home, &["--project", &film]);
    let tools = a.ask("tools/list", json!({}));
    let names: Vec<&str> = tools["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    for n in ["project_summary", "selection_get", "timeline_range", "transcript_range", "transcript_search", "media_search", "clip_split", "clip_trim", "clip_move", "caption_add", "audio_gain", "audio_duck", "edit_batch", "edit_preview", "edit_commit", "edit_reject", "undo", "redo", "preview_frame", "render_range", "export_start", "export_status", "export_cancel", "annotation_list", "annotation_get", "annotation_add", "annotation_resolve"] {
        assert!(names.contains(&n), "{n}");
    }
    assert!(!names.contains(&"shot_approve") && !names.contains(&"access_set"));
    assert!(!tools.to_string().contains("$ref"), "schemas are self-contained");
    let r = a.tool("project_summary", json!({}))["revision"].clone();
    let done = a.tool("edit_batch", json!({ "expectedRevision": r, "label": "Rough cut", "ops": [
        { "type": "clip.insert", "assetId": "a6", "start": "0f", "as": "clip" },
        { "type": "clip.split", "clipId": "$clip", "at": "4s", "as": "rest" },
        { "type": "clip.trim", "clipId": "$rest", "start": "6s", "ripple": "all" },
        { "type": "clip.set", "clipIds": ["$clip.1"], "fadeIn": "15f" },
        { "type": "caption.add", "start": "0f", "end": "45f", "text": "Zaczynamy" },
    ] }));
    let lines = a.tool("timeline_range", json!({}));
    assert_eq!(lines["range"], json!(["0f", "240f"]), "{lines}");
    let stale = a.fails("clip_split", json!({ "clipId": "c8", "at": "10f", "expectedRevision": r }));
    assert_eq!((&stale["code"], &stale["details"]["current"]), (&json!("conflict"), &done["revision"]));
    let bad = a.fails("edit_batch", json!({ "expectedRevision": done["revision"], "ops": [{ "type": "clip.explode" }] }));
    assert_eq!(bad["code"], json!("invalid_argument"));
    assert_eq!(a.fails("shot_approve", json!({ "shotId": "a" }))["code"], json!("not_allowed"));
    let job = a.tool("export_start", json!({ "name": "agent cut" }));
    let r = (0..5).map(|_| a.tool("export_status", json!({ "id": job["id"], "wait": 30 }))).find(|r| r["state"] != "running").expect("the export ends");
    assert_eq!((&r["state"], &r["report"]["frames"]), (&json!("done"), &json!(240)));
    assert!(Path::new(r["report"]["file"].as_str().unwrap()).starts_with(Path::new(&film).canonicalize().unwrap()));
    let note = a.tool("annotation_add", json!({ "text": "Sprawdź przejście", "at": "120f" }));
    a.tool("show", json!({ "start": "30f" }));
    assert_eq!(a.tool("selection_get", json!({}))["playhead"]["frame"], json!("30f"));
    assert_eq!(a.fails("show", json!({}))["code"], json!("invalid_argument"), "nothing to show is not a success");
    assert_eq!(a.ask("nonsense", json!({})), json!(null));
    a.leave();
    // Everything was saved, and the command line sees the same project.
    let v = cli(&home, &["annotation_list", "--project", &film]);
    assert_eq!((&v["revision"], &v["annotations"][0]["now"]["sourceTime"]), (&note["revision"], &json!("6s")));
}

#[test]
fn a_window_takes_the_project_over_and_the_agent_follows() {
    let (_dir, home, film) = desk();
    let mut a = Agent::start(&home, &["--project", &film]);
    a.tool("annotation_add", json!({ "text": "Before", "at": "0f" }));
    // `serve` is a window as far as other processes are concerned.
    let mut window = Command::new(BIN).args(["serve", &film]).env("TAKEFOUNDRY_HOME", &home).stdout(Stdio::piped()).spawn().unwrap();
    let mut url = String::new();
    BufReader::new(window.stdout.take().unwrap()).read_line(&mut url).unwrap();
    assert!(url.starts_with("http://127.0.0.1:"), "{url}");
    assert_eq!(a.tool("annotation_list", json!({}))["total"], json!(1));
    a.tool("annotation_add", json!({ "text": "After", "at": "1f" }));
    // An agent without a project joins the open window.
    let mut b = Agent::start(&home, &[]);
    assert_eq!(b.tool("annotation_list", json!({}))["total"], json!(2));
    window.kill().unwrap();
    window.wait().unwrap();
    assert_eq!(b.fails("project_summary", json!({}))["code"], json!("no_project"));
    // The first agent opens the project itself again and finds the unsaved work.
    assert_eq!(a.tool("annotation_list", json!({}))["total"], json!(2));
    a.leave();
    b.leave();
}

/// The first command holds the project, the others work through it. None may lose its answer when
/// the first one is done.
#[test]
fn commands_at_the_same_time_share_a_project() {
    let (_dir, home, film) = desk();
    std::thread::scope(|s| {
        for n in 0..8 {
            let (home, film) = (&home, &film);
            s.spawn(move || {
                for m in 0..4 {
                    let v = cli(home, &["annotation_add", &json!({ "text": format!("{n}.{m}"), "at": "0f" }).to_string(), "--project", film]);
                    assert!(v["error"].is_null() && v["revision"].is_number(), "{v}");
                }
            });
        }
    });
    let v = cli(&home, &["annotation_list", r#"{"limit":100}"#, "--project", &film]);
    assert_eq!(v["total"], json!(32), "every note is there once: {v}");
}

/// "Make the film small enough for mail and check it", with nothing but tools.
#[test]
fn an_agent_makes_a_film_fit_and_looks_at_it() {
    let (_dir, home, film) = desk();
    let mut a = Agent::start(&home, &["--project", &film]);
    let r = a.tool("project_summary", json!({}))["revision"].clone();
    a.tool("edit_batch", json!({ "expectedRevision": r, "ops": [{ "type": "clip.insert", "assetId": "a6" }] }));
    a.tool("export_start", json!({ "name": "film", "bitrate": 20 }));
    let v = a.tool("export_status", json!({ "wait": 30 }));
    let bytes = v["exports"][0]["report"]["bytes"].as_u64().unwrap();
    let half = bytes as f64 / 2e6;
    a.tool("film_compress", json!({ "file": "film.mp4", "maxMb": half, "name": "small" }));
    let v = a.tool("export_status", json!({ "wait": 30 }))["exports"][0].clone();
    assert_eq!((&v["state"], &v["report"]["frames"]), (&json!("done"), &json!(300)), "{v}");
    assert!(v["report"]["bytes"].as_u64().unwrap() <= bytes / 2 && v["report"]["likeness"]["verdict"].is_string(), "{v}");
    let r = a.ask("tools/call", json!({ "name": "preview_frame", "arguments": { "file": "small.mp4", "every": "1s" } }));
    let content = r["content"].as_array().unwrap();
    assert!(content[0]["text"].as_str().unwrap().contains("\"270f\"") && content[1]["type"] == "image", "{}", content[0]);
    a.leave();
}

/// Fills the timeline and starts an export that takes a while.
fn long_export(a: &mut Agent, name: &str) -> PathBuf {
    let r = a.tool("project_summary", json!({}))["revision"].clone();
    a.tool("edit_batch", json!({ "expectedRevision": r, "ops": [{ "type": "clip.insert", "assetId": "a6", "start": "0f" }] }));
    let v = a.tool("export_start", json!({ "name": name, "resolution": 2160, "fps": 60 }));
    let v = a.tool("export_status", json!({ "id": v["id"] }));
    assert!(v["state"] == "queued" || v["state"] == "running", "{v}");
    let file = PathBuf::from(v["file"].as_str().unwrap());
    assert!(!file.exists());
    file
}

fn appears(file: &Path) {
    let began = Instant::now();
    while !file.exists() {
        assert!(began.elapsed().as_secs() < 90, "{} was never finished", file.display());
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn an_export_outlives_the_agent_that_was_killed() {
    let (_dir, home, film) = desk();
    let mut a = Agent::start(&home, &["--project", &film]);
    let file = long_export(&mut a, "after me");
    a.killed();
    // The next conversation finds it while it runs, or among those that ended before.
    let mut b = Agent::start(&home, &["--project", &film]);
    let v = b.tool("export_status", json!({ "wait": 30 }));
    let all = [v["exports"].as_array().unwrap().clone(), v["earlier"].as_array().unwrap().clone()].concat();
    assert!(all.iter().any(|e| Path::new(e["file"].as_str().unwrap()) == file), "{v}");
    appears(&file);
    let v = b.tool("export_status", json!({}));
    assert!(v.to_string().contains("\"done\""), "{v}");
    b.leave();
}

#[test]
fn an_agent_that_leaves_lets_its_export_finish() {
    let (_dir, home, film) = desk();
    let mut a = Agent::start(&home, &["--project", &film]);
    let file = long_export(&mut a, "goodbye");
    a.leave();
    assert!(file.exists());
}

#[test]
fn an_export_goes_on_when_a_window_takes_the_project() {
    let (_dir, home, film) = desk();
    let mut a = Agent::start(&home, &["--project", &film]);
    let file = long_export(&mut a, "handed over");
    let mut window = Command::new(BIN).args(["serve", &film]).env("TAKEFOUNDRY_HOME", &home).stdout(Stdio::piped()).spawn().unwrap();
    let mut url = String::new();
    BufReader::new(window.stdout.take().unwrap()).read_line(&mut url).unwrap();
    assert!(url.starts_with("http://127.0.0.1:"), "{url}");
    a.tool("annotation_add", json!({ "text": "Into the window", "at": "0f" }));
    a.leave();
    assert!(file.exists(), "leaving waits for the export that stayed behind");
    window.kill().unwrap();
    window.wait().unwrap();
}

#[test]
fn a_single_command_answers_when_the_film_is_there() {
    let (_dir, home, film) = desk();
    let r = cli(&home, &["project_summary", "--project", &film])["revision"].clone();
    cli(&home, &["edit_batch", &json!({ "expectedRevision": r, "ops": [{ "type": "clip.insert", "assetId": "a6" }] }).to_string(), "--project", &film]);
    let v = cli(&home, &["export_start", r#"{"name":"one command"}"#, "--project", &film]);
    assert_eq!((&v["state"], &v["report"]["frames"]), (&json!("done"), &json!(300)), "{v}");
    assert!(Path::new(v["file"].as_str().unwrap()).exists());
}

#[test]
fn an_agent_waits_for_a_window_that_is_still_starting() {
    let (_dir, home, film) = desk();
    // A starting window holds the project before it can be reached.
    let starting = std::fs::File::options().append(true).create(true).open(Path::new(&film).join(".lock")).unwrap();
    starting.lock().unwrap();
    let mut a = Agent::start(&home, &["--project", &film]);
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(600));
        drop(starting);
    });
    assert_eq!(a.tool("project_summary", json!({}))["sequence"]["size"], json!("640x360"));
    release.join().unwrap();
    a.leave();
}

#[test]
fn an_agent_starts_from_nothing_and_changes_projects() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let mut a = Agent::start(&home, &[]);
    assert_eq!(a.tool("project_list", json!({}))["projects"], json!([]));
    let e = a.fails("project_summary", json!({}));
    assert!(e["code"] == "no_project" && e["message"].as_str().unwrap().contains("project_create"), "{e}");
    assert!(a.tool("edit_help", json!({ "types": ["clip.swap"] })).to_string().contains("clip.swap"), "help needs no project");
    let one = a.tool("project_create", json!({ "title": "Pierwszy", "width": 1080, "height": 1920, "fps": 29.97 }));
    let v = a.tool("project_summary", json!({}));
    assert!(v.to_string().contains("1080x1920") && v.to_string().contains("30000/1001"), "{v}");
    a.tool("caption_add", json!({ "start": "0f", "end": "30f", "text": "Raz", "expectedRevision": one["revision"] }));
    a.tool("project_create", json!({ "title": "Drugi" }));
    let list = a.tool("project_list", json!({}));
    let names: Vec<&str> = list["projects"].as_array().unwrap().iter().map(|p| p["project"].as_str().unwrap()).collect();
    assert!(names.len() == 2 && names.contains(&"Pierwszy") && names.contains(&"Drugi"), "{list}");
    assert_eq!(list["projects"].as_array().unwrap().iter().find(|p| p["open"] == true).unwrap()["title"], "Drugi");
    a.tool("project_open", json!({ "project": "Pierwszy" }));
    assert!(a.tool("timeline_range", json!({})).to_string().contains("Raz"));

    // Nothing outside the folder for projects, and no way around it.
    let other = dir.path().join("other");
    cli(&home, &["new", other.to_str().unwrap()]);
    for name in [other.to_str().unwrap(), "../../other", "..", ""] {
        let code = a.fails("project_open", json!({ "project": name }))["code"].clone();
        assert!(code == "not_allowed" || code == "not_found", "{name}: {code}");
    }
    a.tool("project_summary", json!({}));

    // A second assistant may ask for a project the first one holds.
    let mut b = Agent::start(&home, &[]);
    assert!(b.tool("timeline_range", json!({})).to_string().contains("Raz"));
    b.tool("project_open", json!({ "project": "Pierwszy" }));
    assert!(b.tool("timeline_range", json!({})).to_string().contains("Raz"));
    b.leave();
    a.leave();
    assert!(cli(&home, &["timeline_range", "--project", "Pierwszy"]).to_string().contains("Raz"));
}

#[test]
fn an_agent_finds_media_that_moved() {
    let (dir, home, film) = desk();
    let film = Path::new(&film).canonicalize().unwrap();
    std::fs::create_dir(film.join("footage")).unwrap();
    std::fs::rename(dir.path().join("clip.mp4"), film.join("footage/moved.mp4")).unwrap();
    let mut a = Agent::start(&home, &["--project", film.to_str().unwrap()]);
    assert_eq!(a.fails("media_find_missing", json!({ "path": dir.path() }))["code"], "not_allowed");
    assert_eq!(a.tool("media_find_missing", json!({ "path": "footage" }))["found"], json!(["a6"]));
    assert_eq!(a.fails("media_relink", json!({ "assetId": "a6", "path": &home }))["code"], "not_allowed");
    a.tool("media_relink", json!({ "assetId": "a6", "path": "footage/moved.mp4" }));
    assert_eq!(a.tool("media_collect", json!({}))["copied"], 0);
    a.tool("project_save", json!({}));
    assert_eq!(a.tool("settings_set", json!({ "cacheLimit": 300 }))["cacheLimit"], 300);
    assert!(a.tool("storage_clear", json!({}))["freed"].is_u64());
    a.leave();
}
