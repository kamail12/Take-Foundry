// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Synthetic media. Every frame carries its own number in black and white blocks, every full
//! second flashes and beeps, so tests can check content and sync instead of just file length.
#![allow(dead_code)]
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tf_core::*;
use tf_media::os::{Codec, Encoder, Pixel, Quality, Spec};
use tf_media::render::{Canvas, Options, Renderer};
use tf_media::{Library, probe};

pub const W: usize = 640;
pub const H: usize = 360;
pub const FULL: Options = Options { strict: true };

/// Luma of the test picture. Blocks along the top hold 16 bits, the middle flashes on full seconds.
fn luma(n: usize, flash: bool, x: usize, y: usize) -> u8 {
    if (16..48).contains(&y) {
        let bit = (x.wrapping_sub(16)) / 38;
        let inside = x >= 16 && bit < 16 && (x - 16) % 38 < 32;
        return if inside && n >> bit & 1 == 1 { 235 } else { 16 };
    }
    if flash && (120..240).contains(&y) { 235 } else { 60 + (x / 8) as u8 }
}

pub fn read_number(c: &Canvas) -> usize {
    let (kx, ky) = (c.w as f64 / W as f64, c.h as f64 / H as f64);
    (0..16).map(|b| {
        let (x, y) = (((16 + b * 38 + 16) as f64 * kx) as usize, (32.0 * ky) as usize);
        ((c.data[(y * c.w + x) * 4] > 128) as usize) << b
    }).sum()
}

pub fn flashes(c: &Canvas) -> bool {
    c.data[((c.h / 2) * c.w + c.w / 2) * 4] > 190
}

/// Stereo 16-bit WAV: a 1 kHz beep of 100 ms at every full second.
pub fn beeps(path: &Path, seconds: f64, rate: u32, channels: u16) {
    let n = (seconds * rate as f64) as u32;
    let mut b = vec![];
    let block = channels * 2;
    b.extend(b"RIFF"); b.extend((36 + n * block as u32).to_le_bytes()); b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes()); b.extend(1u16.to_le_bytes()); b.extend(channels.to_le_bytes());
    b.extend(rate.to_le_bytes()); b.extend((rate * block as u32).to_le_bytes()); b.extend(block.to_le_bytes()); b.extend(16u16.to_le_bytes());
    b.extend(b"data"); b.extend((n * block as u32).to_le_bytes());
    for i in 0..n {
        let t = i as f64 / rate as f64;
        let v = if t.fract() < 0.1 { ((t * 1000.0 * std::f64::consts::TAU).sin() * 16000.0) as i16 } else { 0 };
        for _ in 0..channels { b.extend(v.to_le_bytes()); }
    }
    std::fs::write(path, b).unwrap();
}

/// How to write test footage.
pub struct Film {
    pub codec: Codec,
    pub w: usize,
    pub h: usize,
    pub sound: bool,
    /// Moment of each frame, for variable frame rates.
    pub at: Option<fn(i64) -> Ticks>,
}
impl Default for Film {
    fn default() -> Self {
        Self { codec: Codec::H264, w: W, h: H, sound: true, at: None }
    }
}

/// Numbered film with beeps and a keyframe every two seconds, written by the program's own encoder.
pub fn video(dir: &Path, name: &str, rate: Rate, frames: usize, f: Film) -> PathBuf {
    let out = dir.join(name);
    let fps = rate.as_f64();
    let spec = Spec { codec: f.codec, width: f.w, height: f.h, rate, quality: Quality::High, bitrate: None, sound: f.sound, careful: false };
    let mut e = Encoder::create(&out, spec).unwrap();
    let at = |n: i64| f.at.map_or(rate.frame_start(n), |a| a(n));
    let total = (frames as f64 / fps * 48000.0) as usize;
    for from in (0..total).step_by(4800) {
        let tone = |i: usize| if i % 48000 < 4800 { ((i as f64 / 48.0 * std::f64::consts::TAU).sin() * 0.488) as f32 } else { 0.0 };
        e.sound((from..(from + 4800).min(total)).flat_map(|i| [tone(i); 2]).collect());
    }
    e.sound_ends();
    for n in 0..frames {
        let t = n as f64 / fps;
        let flash = t.fract() < 1.0 / fps - 1e-6 || t.fract() > 1.0 - 1e-6;
        let s = e.surface().unwrap();
        paint(&s, |x, y| [luma(n, flash, x * W / f.w, y * H / f.h), 128, 128]);
        e.picture(&s, at(n as i64)).unwrap();
    }
    e.finish(at(frames as i64)).unwrap();
    out
}

