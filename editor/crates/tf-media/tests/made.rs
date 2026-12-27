// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Films from raw pictures: colours, transparency and what happens when something is wrong.
use std::path::Path;
use tf_core::*;
use tf_media::made::{Film, Layout, Order};
use tf_media::os::{Codec, Pixel, Quality, Spec, Stream};
use tf_media::render::Options;
use tf_media::{Library, Renderer};

fn spec(codec: Codec) -> Spec {
    Spec { codec, width: 320, height: 180, rate: Rate::new(30, 1), quality: Quality::High, bitrate: None, sound: false, careful: false }
}

/// Four fields, top left first.
const FIELDS: [[u8; 4]; 4] = [[229, 22, 29, 255], [20, 160, 60, 255], [30, 60, 220, 255], [240, 240, 240, 255]];

fn picture(layout: Layout, fields: [[u8; 4]; 4]) -> Vec<u8> {
    let mut out = vec![];
    for row in 0..180 {
        let y = if layout.upside_down { 179 - row } else { row };
        for x in 0..320 {
            let c = fields[(y / 90) * 2 + x / 160];
            match layout.order {
                Order::Rgba => out.extend(c),
                Order::Bgra => out.extend([c[2], c[1], c[0], c[3]]),
                Order::Rgb => out.extend(&c[..3]),
            }
        }
    }
    out
}

/// What the timeline shows of a film, over a white background.
fn shown(file: &Path) -> impl Fn(usize, usize) -> [u8; 3] {
    let probed = tf_media::probe::probe(file).unwrap();
    let mut p = Project::new("p".into(), "t", 320, 180, Rate::new(30, 1));
    p.assets.push(Asset { id: "film".into(), kind: probed.kind, name: "film".into(), path: file.to_string_lossy().into(), fingerprint: probed.fingerprint, duration: probed.duration, video: probed.video, audio: None, origin: None });
    let white = Content::Solid(Solid { color: "#ffffff".into(), ..Default::default() });
    let frame = Rate::new(30, 1).frame_ticks();
    p.sequences[0].tracks[0].clips.push(Clip::new("back".into(), white, 0, frame, 0));
    p.sequences[0].tracks[1].clips.push(Clip::new("clip".into(), Content::Media { asset_id: "film".into() }, 0, frame, 0));
    let dir = file.parent().unwrap().join("cache");
    let mut r = Renderer::new(std::sync::Arc::new(Library::new(dir, "/".into()).unwrap()), 64, 0).unwrap();
    let c = r.frame(&p, &p.sequences[0], 0, 320, 180, Options { strict: true }).unwrap();
    move |x, y| c.data[(y * 320 + x) * 4..][..3].try_into().unwrap()
}

fn close(a: [u8; 3], b: [u8; 3], by: u8) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= by)
}

#[test]
fn colours_arrive_in_every_layout_and_codec() {
    let dir = tempfile::tempdir().unwrap();
    let layouts = [Layout::default(), Layout { order: Order::Bgra, ..Default::default() }, Layout { order: Order::Rgb, ..Default::default() }, Layout { upside_down: true, ..Default::default() }];
    for (i, (layout, codec)) in layouts.into_iter().map(|l| (l, Codec::Hevc)).chain([Codec::H264, Codec::Hevc10, Codec::HevcAlpha, Codec::ProRes4444].map(|c| (Layout::default(), c))).enumerate() {
        let out = dir.path().join(format!("{i}.{}", codec.extension()));
        let mut film = Film::create(&out, spec(codec)).unwrap();
        for _ in 0..4 {
            film.frame(&picture(layout, FIELDS), layout).unwrap();
        }
        assert_eq!(film.finish().unwrap(), out);
        assert_eq!(Stream::open(&out).unwrap().index.pts.len(), 4);
        let at = shown(&out);
        for (n, want) in FIELDS.iter().enumerate() {
            let got = at(80 + n % 2 * 160, 45 + n / 2 * 90);
            assert!(close(got, want[..3].try_into().unwrap(), 5), "{codec:?} {layout:?} field {n}: {got:?} instead of {want:?}");
        }
    }
}

#[test]
fn transparency_survives() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("glass.mov");
    let straight = Layout { straight: true, ..Default::default() };
    let mut film = Film::create(&out, spec(Codec::HevcAlpha)).unwrap();
    let fields = [[255, 0, 0, 255], [255, 0, 0, 128], [255, 0, 0, 0], [0, 0, 0, 128]];
    for _ in 0..3 {
        film.frame(&picture(straight, fields), straight).unwrap();
    }
    film.finish().unwrap();
    assert_eq!(Stream::open(&out).unwrap().pixel, Pixel::Bgra);
    let at = shown(&out);
    for ((x, y), want) in [((80, 45), [255, 0, 0]), ((240, 45), [255, 127, 127]), ((80, 135), [255, 255, 255]), ((240, 135), [127, 127, 127])] {
        assert!(close(at(x, y), want, 8), "{x},{y}: {:?} instead of {want:?}", at(x, y));
    }
}

#[test]
fn nothing_is_left_behind_when_it_goes_wrong() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("film.mp4");
    let mut film = Film::create(&out, spec(Codec::Hevc)).unwrap();
    assert_eq!(film.frame(&[0; 100], Layout::default()).unwrap_err().code, "invalid_argument");
    film.frame(&picture(Layout::default(), FIELDS), Layout::default()).unwrap();
    drop(film);
    assert_eq!(Film::create(&out, spec(Codec::Hevc)).unwrap().finish().unwrap_err().code, "empty_range");
    assert!(Film::create(&out, Spec { width: 321, ..spec(Codec::Hevc) }).is_err());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    std::fs::write(&out, "mine").unwrap();
    assert_eq!(Film::create(&out, spec(Codec::Hevc)).err().unwrap().code, "file_exists");
}

/// The chip encodes a limited number of films at once. Whoever comes later still gets a film.
#[test]
fn many_films_at_once_all_succeed() {
    let dir = tempfile::tempdir().unwrap();
    let mut all: Vec<Film> = (0..24).map(|n| Film::create(&dir.path().join(format!("{n}.mp4")), spec(Codec::H264)).unwrap_or_else(|e| panic!("film {n}: {e}"))).collect();
    let layout = Layout { order: Order::Rgba, ..Default::default() };
    let bytes = picture(layout, FIELDS);
    for _ in 0..6 {
        all.iter_mut().for_each(|f| f.frame(&bytes, layout).unwrap());
    }
    for f in all {
        assert_eq!(Stream::open(&f.finish().unwrap()).unwrap().index.pts.len(), 6);
    }
}
