// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

mod common;
use common::*;
use serde_json::json;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use tf_core::*;
use tf_media::export::{Progress, Request, export};
use tf_media::os::{Codec, Quality};
use tf_media::{Library, Renderer};

fn request(p: &Project, out: &Path) -> Request {
    let s = p.active();
    Request {
        sequence_id: s.id.clone(), start: 0, end: s.duration(), out: out.into(), width: s.width as usize, height: s.height as usize,
        rate: None, codec: Codec::H264, quality: Quality::Standard, bitrate: None, limit: None, overwrite: false,
    }
}

/// Three pieces of a 60 fps source, out of order, in a 30 fps sequence.
fn cut(dir: &Path, w: u32, h: u32) -> Project {
    let a = asset("a", &video(dir, "a.mp4", Rate::new(60, 1), 480, Film::default()));
    edit(&project(w, h, Rate::new(30, 1), vec![a]), json!([
        { "type": "clip.insert", "assetId": "a", "start": "0f", "sourceIn": "4s", "duration": "45f" },
        { "type": "clip.insert", "assetId": "a", "start": "45f", "sourceIn": "1.5s", "duration": "60f" },
        { "type": "clip.insert", "assetId": "a", "start": "105f", "sourceIn": "6s", "duration": "45f" },
    ]))
}

/// Opens an exported file as a clip and returns its frames.
fn reopen(dir: &Path, file: &Path) -> (Project, Renderer, Arc<Library>) {
    let a = asset("x", file);
    let v = a.video.clone().unwrap();
    let p = edit(&project(v.width, v.height, v.rate, vec![a]), json!([{ "type": "clip.insert", "assetId": "x", "start": "0f" }]));
    let lib = library(dir);
    (p, Renderer::new(lib.clone(), 128, 0).unwrap(), lib)
}

#[test]
fn the_file_shows_exactly_what_the_preview_showed_with_sound_in_sync() {
    let dir = tempfile::tempdir().unwrap();
    let p = cut(dir.path(), 1280, 720);
    let lib = library(dir.path());
    let out = dir.path().join("film.mp4");
    let progress = Progress::default();
    let report = export(&lib, &p, &request(&p, &out), &progress).unwrap();
    assert_eq!((report.frames, report.width, report.height), (150, 1280, 720));
    assert_eq!((progress.done.load(Relaxed), progress.total.load(Relaxed)), (150, 150));
    let (q, mut files, exported) = reopen(dir.path(), &out);
    let mut preview = Renderer::new(lib, 128, 0).unwrap();
    let (mut flash, mut worst) = (vec![], f64::MAX);
    for n in 0..150 {
        let t = p.active().rate.frame_start(n);
        let a = preview.frame(&p, p.active(), t, 1280, 720, FULL).unwrap();
        let b = files.frame(&q, q.active(), t, 1280, 720, FULL).unwrap();
        let source = match n { 0..45 => 240 + n * 2, 45..105 => 90 + (n - 45) * 2, _ => 360 + (n - 105) * 2 } as usize;
        assert_eq!((read_number(&a), read_number(&b)), (source, source), "frame {n}");
        if flashes(&b) { flash.push(n); }
        worst = worst.min(psnr(&a, &b));
    }
    assert!(worst > 32.0, "exported picture differs from the preview, PSNR {worst:.1} dB");
    // Sound beeps wherever the picture flashes.
    let pcm = exported.sound(&q, "x").unwrap();
    let sounds = |_: &str| Ok(Some(pcm.clone()));
    let (s, _) = tf_media::audio::mix(q.active(), &sounds, 0, 48000 * 5).unwrap();
    assert_eq!(flash, [0, 30, 60, 90, 105, 135]);
    for n in flash {
        let at = n as usize * 1600;
        let window = &s[at.saturating_sub(2400) * 2..(at + 4800) * 2];
        let onset = window.iter().position(|v| v.abs() > 0.15).expect("a beep") as f64 / 2.0 - at.min(2400) as f64;
        assert!(onset.abs() < 240.0, "beep at frame {n} is {:.1} ms off", onset / 48.0);
    }
}

