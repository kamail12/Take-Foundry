// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Writes synthetic footage: `footage OUT.mp4 1920x1080 60 SECONDS [HZ RRGGBB]`, `footage OUT.wav HZ SECONDS`
//! or `footage OUT.png 200x100 RRGGBB`. The colour covers the left half of a film and a whole picture.
use std::path::Path;
use tf_core::Rate;
use tf_media::os::{Codec, Quality, Spec};
use tf_media::sample;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let out = Path::new(&a[0]);
    if out.extension().is_some_and(|e| e == "wav") {
        return sample::tone(out, a[1].parse().unwrap(), a[2].parse().unwrap()).unwrap();
    }
    let (w, h) = a[1].split_once('x').map(|(w, h)| (w.parse().unwrap(), h.parse().unwrap())).unwrap();
    let colour = |t: &String| std::array::from_fn(|i| u8::from_str_radix(&t[i * 2..i * 2 + 2], 16).unwrap());
    if out.extension().is_some_and(|e| e == "png") {
        let [r, g, b]: [u8; 3] = colour(&a[2]);
        return std::fs::write(out, tf_media::os::picture_file(w, h, &[r, g, b, 255].repeat(w * h), None).unwrap()).unwrap();
    }
    let rate = Rate::new((a[2].parse::<f64>().unwrap() * 1000.0) as u32, 1000).snap_to_standard();
    let spec = Spec { codec: Codec::H264, width: w, height: h, rate, quality: Quality::Standard, bitrate: None, sound: true, careful: false };
    let frames = (a[3].parse::<f64>().unwrap() * rate.as_f64()).round() as i64;
    let hz = a.get(4).map_or(440.0, |h| h.parse().unwrap());
    sample::card(out, spec, frames, Some((hz, |_| 1.0)), a.get(5).map(colour)).unwrap();
}
