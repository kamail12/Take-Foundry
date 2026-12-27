// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

mod common;
use common::*;
use serde_json::{Value, json};
use tf_core::*;
use tf_media::audio::mix;
use tf_media::export::{Progress, Request, export};
use tf_media::os::{Codec, Quality};
use tf_media::render::{Canvas, Renderer};

const FPS: Rate = Rate::new(30, 1);
const SIZE: (usize, usize) = (640, 360);

/// Red picture "a", blue picture "b".
fn colours(dir: &std::path::Path) -> Project {
    let (a, b) = (png(dir, "a.png", 64, 36, [240, 0, 0]), png(dir, "b.png", 64, 36, [0, 0, 240]));
    project(640, 360, FPS, vec![asset("a", &a), asset("b", &b)])
}

fn request(p: &Project, out: std::path::PathBuf) -> Request {
    let s = p.active();
    Request {
        sequence_id: s.id.clone(), start: 0, end: s.duration(), out, width: s.width as usize, height: s.height as usize,
        rate: None, codec: Codec::H264, quality: Quality::Standard, bitrate: None, limit: None, overwrite: false,
    }
}

#[test]
fn faster_slower_backwards_and_held_clips_show_the_right_frames() {
    let dir = tempfile::tempdir().unwrap();
    let p = single(640, 360, FPS, &video(dir.path(), "a.mp4", FPS, 150, Film::default()));
    let id = p.active().tracks[0].clips[0].id.clone();
    let mut r = Renderer::new(library(dir.path()), 64, 0).unwrap();
    let mut see = |ops: Value, frames: &[i64]| -> Vec<usize> {
        let q = edit(&p, ops);
        frames.iter().map(|n| read_number(&at(&mut r, &q, *n, SIZE))).collect()
    };
    assert_eq!(see(json!([{ "type": "clip.speed", "clipId": id, "speed": 2 }]), &[0, 1, 30, 74]), [0, 2, 60, 148]);
    assert_eq!(see(json!([{ "type": "clip.speed", "clipId": id, "speed": 0.5 }]), &[0, 1, 2, 3, 200]), [0, 0, 1, 1, 100]);
    assert_eq!(see(json!([{ "type": "clip.speed", "clipId": id, "reverse": true }]), &[0, 1, 2, 3, 80, 149]), [149, 148, 147, 146, 69, 0]);
    let held = json!([{ "type": "clip.freeze", "clipId": id, "at": "40f", "duration": "30f" }]);
    assert_eq!(see(held, &[39, 40, 55, 69, 70, 71]), [39, 40, 40, 40, 40, 41]);
}

#[test]
fn faster_sound_keeps_its_pitch_and_its_place() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("a.wav");
    beeps(&wav, 6.0, 48000, 2);
    let lib = library(dir.path());
    let p = edit(&project(640, 360, FPS, vec![asset("a", &wav)]), json!([{ "type": "clip.insert", "assetId": "a", "start": "0f" }]));
    let id = p.active().tracks[2].clips[0].id.clone();
    for (speed, reverse) in [(2.0, false), (0.5, false), (1.25, false), (1.0, true), (2.0, true)] {
        let q = edit(&p, json!([{ "type": "clip.speed", "clipId": id, "speed": speed, "reverse": reverse }]));
        let len = (6.0 / speed * 48000.0) as usize;
        let sounds = |id: &str| lib.sound(&q, id).map(Some);
        let (s, _) = mix(q.active(), &sounds, 0, len).unwrap();
        let left: Vec<f32> = s.chunks(2).map(|c| c[0]).collect();
        // The beep that starts after two seconds of the source.
        let start = (if reverse { 6.0 - 2.1 } else { 2.0 } / speed * 48000.0) as usize;
        let beep = &left[start + 1000..start + 1000 + (0.05 / speed * 48000.0) as usize];
        let turns = beep.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count() as f64 / 2.0 / (beep.len() as f64 / 48000.0);
        assert!((turns - 1000.0).abs() < 45.0, "{turns:.0} Hz at speed {speed}");
        let loud = |from: f64, to: f64| left[(from * 48000.0) as usize..(to * 48000.0) as usize].iter().fold(0f32, |m, v| m.max(v.abs()));
        let quiet = if reverse { (4.0 / speed + 0.05, 4.8 / speed) } else { (2.0 / speed + 0.1 / speed + 0.05, 2.95 / speed - 0.03) };
        assert!(loud(quiet.0, quiet.1) < 0.02, "silence stays at speed {speed}, {reverse}: {}", loud(quiet.0, quiet.1));
        // Any part alone sounds like the same part of the whole.
        let part = mix(q.active(), &sounds, 50_000, 7_000).unwrap().0;
        assert!(part == s[100_000..114_000], "speed {speed}");
    }
}

