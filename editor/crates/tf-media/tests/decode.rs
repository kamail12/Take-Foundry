// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

mod common;
use common::*;
use serde_json::json;
use tf_core::*;
use tf_media::os::{Codec, Stream};
use tf_media::render::{Options, Renderer};
use tf_media::{library, probe};

fn shown(r: &mut Renderer, p: &Project, frame: i64) -> usize {
    let seq = p.active();
    read_number(&r.frame(p, seq, seq.rate.frame_start(frame), W, H, FULL).unwrap())
}

#[test]
fn every_jump_lands_on_the_exact_frame() {
    let dir = tempfile::tempdir().unwrap();
    let rate = Rate::new(30000, 1001);
    let a = asset("a", &video(dir.path(), "a.mp4", rate, 300, Film::default()));
    assert_eq!((a.video.as_ref().unwrap().rate, a.video.as_ref().unwrap().vfr), (rate, false));
    let p = edit(&project(640, 360, rate, vec![a]), json!([{ "type": "clip.insert", "assetId": "a", "start": "0f" }]));
    let mut r = Renderer::new(library(dir.path()), 64, 8).unwrap();
    // Forwards, backwards, across keyframes, first, last and neighbours of a cached frame.
    for n in [0, 1, 2, 150, 149, 148, 90, 89, 91, 299, 298, 45, 200, 201, 202, 7, 180, 179] {
        assert_eq!(shown(&mut r, &p, n), n as usize);
    }
}

#[test]
fn a_60_fps_source_in_a_24_fps_sequence_shows_the_frame_that_is_on_screen() {
    let dir = tempfile::tempdir().unwrap();
    let a = asset("a", &video(dir.path(), "a.mp4", Rate::new(60, 1), 240, Film::default()));
    let p = edit(&project(640, 360, Rate::new(24, 1), vec![a]), json!([
        { "type": "clip.insert", "assetId": "a", "start": "0f", "sourceIn": "0.5s", "duration": "72f" },
    ]));
    let mut r = renderer(dir.path());
    for n in 0..72 {
        assert_eq!(shown(&mut r, &p, n), 30 + (n * 60 / 24) as usize, "sequence frame {n}");
    }
}

#[test]
fn variable_frame_rate_follows_real_timestamps() {
    let dir = tempfile::tempdir().unwrap();
    // 30 fps for the first 60 frames, then every frame lasts three times as long.
    let late = |n: i64| Rate::new(30, 1).frame_start(if n < 60 { n } else { 60 + (n - 60) * 3 });
    let path = video(dir.path(), "v.mp4", Rate::new(30, 1), 120, Film { at: Some(late), sound: false, ..Film::default() });
    let a = asset("a", &path);
    assert!(a.video.as_ref().unwrap().vfr, "{:?}", a.video);
    let index = Stream::open(&path).unwrap().index;
    assert_eq!((index.pts.len(), index.pts[119]), (120, late(119)));
    let p = edit(&project(640, 360, Rate::new(30, 1), vec![a]), json!([{ "type": "clip.insert", "assetId": "a", "start": "0f" }]));
    let mut r = renderer(dir.path());
    for n in [0, 30, 59, 60, 61, 62, 63, 65, 66, 120, 121, 122, 123, 200, 90] {
        let expected = if n < 60 { n } else { 60 + (n - 60) / 3 };
        assert_eq!(shown(&mut r, &p, n), expected as usize, "sequence frame {n}");
    }
}

/// The same film without its pictures: every track says they are in the file `target`.
fn pointer_to(film: &[u8], target: &std::path::Path) -> Vec<u8> {
    let name = |b: &[u8]| b[4..8].to_vec();
    let length = |b: &[u8]| match u32::from_be_bytes(b[..4].try_into().unwrap()) {
        1 => u64::from_be_bytes(b[8..16].try_into().unwrap()) as usize,
        n => n as usize,
    };
    let boxed = |kind: &[u8], body: Vec<u8>| [&((body.len() + 8) as u32).to_be_bytes(), kind, &body].concat();
    fn all(mut b: &[u8], length: &dyn Fn(&[u8]) -> usize, each: &mut dyn FnMut(&[u8]) -> Vec<u8>) -> Vec<u8> {
        let mut out = vec![];
        while b.len() >= 8 {
            let (one, rest) = b.split_at(length(b));
            out.extend(each(one));
            b = rest;
        }
        out
    }
    fn walk(b: &[u8], url: &[u8], length: &dyn Fn(&[u8]) -> usize) -> Vec<u8> {
        let body = match &b[4..8] {
            b"moov" | b"trak" | b"mdia" | b"minf" | b"dinf" => all(&b[8..], length, &mut |c| walk(c, url, length)),
            b"dref" => [&[0, 0, 0, 0, 0, 0, 0, 1], &((url.len() + 12) as u32).to_be_bytes()[..], b"url ", &[0; 4], url].concat(),
            _ => return b.to_vec(),
        };
        [&((body.len() + 8) as u32).to_be_bytes()[..], &b[4..8], &body].concat()
    }
    let url = format!("file://{}\0", target.display());
    all(film, &length, &mut |b| match &name(b)[..] {
        b"mdat" => boxed(b"free", vec![]),
        _ => walk(b, url.as_bytes(), &length),
    })
}

