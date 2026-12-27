// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

#![allow(dead_code)]
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use tf_core::{CoreError, Rate};
use tf_engine::{Caller, Host, Session, dispatch};
use tf_media::os::{Codec, Quality, Spec};
use tf_media::sample;

/// Settings and cache of the tests stay away from the real ones.
pub fn shared() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("tf-engine-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // SAFETY: runs once, before any test code reads the environment.
        unsafe { std::env::set_var("TAKEFOUNDRY_HOME", dir.join("home")) };
        dir.canonicalize().unwrap()
    })
}

/// 8 s of 640x360 at 30 fps with a tone in the odd seconds, 6 s of narration-like sound.
pub fn footage() -> &'static (PathBuf, PathBuf) {
    static F: OnceLock<(PathBuf, PathBuf)> = OnceLock::new();
    F.get_or_init(|| {
        let dir = shared().join("footage");
        std::fs::create_dir_all(&dir).unwrap();
        let (video, sound) = (dir.join("screen.mp4"), dir.join("voice.wav"));
        let spec = Spec { codec: Codec::H264, width: 640, height: 360, rate: Rate::new(30, 1), quality: Quality::Standard, bitrate: None, sound: true, careful: false };
        sample::film(&video, spec, 240, Some(|t| (t as i64 % 2) as f32)).unwrap();
        sample::tone(&sound, 300.0, 6.0).unwrap();
        (video, sound)
    })
}

pub struct Desk {
    pub host: Arc<Host>,
    pub dir: tempfile::TempDir,
}

impl Desk {
    pub fn new() -> Self {
        shared();
        let desk = Self { host: Host::new(false).unwrap(), dir: tempfile::tempdir().unwrap() };
        desk.user("host_create", json!({ "path": desk.project(), "title": "Test", "width": 1280, "height": 720, "rate": { "num": 30, "den": 1 } }));
        desk
    }
    pub fn project(&self) -> PathBuf {
        self.dir.path().canonicalize().unwrap().join("film")
    }
    /// Two clips of footage with linked sound, 0–120f and 120–240f.
    pub fn with_cut() -> Self {
        let d = Self::new();
        let (video, sound) = footage();
        let ids = d.user("media_import", json!({ "paths": [video, sound] }));
        assert_eq!(ids["assets"], json!(["a6", "a7"]));
        d.user("edit_batch", json!({ "expectedRevision": d.revision(), "ops": [
            { "type": "clip.insert", "assetId": "a6", "start": "0f", "duration": "120f" },
            { "type": "clip.insert", "assetId": "a6", "start": "120f", "sourceIn": "4s", "duration": "120f" },
        ] }));
        d
    }
    pub fn session(&self) -> Arc<Session> {
        self.host.session().unwrap()
    }
    pub fn revision(&self) -> u64 {
        self.session().project().revision
    }
    pub fn user(&self, name: &str, args: Value) -> Value {
        dispatch(&self.host, Caller::User, name, args).unwrap_or_else(|e| panic!("{name}: {e} {:?}", e.details)).value
    }
    pub fn agent(&self, name: &str, args: Value) -> Value {
        dispatch(&self.host, Caller::Agent, name, args).unwrap_or_else(|e| panic!("{name}: {e} {:?}", e.details)).value
    }
    pub fn refused(&self, caller: Caller, name: &str, args: Value) -> CoreError {
        dispatch(&self.host, caller, name, args).expect_err(name)
    }
}