/// Fills an 8 or 10 bit film picture from `(x, y) -> [Y, Cb, Cr]`.
pub fn paint(s: &tf_media::os::Surface, f: impl Fn(usize, usize) -> [u8; 3]) {
    let wide = match s.pixel {
        Pixel::Nv12 => 1,
        Pixel::P010 => 2,
        _ => panic!("not a film picture"),
    };
    s.with_bytes(|planes| {
        let (first, second) = planes.split_at_mut(1);
        let ((luma, ls), (colour, cs)) = (&mut first[0], &mut second[0]);
        for y in 0..s.h {
            for x in 0..s.w {
                let v = f(x, y);
                luma[y * *ls + (x + 1) * wide - 1] = v[0];
                if x % 2 == 0 && y % 2 == 0 {
                    let i = y / 2 * *cs + x * wide;
                    (colour[i + wide - 1], colour[i + 2 * wide - 1]) = (v[1], v[2]);
                }
            }
        }
    });
}

/// Flat colour PNG.
pub fn png(dir: &Path, name: &str, w: usize, h: usize, rgb: [u8; 3]) -> PathBuf {
    let rgba = [rgb[0], rgb[1], rgb[2], 255].repeat(w * h);
    let out = dir.join(name);
    std::fs::write(&out, tf_media::os::picture_file(w, h, &rgba, None).unwrap()).unwrap();
    out
}

pub fn asset(id: &str, path: &Path) -> Asset {
    let p = probe::probe(path).unwrap();
    Asset {
        id: id.into(), kind: p.kind, name: path.file_name().unwrap().to_string_lossy().into(), path: path.to_string_lossy().into(),
        fingerprint: p.fingerprint, duration: p.duration, video: p.video, audio: p.audio, origin: None,
    }
}

pub fn library(dir: &Path) -> Arc<Library> {
    Arc::new(Library::new(dir.join("cache"), dir.to_path_buf()).unwrap())
}

pub fn project(w: u32, h: u32, rate: Rate, assets: Vec<Asset>) -> Project {
    let mut p = Project::new("p".into(), "Media", w, h, rate);
    p.assets = assets;
    p
}

pub fn edit(p: &Project, ops: serde_json::Value) -> Project {
    let steps: Vec<tf_core::ops::Step> = serde_json::from_value(ops).unwrap();
    let stamp = tf_core::ops::Stamp { author: Author::User, at: String::new() };
    tf_core::ops::apply(p, &steps, &stamp).unwrap_or_else(|e| panic!("{e}")).0
}

pub fn renderer(dir: &Path) -> Renderer {
    Renderer::new(library(dir), 64, 0).unwrap()
}

/// A project with one clip of a file from start to end.
pub fn single(w: u32, h: u32, rate: Rate, file: &Path) -> Project {
    edit(&project(w, h, rate, vec![asset("a", file)]), serde_json::json!([{ "type": "clip.insert", "assetId": "a", "start": "0f", "as": "c" }]))
}

pub fn px(c: &Canvas, x: f64, y: f64) -> [u8; 3] {
    let i = ((y * c.h as f64) as usize * c.w + (x * c.w as f64) as usize) * 4;
    [c.data[i], c.data[i + 1], c.data[i + 2]]
}
pub fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 3)
}
pub fn at(r: &mut Renderer, p: &Project, frame: i64, (w, h): (usize, usize)) -> Canvas {
    r.frame(p, p.active(), p.active().rate.frame_start(frame), w, h, FULL).unwrap()
}

/// Similarity of two pictures in decibels.
pub fn psnr(a: &Canvas, b: &Canvas) -> f64 {
    let mse = a.data.iter().zip(&b.data[..]).map(|(x, y)| (*x as f64 - *y as f64).powi(2)).sum::<f64>() / a.data.len() as f64;
    10.0 * (255.0f64.powi(2) / mse.max(1e-9)).log10()
}
