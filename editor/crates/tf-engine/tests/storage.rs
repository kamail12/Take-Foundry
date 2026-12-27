// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Everything the program keeps lies in one folder, and it can move.
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tf_engine::storage::{Place, place};
use tf_engine::{Caller, Host, dispatch};

fn files(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.path().is_dir() { out.extend(files(&e.path())) } else { out.push(e.path()) }
    }
    out
}

fn user(h: &Arc<Host>, name: &str, args: Value) -> Value {
    dispatch(h, Caller::User, name, args).unwrap_or_else(|e| panic!("{name}: {e}")).value
}

/// One test, because the place of the folder belongs to the whole process.
#[test]
fn one_folder_holds_everything_and_can_be_changed() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    // SAFETY: the only test of this process, nothing else reads the environment yet.
    unsafe {
        std::env::set_var("HOME", base.join("person"));
        std::env::set_var("TAKEFOUNDRY_POINTER", base.join("person/location.txt"));
        std::env::remove_var("TAKEFOUNDRY_HOME");
    }
    std::fs::create_dir_all(base.join("person")).unwrap();
    let h = Host::new(false).unwrap();
    assert!(matches!(place(), Place::Unset { .. }));
    let new = json!({ "title": "Mój film: wersja/1", "width": 640, "height": 360, "rate": { "num": 30, "den": 1 } });
    let refused = dispatch(&h, Caller::User, "host_create", new.clone()).unwrap_err();
    assert_eq!(refused.code, "no_storage", "nothing is written before a folder is chosen");
    assert_eq!(files(&base), Vec::<PathBuf>::new());

    // A folder with other things in it gets one folder inside, an empty one is used as it is.
    std::fs::create_dir(base.join("disk")).unwrap();
    std::fs::write(base.join("disk/holiday.txt"), "mine").unwrap();
    let first = PathBuf::from(user(&h, "storage_set", json!({ "path": base.join("disk") }))["path"].as_str().unwrap());
    assert_eq!(first, base.join("disk/TakeFoundry"));
    user(&h, "host_create", new.clone());
    let made = h.session().unwrap().dir().to_path_buf();
    assert_eq!(made, first.join("Projects/Mój film_ wersja_1"));
    tf_media::sample::tone(&base.join("disk/voice.wav"), 300.0, 1.0).unwrap();
    user(&h, "settings_set", json!({ "copyMedia": true, "ui": { "language": "pl" } }));
    user(&h, "media_import", json!({ "paths": [base.join("disk/voice.wav")] }));
    assert_eq!(h.session().unwrap().project().assets[0].path, "media/voice.wav");
    user(&h, "access_set", json!({ "allow": base.join("disk") }));
    user(&h, "project_save", json!({}));
    let id = h.session().unwrap().project().id.clone();
    user(&h, "host_create", new);
    assert_eq!(h.session().unwrap().dir().file_name().unwrap(), "Mój film_ wersja_1 2");
    while h.session().unwrap().state().prep.values().any(|p| !matches!(p, tf_engine::jobs::Prep::Ready)) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let outside: Vec<PathBuf> = files(&base).into_iter().filter(|f| !f.starts_with(&first)).collect();
    assert_eq!(outside.len(), 3, "besides the footage only one line of text lies outside: {outside:?}");

    // Everything moves along, the open project included.
    std::fs::create_dir(base.join("fast")).unwrap();
    user(&h, "storage_set", json!({ "path": base.join("fast"), "bring": true }));
    let second = base.join("fast");
    assert!(!first.exists() && base.join("disk/holiday.txt").is_file());
    assert_eq!(h.session().unwrap().dir(), second.join("Projects/Mój film_ wersja_1 2"));
    user(&h, "host_open", json!({ "path": second.join("Projects/Mój film_ wersja_1") }));
    assert_eq!(h.session().unwrap().project().id, id);
    let info = user(&h, "app_info", json!({}));
    assert_eq!((&info["ui"]["language"], &info["copyMedia"]), (&json!("pl"), &json!(true)));
    assert!(info["recent"].as_array().unwrap().iter().all(|r| r["path"].as_str().unwrap().starts_with(second.to_str().unwrap())));
    let grant = tf_engine::access::grant(h.session().unwrap().dir());
    assert_eq!(grant.roots, [base.join("disk")]);
    let usage = user(&h, "storage_info", json!({}));
    assert!(usage["projects"].as_u64().unwrap() > 0 && usage["free"].as_u64().unwrap() > 0 && usage["largest"].as_array().unwrap().len() == 2, "{usage}");
    assert_eq!(dispatch(&h, Caller::User, "storage_set", json!({ "path": second.join("Projects"), "bring": true })).unwrap_err().code, "invalid_argument");
    assert_eq!(h.session().unwrap().project().id, id, "a refused move leaves the project open");

    // A disk that is not there is reported. Nothing is written to another place instead.
    h.close().unwrap();
    std::fs::rename(&second, base.join("unplugged")).unwrap();
    assert_eq!(place(), Place::Missing { path: second.clone() });
    let e = dispatch(&h, Caller::User, "host_create", json!({ "title": "x", "width": 640, "height": 360, "rate": { "num": 30, "den": 1 } })).unwrap_err();
    assert!(e.code == "storage_missing" && !second.exists());
    std::fs::rename(base.join("unplugged"), &second).unwrap();
    assert!(matches!(place(), Place::Ready { .. }));
}