#[test]
fn keyframes_move_the_picture_between_frames() {
    let dir = tempfile::tempdir().unwrap();
    let p = edit(&colours(dir.path()), json!([
        { "type": "clip.insert", "assetId": "a", "start": "0f", "duration": "31f", "as": "a" },
        { "type": "clip.set", "clipIds": ["$a"], "transform": { "scale": 0.25 } },
        { "type": "clip.keys", "clipId": "$a", "property": "x", "keys": [{ "at": "0f", "value": -0.25, "ease": "linear" }, { "at": "30f", "value": 0.25 }] },
        { "type": "clip.keys", "clipId": "$a", "property": "opacity", "keys": [{ "at": "0f", "value": 0.0, "ease": "hold" }, { "at": "10f", "value": 1.0 }] },
    ]));
    let mut r = renderer(dir.path());
    let c = at(&mut r, &p, 5, SIZE);
    assert_eq!(px(&c, 0.33, 0.5), [0, 0, 0]);
    let middle = at(&mut r, &p, 15, SIZE);
    assert!(near(px(&middle, 0.5, 0.5), [240, 0, 0]) && px(&middle, 0.3, 0.5) == [0, 0, 0] && px(&middle, 0.7, 0.5) == [0, 0, 0]);
    assert!(near(px(&at(&mut r, &p, 30, SIZE), 0.75, 0.5), [240, 0, 0]));
    // An open shutter smears the edge along the way and nowhere else.
    let id = p.active().tracks[0].clips[0].id.clone();
    let q = edit(&p, json!([{ "type": "clip.set", "clipIds": [id], "motionBlur": 1.0 }]));
    let c = at(&mut r, &q, 15, SIZE);
    let edge = px(&c, 0.375, 0.5)[0];
    assert!((40..200).contains(&edge) && px(&c, 0.5, 0.5)[0] > 235 && px(&c, 0.5, 0.36)[0] < 10, "{edge}");
}

#[test]
fn a_camera_moves_everything_below_it_and_nothing_above() {
    let dir = tempfile::tempdir().unwrap();
    let p = edit(&colours(dir.path()), json!([
        { "type": "clip.insert", "assetId": "a", "start": "0f", "duration": "30f", "as": "a" },
        { "type": "clip.set", "clipIds": ["$a"], "transform": { "scale": 0.2, "x": 0.25, "y": 0.25 } },
        { "type": "camera.add", "start": "0f", "duration": "30f", "as": "k" },
        { "type": "clip.set", "clipIds": ["$k"], "transform": { "scale": 2, "x": -0.5, "y": -0.5 } },
        { "type": "solid.add", "start": "0f", "duration": "30f", "solid": { "color": "#00FF00" }, "as": "s" },
        { "type": "clip.set", "clipIds": ["$s"], "transform": { "scale": 0.1, "x": -0.4 } },
    ]));
    let c = at(&mut renderer(dir.path()), &p, 0, SIZE);
    assert!(near(px(&c, 0.5, 0.5), [240, 0, 0]) && near(px(&c, 0.68, 0.68), [240, 0, 0]), "{:?}", px(&c, 0.5, 0.5));
    assert!(px(&c, 0.27, 0.5) == [0, 0, 0] && near(px(&c, 0.1, 0.5), [0, 255, 0]), "{:?}", px(&c, 0.1, 0.5));
}