#[test]
fn a_range_in_portrait_has_the_right_frames_and_streams() {
    let dir = tempfile::tempdir().unwrap();
    let p = cut(dir.path(), 640, 360);
    let main = p.active_sequence.clone();
    let p = edit(&p, json!([{ "type": "sequence.add", "name": "Shorts", "width": 720, "height": 1280, "copyOf": main }]));
    let lib = library(dir.path());
    let out = dir.path().join("shorts.mp4");
    let rate = p.active().rate;
    let r = Request { start: rate.frame_start(40), end: rate.frame_start(75), ..request(&p, &out) };
    let report = export(&lib, &p, &r, &Progress::default()).unwrap();
    assert_eq!(report.frames, 35);
    let (q, mut files, _) = reopen(dir.path(), &out);
    assert_eq!((q.active().width, q.active().height), (720, 1280));
    // The wide picture sits in the middle of the tall canvas.
    for (n, source) in [(0, 320), (4, 328), (5, 90), (34, 148)] {
        let c = files.frame(&q, q.active(), rate.frame_start(n), 720, 1280, FULL).unwrap();
        let band = 720 * 360 / 640;
        let top = (1280 - band) / 2;
        let mut inner = tf_media::render::Canvas { w: 720, h: band, data: tf_media::pixels::Pixels::zeroed(720 * band * 4) };
        inner.data.copy_from_slice(&c.data[top * 720 * 4..(top + band) * 720 * 4]);
        assert_eq!(read_number(&inner), source, "exported frame {n}");
    }
}

#[test]
fn cancelling_leaves_nothing_behind_and_existing_files_are_safe() {
    let dir = tempfile::tempdir().unwrap();
    let p = cut(dir.path(), 1920, 1080);
    let lib = library(dir.path());
    let out = dir.path().join("film.mp4");
    let progress = Arc::new(Progress::default());
    let stop = progress.clone();
    let killer = std::thread::spawn(move || {
        while stop.done.load(Relaxed) < 10 { std::thread::sleep(std::time::Duration::from_millis(1)); }
        stop.cancel.store(true, Relaxed);
    });
    assert_eq!(export(&lib, &p, &request(&p, &out), &progress).unwrap_err().code, "cancelled");
    killer.join().unwrap();
    let leftovers = |d: &Path| std::fs::read_dir(d).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains("partial")).count();
    let names: Vec<_> = std::fs::read_dir(dir.path()).unwrap().flatten().map(|e| e.file_name()).collect();
    assert!(!out.exists() && leftovers(dir.path()) == 0 && leftovers(&lib.cache_dir()) == 0, "{names:?}");
    // The same while the encoder keeps notes for its second look at the film.
    let progress = Arc::new(Progress::default());
    let stop = progress.clone();
    let killer = std::thread::spawn(move || {
        while stop.done.load(Relaxed) < 200 { std::thread::sleep(std::time::Duration::from_millis(1)); }
        stop.cancel.store(true, Relaxed);
    });
    assert_eq!(export(&lib, &p, &Request { limit: Some(400_000), ..request(&p, &out) }, &progress).unwrap_err().code, "cancelled");
    killer.join().unwrap();
    assert!(!out.exists() && leftovers(dir.path()) == 0);
    std::fs::write(&out, "mine").unwrap();
    assert_eq!(export(&lib, &p, &request(&p, &out), &Progress::default()).unwrap_err().code, "file_exists");
    assert_eq!(std::fs::read(&out).unwrap(), b"mine");
}

