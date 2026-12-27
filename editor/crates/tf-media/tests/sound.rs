// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

mod common;
use common::*;
use serde_json::json;
use std::sync::Arc;
use tf_core::*;
use tf_media::Library;
use tf_media::audio::mix;

const FPS: Rate = Rate::new(25, 1);

fn setup() -> (tempfile::TempDir, Arc<Library>, Project) {
    let dir = tempfile::tempdir().unwrap();
    let (mono, stereo) = (dir.path().join("mono.wav"), dir.path().join("stereo.wav"));
    beeps(&mono, 6.0, 44100, 1);
    beeps(&stereo, 6.0, 48000, 2);
    let p = project(640, 360, FPS, vec![asset("mono", &mono), asset("stereo", &stereo)]);
    let lib = library(dir.path());
    (dir, lib, p)
}

fn render(lib: &Library, p: &Project, from: i64, len: usize) -> Vec<f32> {
    let sounds = |id: &str| lib.sound(p, id).map(Some);
    mix(p.active(), &sounds, from, len).unwrap().0
}
fn peak(s: &[f32], from: f64, to: f64) -> f32 {
    let i = |t: f64| (t * 48000.0) as usize * 2;
    s[i(from)..i(to).min(s.len())].iter().fold(0.0, |m, v| m.max(v.abs()))
}
fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.02
}

#[test]
fn mono_44k_and_stereo_48k_keep_their_level_and_position() {
    let (_d, lib, p) = setup();
    for id in ["mono", "stereo"] {
        let p = edit(&p, json!([{ "type": "clip.insert", "assetId": id, "start": "0f", "sourceIn": "1s", "duration": "100f" }]));
        let s = render(&lib, &p, 0, 48000 * 5);
        assert!(close(peak(&s, 0.0, 0.1), 0.488), "{id} {}", peak(&s, 0.0, 0.1));
        assert!(peak(&s, 0.11, 0.99) < 0.01 && peak(&s, 1.0, 1.1) > 0.45);
        assert_eq!(peak(&s, 4.0, 5.0), 0.0, "nothing after the clip");
        let first = s.iter().position(|v| v.abs() > 0.05).unwrap() / 2;
        assert!(first < 48, "beep starts within a millisecond, not at sample {first}");
    }
}

#[test]
fn gain_fades_mute_and_solo() {
    let (_d, lib, p) = setup();
    let p = edit(&p, json!([{ "type": "clip.insert", "assetId": "mono", "start": "0f" }, { "type": "clip.insert", "assetId": "stereo", "start": "0f" }]));
    let (a1, a2) = (p.active().tracks[2].clone(), p.active().tracks[3].clone());
    let solo = |ops| render(&lib, &edit(&p, ops), 0, 48000 * 6);
    let mute = json!({ "type": "track.set", "trackId": a2.id, "muted": true });
    let s = solo(json!([mute, { "type": "clip.set", "clipIds": [a1.clips[0].id], "gainDb": -6, "fadeOut": "2s" }]));
    assert!(close(peak(&s, 1.0, 1.1), 0.2446) && peak(&s, 5.0, 5.1) < 0.19 && peak(&s, 5.0, 5.1) > 0.1);
    let s = solo(json!([{ "type": "track.set", "trackId": a1.id, "solo": true }, { "type": "track.set", "trackId": a1.id, "gainDb": -96 }]));
    assert_eq!(peak(&s, 0.0, 6.0), 0.0);
    let both = solo(json!([{ "type": "track.set", "trackId": a1.id, "gainDb": 0 }]));
    assert!(close(peak(&both, 1.0, 1.1), 0.976), "{}", peak(&both, 1.0, 1.1));
}

#[test]
fn ducking_reacts_to_sound_and_not_to_clip_length() {
    let (_d, lib, p) = setup();
    let p = edit(&p, json!([{ "type": "clip.insert", "assetId": "mono", "start": "0f" }, { "type": "clip.insert", "assetId": "stereo", "start": "10f" }]));
    let ids: Vec<String> = p.active().tracks.iter().map(|t| t.id.clone()).collect();
    // Trigger beeps at full seconds, the ducked track 0.4 s later: outside the hold, inside the release.
    let duck = |release: &str| edit(&p, json!([
        { "type": "track.set", "trackId": ids[2], "gainDb": -30 },
        { "type": "audio.duck", "trackId": ids[3], "by": [ids[2]], "amountDb": -20, "thresholdDb": -60, "attack": "0.05s", "release": release },
    ]));
    let quick = render(&lib, &duck("0.1s"), 0, 48000 * 3);
    let slow = render(&lib, &duck("2s"), 0, 48000 * 3);
    assert!(peak(&quick, 1.4, 1.5) > 0.46, "back to full level in the pause: {}", peak(&quick, 1.4, 1.5));
    assert!(peak(&slow, 1.4, 1.5) < 0.12, "still lowered: {}", peak(&slow, 1.4, 1.5));
}

#[test]
fn any_chunk_equals_the_full_pass() {
    let (_d, lib, p) = setup();
    let p = edit(&p, json!([
        { "type": "clip.insert", "assetId": "mono", "start": "0f", "duration": "60f" },
        { "type": "clip.insert", "assetId": "mono", "start": "60f", "duration": "60f", "sourceIn": "3s", "as": "b" },
        { "type": "clip.transition", "clipId": "$b", "duration": "10f" },
        { "type": "clip.insert", "assetId": "stereo", "start": "0f" },
    ]));
    let ids: Vec<String> = p.active().tracks.iter().map(|t| t.id.clone()).collect();
    let p = edit(&p, json!([{ "type": "audio.duck", "trackId": ids[3], "by": [ids[2]], "amountDb": -12 }]));
    let whole = render(&lib, &p, 0, 48000 * 5);
    for (from, len) in [(0, 1000), (12345, 9999), (100_000, 24_000), (115_200, 480), (239_000, 1000)] {
        assert_eq!(render(&lib, &p, from, len), whole[from as usize * 2..(from as usize + len) * 2], "chunk at {from}");
    }
}

#[test]
fn hot_mixes_are_limited_and_reported() {
    let (_d, lib, p) = setup();
    let p = edit(&p, json!([{ "type": "clip.insert", "assetId": "mono", "start": "0f", "as": "m" }, { "type": "clip.set", "clipIds": ["$m"], "gainDb": 12 }]));
    let sounds = |id: &str| lib.sound(&p, id).map(Some);
    let (s, l) = mix(p.active(), &sounds, 0, 48000).unwrap();
    assert!(peak(&s, 0.0, 1.0) <= 1.0 && l.peak > 1.8 && l.over > 100);
}