#[test]
fn a_film_cannot_show_what_is_in_another_file() {
    let dir = tempfile::tempdir().unwrap();
    let real = video(dir.path(), "real.mov", Rate::new(30, 1), 30, Film::default());
    let bytes = std::fs::read(&real).unwrap();
    let sly = dir.path().join("sly.mov");
    std::fs::write(&sly, pointer_to(&bytes, &real.canonicalize().unwrap())).unwrap();
    assert!(sly.metadata().unwrap().len() < real.metadata().unwrap().len() / 2);
    let refused = probe::probe(&sly).err().unwrap();
    assert_eq!(refused.code, "unreadable_media", "{refused:?}");
    assert!(Stream::open(&sly).is_err());
}

#[test]
fn probing_reads_facts_and_refuses_indirect_files() {
    let dir = tempfile::tempdir().unwrap();
    let still = png(dir.path(), "logo %03d.png", 100, 50, [255, 0, 0]);
    let a = asset("a", &still);
    assert_eq!((a.kind, a.duration), (AssetKind::Image, 0));
    assert_eq!(a.video.map(|v| (v.width, v.height)), Some((100, 50)));
    let wav = dir.path().join("voice.wav");
    beeps(&wav, 2.0, 44100, 1);
    let a = asset("b", &wav);
    assert_eq!((a.kind, a.audio.unwrap().sample_rate, a.duration), (AssetKind::Audio, 44100, 2 * TICKS_PER_SECOND));
    let secret = dir.path().join("list.m3u8");
    std::fs::write(&secret, format!("#EXTM3U\n#EXTINF:1,\n{}\n", wav.display())).unwrap();
    let concat = dir.path().join("list.mp4");
    std::fs::write(&concat, format!("ffconcat version 1.0\nfile '{}'\n", wav.display())).unwrap();
    assert_eq!(probe::probe(&dir.path().join("nothing.mp4")).err().unwrap().code, "media_offline");
    for path in [secret, concat] {
        assert_eq!(probe::probe(&path).err().unwrap().code, "unreadable_media", "{}", path.display());
    }
}

#[test]
fn previews_of_large_films_decode_small_and_still_find_every_frame() {
    let dir = tempfile::tempdir().unwrap();
    let path = video(dir.path(), "big.mp4", Rate::new(30, 1), 60, Film { codec: Codec::Hevc, w: 3840, h: 2160, sound: false, at: None });
    let p = single(3840, 2160, Rate::new(30, 1), &path);
    let mut r = renderer(dir.path());
    for n in [0, 17, 59, 31] {
        let c = r.frame(&p, p.active(), p.active().rate.frame_start(n), 960, 540, Options { strict: false }).unwrap();
        assert_eq!(read_number(&c), n as usize);
        let sharp = at(&mut r, &p, n, (960, 540));
        assert!(psnr(&c, &sharp) > 34.0, "frame {n}: {:.1} dB", psnr(&c, &sharp));
    }
}

#[test]
fn thumbnails_and_waveforms_come_from_the_whole_file() {
    let dir = tempfile::tempdir().unwrap();
    let a = asset("a", &video(dir.path(), "a.mp4", Rate::new(30, 1), 90, Film::default()));
    let lib = library(dir.path());
    let s = lib.source(&a).unwrap();
    s.prepare().unwrap();
    let sheet = library::thumb_sheet(&a).unwrap();
    assert_eq!((sheet.count, sheet.columns, sheet.rows, sheet.width), (6, 6, 1, 96));
    assert_eq!(&s.thumbs().unwrap()[..3], &[0xFF, 0xD8, 0xFF]);
    let peaks = s.peaks().unwrap();
    assert!((299..=303).contains(&peaks.len()), "{}", peaks.len());
    assert!(peaks[2] > 100 && peaks[50] < 5 && peaks[102] > 100 && peaks[150] < 5);
    let quiet = tf_media::audio::silences(&peaks, -40.0, TICKS_PER_SECOND / 2);
    assert_eq!(quiet.len(), 3);
    assert!((tf_core::time::to_seconds(quiet[0].0) - 0.1).abs() < 0.03 && (tf_core::time::to_seconds(quiet[0].1) - 1.0).abs() < 0.03, "{quiet:?}");
}