#[test]
fn problems_are_reported_before_work_starts() {
    let dir = tempfile::tempdir().unwrap();
    let p = cut(dir.path(), 640, 360);
    let lib = library(dir.path());
    let r = request(&p, &dir.path().join("film.mp4"));
    let code = |r: Request, p: &Project| export(&lib, p, &r, &Progress::default()).unwrap_err().code;
    assert_eq!(code(Request { end: 0, ..r.clone() }, &p), "empty_range");
    assert_eq!(code(Request { out: dir.path().join("no/such/a.mp4"), ..r.clone() }, &p), "io_error");
    let mut gone = p.clone();
    gone.assets[0].path = "missing.mp4".into();
    assert_eq!(code(r, &gone), "media_offline");
}

/// A moving slope with grain, which costs an encoder as much as real footage does.
fn grain(dir: &Path, seconds: usize) -> std::path::PathBuf {
    use tf_media::made::{Film as Made, Layout};
    let (file, w, h) = (dir.join("grain.mp4"), 640, 360);
    let spec = tf_media::os::Spec { codec: Codec::H264, width: w, height: h, rate: Rate::new(30, 1), quality: Quality::High, bitrate: Some(40.0), sound: false, careful: false };
    let mut film = Made::create(&file, spec).unwrap();
    let mut seed = 1u32;
    for n in 0..seconds * 30 {
        let mut p = vec![255u8; w * h * 4];
        for (i, px) in p.chunks_exact_mut(4).enumerate() {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            px[..3].fill((((i % w + 5 * n) % 160 + i / w / 4) as u32 + (seed >> 28)) as u8);
        }
        film.frame(&p, Layout::default()).unwrap();
    }
    film.finish().unwrap();
    file
}

#[test]
fn a_film_fills_the_size_it_is_given_and_never_exceeds_it() {
    let dir = tempfile::tempdir().unwrap();
    let source = grain(dir.path(), 8);
    let p = tf_media::film::as_project(&source).unwrap();
    let s = p.active();
    assert_eq!((s.width, s.height, s.rate, s.duration()), (640, 360, Rate::new(30, 1), s.rate.frame_start(240)));
    let lib = library(dir.path());
    let make = |limit: u64, codec: Codec| {
        let out = dir.path().join(format!("{limit}-{codec:?}.mp4"));
        export(&lib, &p, &Request { limit: Some(limit), codec, ..request(&p, &out) }, &Progress::default())
    };
    let mut before = 0.0;
    for limit in [2_000_000, 4_000_000, 7_000_000] {
        let r = make(limit, Codec::H264).unwrap();
        let look = r.likeness.clone().unwrap();
        assert!(r.bytes <= limit && r.bytes > limit * 80 / 100, "{limit}: {} in {:?} takes", r.bytes, r.takes);
        assert_eq!((r.bytes, r.frames, r.width, r.height), (std::fs::metadata(&r.file).unwrap().len(), 240, 640, 360));
        assert!(look.ssim > before && look.worst <= look.ssim && look.ssim < 1.0, "more room looks better: {look:?}");
        // The grain costs likeness, the slope under it is all there.
        assert!(look.shapes > 0.98 && look.verdict.starts_with("the grain is gone"), "{look:?}");
        before = look.ssim;
    }
    // Sites that take uploads want the table of contents in front of the pictures.
    let bytes = std::fs::read(dir.path().join("2000000-H264.mp4")).unwrap();
    let at = |tag: &[u8]| bytes.windows(4).position(|w| w == tag).unwrap();
    assert!(at(b"moov") < at(b"mdat"));
    // With room to spare it stops at the finest quality instead of filling up.
    let r = make(500_000_000, Codec::H264).unwrap();
    let look = r.likeness.unwrap();
    assert!(r.bytes < 100_000_000 && r.takes == Some(1) && look.ssim > before, "{} {look:?}", r.bytes);
    let e = make(60_000, Codec::H264).unwrap_err();
    assert!(e.code == "does_not_fit" && e.message.contains("codec hevc"), "{e}");
    assert!(!dir.path().join("60000-H264.mp4").exists());
    let hidden = std::fs::read_dir(dir.path()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with('.')).count();
    assert_eq!(hidden, 0);
}
