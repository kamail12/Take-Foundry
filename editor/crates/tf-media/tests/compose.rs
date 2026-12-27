// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

mod common;
use common::*;
use serde_json::json;
use tf_core::*;
use tf_media::render::{Canvas, Options, preview_size};

#[test]
fn overlays_land_where_the_transform_says_at_every_size() {
    let dir = tempfile::tempdir().unwrap();
    let red = asset("red", &png(dir.path(), "red.png", 320, 180, [220, 30, 30]));
    let green = asset("green", &png(dir.path(), "green.png", 100, 100, [20, 200, 40]));
    let p = project(1920, 1080, Rate::new(30, 1), vec![red, green]);
    let v2 = p.active().tracks[1].id.clone();
    let p = edit(&p, json!([
        { "type": "clip.insert", "assetId": "red", "start": "0f", "duration": "30f" },
        { "type": "clip.insert", "assetId": "green", "start": "0f", "duration": "30f", "trackId": v2, "as": "g" },
        { "type": "clip.set", "clipIds": ["$g"], "transform": { "scale": 0.25, "x": 0.3, "y": -0.3 } },
    ]));
    let mut r = renderer(dir.path());
    for size in [(1920, 1080), (960, 540), (640, 360)] {
        let c = at(&mut r, &p, 0, size);
        assert!(near(px(&c, 0.8, 0.2), [20, 200, 40]), "{size:?} {:?}", px(&c, 0.8, 0.2));
        assert!(near(px(&c, 0.5, 0.5), [220, 30, 30]) && near(px(&c, 0.8, 0.4), [220, 30, 30]));
    }
}

#[test]
fn crop_rotation_and_opacity() {
    let dir = tempfile::tempdir().unwrap();
    let blue = asset("blue", &png(dir.path(), "blue.png", 200, 100, [30, 60, 240]));
    let half = asset("half", &png(dir.path(), "half.png", 200, 200, [255, 255, 255]));
    let p = project(1000, 1000, Rate::new(30, 1), vec![blue, half]);
    let with = |ops| edit(&p, ops);
    let mut r = renderer(dir.path());
    let turned = with(json!([
        { "type": "clip.insert", "assetId": "blue", "start": "0f", "duration": "9f", "as": "b" },
        { "type": "clip.set", "clipIds": ["$b"], "transform": { "rotation": 90 }, "opacity": 0.5 },
    ]));
    let c = at(&mut r, &turned, 0, (1000, 1000));
    assert!(near(px(&c, 0.5, 0.05), [15, 30, 120]), "a wide picture stands upright: {:?}", px(&c, 0.5, 0.05));
    assert_eq!(px(&c, 0.1, 0.5), [0, 0, 0]);
    let cropped = with(json!([
        { "type": "clip.insert", "assetId": "blue", "start": "0f", "duration": "9f", "as": "b" },
        { "type": "clip.set", "clipIds": ["$b"], "crop": { "left": 0.25, "right": 0.25 } },
    ]));
    assert!(near(px(&at(&mut r, &cropped, 0, (1000, 1000)), 0.5, 0.02), [30, 60, 240]), "the square middle fills the square canvas");
    let glass = with(json!([{ "type": "clip.insert", "assetId": "half", "start": "0f", "duration": "9f", "as": "h" }, { "type": "clip.set", "clipIds": ["$h"], "opacity": 0.5 }]));
    assert!(near(px(&at(&mut r, &glass, 0, (1000, 1000)), 0.5, 0.5), [128, 128, 128]));
}

#[test]
fn dissolves_pass_through_the_middle() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (png(dir.path(), "a.png", 64, 36, [240, 0, 0]), png(dir.path(), "b.png", 64, 36, [0, 0, 240]));
    let p = edit(&project(640, 360, Rate::new(24, 1), vec![asset("a", &a), asset("b", &b)]), json!([
        { "type": "clip.insert", "assetId": "a", "start": "0f", "duration": "48f" },
        { "type": "clip.insert", "assetId": "b", "start": "48f", "duration": "48f", "as": "b" },
        { "type": "clip.transition", "clipId": "$b", "duration": "24f" },
    ]));
    let mut r = renderer(dir.path());
    let mut see = |n| px(&at(&mut r, &p, n, (640, 360)), 0.5, 0.5);
    assert!(near(see(35), [240, 0, 0]) && near(see(48), [120, 0, 120]) && near(see(60), [0, 0, 240]));
}

#[test]
fn titles_and_captions_are_drawn_with_polish_letters() {
    let dir = tempfile::tempdir().unwrap();
    let p = edit(&project(1280, 720, Rate::new(30, 1), vec![]), json!([
        { "type": "text.add", "text": "Zażółć gęślą jaźń", "start": "0f", "duration": "30f", "style": { "color": "#FFFF00", "outline": "" } },
        { "type": "caption.add", "start": "30f", "end": "60f", "text": "Napis u dołu" },
    ]));
    let mut r = renderer(dir.path());
    let ink = |c: &Canvas, rows: std::ops::Range<f64>, f: fn(&[u8]) -> bool| {
        let (a, b) = ((rows.start * c.h as f64) as usize * c.w * 4, (rows.end * c.h as f64) as usize * c.w * 4);
        c.data[a..b].chunks(4).filter(|p| f(p)).count()
    };
    let title = at(&mut r, &p, 0, (1280, 720));
    let yellow = |p: &[u8]| p[0] > 200 && p[1] > 200 && p[2] < 60;
    assert!(ink(&title, 0.4..0.6, yellow) > 3000);
    assert_eq!(ink(&title, 0.0..0.35, |p| p[0] > 0), 0);
    let caption = at(&mut r, &p, 40, (1280, 720));
    assert!(ink(&caption, 0.8..0.95, |p| p[0] > 200) > 500);
    assert_eq!(ink(&caption, 0.0..0.7, |p| p[0] > 0), 0);
    assert!(at(&mut r, &p, 60, (1280, 720)).data.chunks(4).all(|p| p == [0, 0, 0, 255]), "captions end on time");
    let families = r.texts.families();
    assert!(families.iter().any(|f| f == "IBM Plex Sans"));
}

#[test]
fn missing_media_is_visible_in_preview_and_an_error_in_export() {
    let dir = tempfile::tempdir().unwrap();
    let path = png(dir.path(), "gone.png", 64, 36, [240, 0, 0]);
    let p = edit(&project(640, 360, Rate::new(24, 1), vec![asset("a", &path)]), json!([{ "type": "clip.insert", "assetId": "a", "start": "0f" }]));
    std::fs::remove_file(path).unwrap();
    let mut r = renderer(dir.path());
    assert_eq!(r.frame(&p, p.active(), 0, 640, 360, FULL).unwrap_err().code, "media_offline");
    let c = r.frame(&p, p.active(), 0, 640, 360, Options { strict: false }).unwrap();
    assert!(c.data.chunks(4).any(|p| p[0] > 100));
}

#[test]
fn preview_sizes_keep_the_shape() {
    let mut p = project(1080, 1920, Rate::new(30, 1), vec![]);
    assert_eq!(preview_size(p.active(), 960), (540, 960));
    p.sequences[0].width = 1920;
    p.sequences[0].height = 1080;
    assert_eq!(preview_size(p.active(), 960), (960, 540));
    assert_eq!(preview_size(p.active(), 4000), (1920, 1080), "never larger than the sequence");
}