#[test]
fn looks_masks_keys_and_blends() {
    let dir = tempfile::tempdir().unwrap();
    let p = colours(dir.path());
    let above = p.active().tracks[1].id.clone();
    let base = edit(&p, json!([
        { "type": "clip.insert", "assetId": "b", "start": "0f", "duration": "30f" },
        { "type": "clip.insert", "assetId": "a", "start": "0f", "duration": "30f", "trackId": above },
    ]));
    let id = base.active().tracks[1].clips[0].id.clone();
    let mut r = renderer(dir.path());
    let mut with = |fields: Value| -> Canvas {
        let mut op = json!({ "type": "clip.set", "clipIds": [id] });
        op.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
        at(&mut r, &edit(&base, json!([op])), 0, SIZE)
    };
    let grey = px(&with(json!({ "look": { "saturation": -1 } })), 0.5, 0.5);
    assert!(near(grey, [51, 51, 51]), "{grey:?}");
    assert!(px(&with(json!({ "look": { "exposure": -1 } })), 0.5, 0.5)[0] < 190);
    let hole = with(json!({ "mask": { "shape": "ellipse", "w": 0.5, "h": 0.5 } }));
    assert!(near(px(&hole, 0.5, 0.5), [240, 0, 0]) && near(px(&hole, 0.1, 0.5), [0, 0, 240]));
    let hole = with(json!({ "mask": { "shape": "rectangle", "w": 0.5, "h": 0.5, "invert": true } }));
    assert!(near(px(&hole, 0.5, 0.5), [0, 0, 240]) && near(px(&hole, 0.1, 0.5), [240, 0, 0]));
    assert!(near(px(&with(json!({ "key": { "color": "#F00000" } })), 0.5, 0.5), [0, 0, 240]));
    assert!(near(px(&with(json!({ "key": { "color": "#00F000" } })), 0.5, 0.5), [240, 0, 0]));
    for (blend, want) in [("multiply", [0, 0, 0]), ("screen", [240, 0, 240]), ("add", [240, 0, 240]), ("lighten", [240, 0, 240]), ("darken", [0, 0, 0]), ("difference", [240, 0, 240])] {
        let got = px(&with(json!({ "blend": blend })), 0.5, 0.5);
        assert!(near(got, want), "{blend}: {got:?}");
    }
    // Soft edges of an effect stay inside a picture that fills the canvas.
    let soft = with(json!({ "look": { "blur": 1 } }));
    assert!(near(px(&soft, 0.001, 0.001), [240, 0, 0]) && near(px(&soft, 0.5, 0.5), [240, 0, 0]));
    let round = with(json!({ "look": { "radius": 1, "blur": 0.2 }, "transform": { "scale": 0.5 } }));
    assert!(near(px(&round, 0.255, 0.27), [0, 0, 240]) && near(px(&round, 0.5, 0.5), [240, 0, 0]));
}

#[test]
fn every_transition_begins_with_the_old_and_ends_with_the_new_picture() {
    let dir = tempfile::tempdir().unwrap();
    let base = edit(&colours(dir.path()), json!([
        { "type": "clip.insert", "assetId": "a", "start": "0f", "duration": "30f" },
        { "type": "clip.insert", "assetId": "b", "start": "30f", "duration": "30f" },
    ]));
    let id = base.active().tracks[0].clips[1].id.clone();
    let mut r = renderer(dir.path());
    for kind in ["dissolve", "dip", "wipe", "slide", "push", "iris", "zoom", "whip", "spin", "blur", "flash", "glitch", "pixelate"] {
        for direction in ["left", "right", "up", "down"] {
            let p = edit(&base, json!([{ "type": "clip.transition", "clipId": id, "duration": "20f", "kind": kind, "direction": direction, "ease": "linear" }]));
            let mut see = |n| at(&mut r, &p, n, SIZE);
            let (first, last) = (see(20), see(39));
            assert!(px(&first, 0.5, 0.5)[0] > 200 && px(&first, 0.5, 0.5)[2] < 40, "{kind} {direction} begins with {:?}", px(&first, 0.5, 0.5));
            assert!(px(&last, 0.5, 0.5)[2] > 190 && px(&last, 0.5, 0.5)[0] < 50, "{kind} {direction} ends with {:?}", px(&last, 0.5, 0.5));
            assert!(near(px(&see(19), 0.1, 0.1), [240, 0, 0]) && near(px(&see(40), 0.1, 0.1), [0, 0, 240]));
            if ["wipe", "slide", "push"].contains(&kind) {
                let half = see(30);
                let (new, old) = match direction { "left" => ((0.9, 0.5), (0.1, 0.5)), "right" => ((0.1, 0.5), (0.9, 0.5)), "up" => ((0.5, 0.9), (0.5, 0.1)), _ => ((0.5, 0.1), (0.5, 0.9)) };
                assert!(near(px(&half, new.0, new.1), [0, 0, 240]) && near(px(&half, old.0, old.1), [240, 0, 0]), "{kind} {direction}");
            }
        }
    }
}

#[test]
fn untouched_film_reaches_the_encoder_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let p = single(640, 360, FPS, &video(dir.path(), "a.mp4", FPS, 60, Film::default()));
    let lib = library(dir.path());
    let q = edit(&p, json!([{ "type": "text.add", "text": "Tytuł", "start": "30f", "duration": "10f" }]));
    let report = export(&lib, &q, &request(&q, dir.path().join("b.mp4")), &Progress::default()).unwrap();
    assert_eq!((report.frames, report.untouched), (60, 50));
}