#[test]
fn decoders_of_finished_clips_stop_and_the_rest_stop_when_nobody_asks() {
    let dir = tempfile::tempdir().unwrap();
    let a = asset("a", &video(dir.path(), "a.mp4", Rate::new(30, 1), 300, Film { sound: false, ..Film::default() }));
    // Eight pieces in reverse order, so each needs its own decoder.
    let cuts: Vec<_> = (0..8).map(|i| json!({ "type": "clip.insert", "assetId": "a", "start": format!("{}f", i * 20), "duration": "20f", "sourceIn": format!("{}s", 9 - i) })).collect();
    let p = edit(&project(640, 360, Rate::new(30, 1), vec![a]), json!(cuts));
    let seq = p.active();
    let mut r = Renderer::new(library(dir.path()), 1, 0).unwrap();
    let mut most = 0;
    for n in 0..160 {
        assert_eq!(shown(&mut r, &p, n), (9 - n as usize / 20) * 30 + n as usize % 20, "frame {n}");
        r.prewarm(&p, seq, seq.rate.frame_start(n), TICKS_PER_SECOND / 6, W, H, FULL);
        r.pictures.retire(10);
        most = most.max(r.pictures.decoders());
    }
    assert!(most <= 3, "{most} decoders were open at once");
    r.pictures.rest(std::time::Duration::from_secs(60));
    assert!(r.pictures.decoders() > 0, "still in use");
    r.pictures.rest(std::time::Duration::ZERO);
    assert_eq!((r.pictures.decoders(), shown(&mut r, &p, 25)), (0, 245), "and work goes on afterwards");
}

#[test]
fn a_filled_upright_frame_is_the_same_picture_in_the_preview_and_in_the_film() {
    let dir = tempfile::tempdir().unwrap();
    let a = asset("a", &video(dir.path(), "a.mp4", Rate::new(30, 1), 90, Film { sound: false, ..Film::default() }));
    let p = edit(&project(1080, 1920, Rate::new(30, 1), vec![a]), json!([
        { "type": "clip.insert", "assetId": "a", "start": "0f", "duration": "30f", "as": "one" },
        { "type": "clip.insert", "assetId": "a", "start": "30f", "duration": "30f", "sourceIn": "1.5s", "as": "two" },
        { "type": "clip.set", "clipIds": ["$one"], "transform": { "scale": 3.2, "x": 0.11 } },
        { "type": "clip.set", "clipIds": ["$two"], "transform": { "scale": 3.2, "x": -0.07 }, "crop": { "left": 0.1 } },
        { "type": "clip.transition", "clipId": "$two", "duration": "10f" },
    ]));
    let (seq, look) = (p.active(), Options { strict: false });
    let (mut film, mut preview) = (renderer(dir.path()), renderer(dir.path()));
    for n in [0, 11, 27, 30, 33, 50] {
        let t = seq.rate.frame_start(n);
        film.prewarm(&p, seq, t, 0, 540, 960, FULL);
        let [a, b] = [(&mut film, FULL), (&mut preview, look)].map(|(r, o)| r.frame(&p, seq, t, 540, 960, o).unwrap());
        assert!(a.data == b.data, "frame {n}");
        assert!(a.data.chunks_exact(4).any(|p| p[0] > 60), "frame {n} shows the film");
    }
    assert!(film.pictures.decoders() <= 2, "one for each clip at most, opened early or not");
}

#[test]
fn late_playback_reads_on_instead_of_starting_over() {
    let dir = tempfile::tempdir().unwrap();
    let p = single(640, 360, Rate::new(30, 1), &video(dir.path(), "a.mp4", Rate::new(30, 1), 120, Film::default()));
    let mut r = Renderer::new(library(dir.path()), 1, 0).unwrap();
    // Long jumps, but the last keyframe is behind the decoder, so a second one would be late.
    let index = Stream::open(&dir.path().join("a.mp4")).unwrap().index;
    let mut next = 0;
    for n in [0, 30, 50, 75, 110] {
        // The encoder is free to place keyframes, and a jump over a far one may start again.
        if index.key_before(n as usize) > next + 24 {
            break;
        }
        next = n as usize + 1;
        assert_eq!((shown(&mut r, &p, n), r.pictures.decoders()), (n as usize, 1));
    }
}
