// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Synthetic footage for tests and measurements, written by the program's own encoder.

use crate::os::{Encoder, Pixel, Quality, Spec};
use crate::probe::io;
use crate::sound::RATE;
use std::path::Path;
use tf_core::*;

/// Loudness of a tone at a second, 0 to 1.
pub type Loud = fn(f64) -> f32;

fn wave(from: usize, len: usize, hz: f64, loud: Loud) -> Vec<f32> {
    let one = |i: usize| {
        let t = i as f64 / RATE as f64;
        (t * hz * std::f64::consts::TAU).sin() as f32 * 0.5 * loud(t)
    };
    (from..from + len).flat_map(|i| [one(i); 2]).collect()
}

/// A test card on which something moves in every frame, with a 440 Hz tone if `loud` is given.
pub fn film(out: &Path, spec: Spec, frames: i64, loud: Option<Loud>) -> Result<()> {
    card(out, spec, frames, loud.map(|l| (440.0, l)), None)
}

/// The same with another tone, and one colour over the left half to tell films apart.
pub fn card(out: &Path, spec: Spec, frames: i64, tone: Option<(f64, Loud)>, left: Option<[u8; 3]>) -> Result<()> {
    let loud = tone;
    let half = left.map(|c| {
        let [r, g, b] = c.map(|v| v as f64 / 255.0);
        let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        [16.0 + 219.0 * y, 128.0 + 224.0 * (b - y) / 1.8556, 128.0 + 224.0 * (r - y) / 1.5748].map(|v| v as u8)
    });
    let spec = Spec { sound: loud.is_some(), quality: Quality::Standard, ..spec };
    let mut e = Encoder::create(out, spec)?;
    if let Some((hz, loud)) = loud {
        let total = (time::to_seconds(spec.rate.frame_start(frames)) * RATE as f64) as usize;
        for from in (0..total).step_by(4800) {
            e.sound(wave(from, 4800.min(total - from), hz, loud));
        }
        e.sound_ends();
    }
    let (w, h) = (spec.width, spec.height);
    for n in 0..frames {
        let s = e.surface()?;
        let wide = if s.pixel == Pixel::P010 { 2 } else { 1 };
        s.with_bytes(|planes| {
            let (first, second) = planes.split_at_mut(1);
            let ((luma, ls), (colour, cs)) = (&mut first[0], &mut second[0]);
            let ball = ((n as usize * w / 240) % w, h / 2);
            for y in 0..h {
                for x in 0..w {
                    let (dx, dy) = (x.abs_diff(ball.0), y.abs_diff(ball.1));
                    let inside = dx * dx + dy * dy < h * h / 64;
                    luma[y * *ls + (x + 1) * wide - 1] = if inside { 225 } else if let Some(c) = half.filter(|_| x < w / 2) { c[0] } else { 40 + ((x * 6 / w + y * 4 / h) % 6 * 28) as u8 };
                    if x % 2 == 0 && y % 2 == 0 {
                        let i = y / 2 * *cs + x * wide;
                        colour[i + wide - 1] = 70 + (x * 110 / w) as u8;
                        colour[i + 2 * wide - 1] = 70 + (((y * 110 / h) as i64 + n) % 120) as u8;
                        if let Some(c) = half.filter(|_| x < w / 2) {
                            (colour[i + wide - 1], colour[i + 2 * wide - 1]) = (c[1], c[2]);
                        }
                    }
                }
            }
        });
        e.picture(&s, spec.rate.frame_start(n))?;
    }
    e.finish(spec.rate.frame_start(frames))
}

/// Mono 16-bit WAV with one tone.
pub fn tone(out: &Path, hz: f64, seconds: f64) -> Result<()> {
    let samples: Vec<u8> = wave(0, (seconds * RATE as f64) as usize, hz, |_| 0.25).chunks_exact(2).flat_map(|s| ((s[0] * 32767.0) as i16).to_le_bytes()).collect();
    let mut b = b"RIFF".to_vec();
    b.extend((36 + samples.len() as u32).to_le_bytes());
    b.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    b.extend((RATE as u32).to_le_bytes());
    b.extend((RATE as u32 * 2).to_le_bytes());
    b.extend(b"\x02\0\x10\0data");
    b.extend((samples.len() as u32).to_le_bytes());
    b.extend(samples);
    std::fs::write(out, b).map_err(io("Cannot write the tone"))
}