#[test]
fn a_higher_rate_shows_movement_between_the_frames_of_the_sequence() {
    let dir = tempfile::tempdir().unwrap();
    let p = edit(&colours(dir.path()), json!([
        { "type": "clip.insert", "assetId": "a", "start": "0f", "duration": "30f", "as": "a" },
        { "type": "clip.set", "clipIds": ["$a"], "transform": { "scale": 0.2 } },
        { "type": "clip.keys", "clipId": "$a", "property": "x", "keys": [{ "at": "0f", "value": -0.4, "ease": "linear" }, { "at": "30f", "value": 0.4 }] },
    ]));
    for (rate, codec) in [(120, Codec::Hevc), (60, Codec::Hevc10), (24, Codec::ProRes422)] {
        let out = dir.path().join(format!("{rate}.{}", codec.extension()));
        let r = Request { rate: Some(Rate::new(rate, 1)), codec, ..request(&p, out.clone()) };
        let report = export(&library(dir.path()), &p, &r, &Progress::default()).unwrap();
        assert_eq!((report.frames, report.fps), (rate as i64, rate as f64));
        let q = single(640, 360, Rate::new(rate, 1), &out);
        let v = q.assets[0].video.clone().unwrap();
        assert_eq!((v.rate, v.vfr), (Rate::new(rate, 1), false));
        let mut r = renderer(dir.path());
        let centre = |c: &Canvas| {
            let row = &c.data[180 * 640 * 4..181 * 640 * 4];
            let lit: Vec<usize> = row.chunks(4).enumerate().filter(|(_, p)| p[0] > 120).map(|(x, _)| x).collect();
            lit.iter().sum::<usize>() as f64 / lit.len() as f64
        };
        for n in [1, rate as i64 / 2, rate as i64 / 2 + 1] {
            let want = 640.0 * (0.1 + 0.8 * n as f64 / rate as f64);
            let got = centre(&at(&mut r, &q, n, SIZE));
            assert!((got - want).abs() < 2.0, "frame {n} at {rate}: {got:.1} instead of {want:.1}");
        }
    }
}

#[test]
fn a_transparent_film_goes_out_and_comes_back() {
    let dir = tempfile::tempdir().unwrap();
    let p = edit(&colours(dir.path()), json!([
        { "type": "clip.insert", "assetId": "a", "start": "0f", "duration": "10f", "as": "a" },
        { "type": "clip.set", "clipIds": ["$a"], "transform": { "scale": 0.5 }, "opacity": 0.5 },
    ]));
    let out = dir.path().join("alpha.mov");
    export(&library(dir.path()), &p, &Request { codec: Codec::ProRes4444, ..request(&p, out.clone()) }, &Progress::default()).unwrap();
    let film = asset("f", &out);
    assert!(film.video.as_ref().unwrap().alpha, "{:?}", film.video);
    let mut q = colours(dir.path());
    q.assets.push(film);
    let q = edit(&q, json!([
        { "type": "clip.insert", "assetId": "b", "start": "0f", "duration": "10f" },
        { "type": "clip.insert", "assetId": "f", "start": "0f", "trackId": q.active().tracks[1].id },
    ]));
    let c = at(&mut renderer(dir.path()), &q, 3, SIZE);
    assert!(near(px(&c, 0.1, 0.1), [0, 0, 240]), "{:?}", px(&c, 0.1, 0.1));
    assert!(near(px(&c, 0.5, 0.5), [120, 0, 120]), "{:?}", px(&c, 0.5, 0.5));
}

#[test]
fn four_k_upright_at_high_rate() {
    let dir = tempfile::tempdir().unwrap();
    let p = edit(&project(2160, 3840, FPS, vec![]), json!([
        { "type": "text.add", "text": "4K", "start": "0f", "duration": "12f", "style": { "size": 0.2 } },
    ]));
    for codec in [Codec::Hevc, Codec::H264] {
        let out = dir.path().join(format!("4k-{}.mp4", codec.label()));
        let r = Request { rate: Some(Rate::new(120, 1)), codec, ..request(&p, out) };
        let report = export(&library(dir.path()), &p, &r, &Progress::default());
        match report {
            Ok(r) => assert_eq!((r.width, r.height, r.frames), (2160, 3840, 48)),
            Err(e) => panic!("{} {e}", codec.label()),
        }
    }
}
