// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

#![allow(dead_code)]
use serde_json::{Value, json};
use tf_core::ops::{Outcome, Stamp, Step, apply};
use tf_core::*;

pub const FPS: Rate = Rate::new(24, 1);

pub fn f(n: i64) -> Ticks {
    FPS.frame_start(n)
}

pub fn asset(id: &str, seconds: f64, video: bool, audio: bool) -> Asset {
    Asset {
        id: id.into(),
        kind: if video { AssetKind::Video } else { AssetKind::Audio },
        name: format!("{id}.mp4"),
        path: format!("{id}.mp4"),
        fingerprint: Fingerprint::default(),
        duration: tf_core::time::from_seconds(seconds),
        video: video.then(|| VideoInfo {
            width: 1920,
            height: 1080,
            rate: Rate::new(30, 1),
            vfr: false,
            codec: "h264".into(),
            pix_fmt: "yuv420p".into(),
            alpha: false,
            hdr: false,
        }),
        audio: audio.then(|| AudioInfo { sample_rate: 48000, channels: 2, codec: "aac".into() }),
        origin: None,
    }
}

/// A 24 fps project with a talking clip `cam`, a silent overlay `ovl` and a music bed `mus`.
pub fn project() -> Project {
    let mut p = Project::new("p".into(), "Test", 1920, 1080, FPS);
    p.assets = vec![asset("cam", 60.0, true, true), asset("ovl", 20.0, true, false), asset("mus", 120.0, false, true)];
    p
}

pub fn stamp(author: Author) -> Stamp {
    Stamp { author, at: "2026-12-23T00:00:00Z".into() }
}

pub fn try_run(p: &Project, ops: Value) -> Result<(Project, Outcome)> {
    let steps: Vec<Step> = serde_json::from_value(ops).map_err(|e| CoreError::invalid(e.to_string()))?;
    apply(p, &steps, &stamp(Author::User))
}

pub fn run(p: &Project, ops: Value) -> Project {
    try_run(p, ops).unwrap_or_else(|e| panic!("{e} {:?}", e.details)).0
}

/// `cam` on V1/A1 at 0–240f, then its source from 20 s at 240–480f. Clip ids are returned as (first picture, first sound, second picture).
pub fn cut_project() -> (Project, String, String, String) {
    let (p, o) = try_run(
        &project(),
        json!([
            { "type": "clip.insert", "assetId": "cam", "start": "0f", "duration": "240f" },
            { "type": "clip.insert", "assetId": "cam", "start": "240f", "sourceIn": "20s", "duration": "240f" },
        ]),
    )
    .unwrap();
    (p, o.created[0].ids[0].clone(), o.created[0].ids[1].clone(), o.created[1].ids[0].clone())
}

pub fn spans(p: &Project, track: &str) -> Vec<(i64, i64, f64)> {
    let t = p.active().tracks.iter().find(|t| t.name == track).unwrap();
    t.clips.iter().map(|c| (FPS.frame_at(c.start), FPS.frame_at(c.end()), tf_core::time::to_seconds(c.source_in))).collect()
}
