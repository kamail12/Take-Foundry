// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Draws consecutive preview frames as fast as possible.
//! cargo run --release -p tf-media --example speed -- PROJECT_FOLDER FROM_FRAME COUNT [LONG_SIDE]
use std::sync::Arc;
use tf_core::{Project, TICKS_PER_SECOND};
use tf_media::render::{Options, Renderer, preview_size};
use tf_media::Library;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let dir = std::path::PathBuf::from(&a[0]);
    let number = |i: usize, d: i64| a.get(i).map_or(d, |v| v.parse().unwrap());
    let file = if dir.join("autosave.json").exists() { "autosave.json" } else { "project.json" };
    let p: Project = serde_json::from_slice(&std::fs::read(dir.join(file)).unwrap()).unwrap();
    let cache = std::env::temp_dir().join("takefoundry-speed");
    let lib = Arc::new(Library::new(cache, dir).unwrap());
    let seq = p.active();
    let (w, h) = preview_size(seq, number(3, 960) as usize);
    let options = Options { strict: false };
    let mut r = Renderer::new(lib, 64, 0).unwrap();
    let (from, count) = (number(1, 0), number(2, 600));
    r.frame(&p, seq, seq.rate.frame_start(from), w, h, options).unwrap();
    let (began, mut worst, mut most) = (std::time::Instant::now(), 0.0f64, 0);
    for n in from + 1..=from + count {
        let t = seq.rate.frame_start(n);
        let one = std::time::Instant::now();
        r.frame(&p, seq, t, w, h, options).unwrap();
        let took = one.elapsed().as_secs_f64();
        worst = worst.max(took);
        if took > 0.03 {
            eprintln!("frame {n}: {:.0} ms", took * 1000.0);
        }
        r.prewarm(&p, seq, t, TICKS_PER_SECOND, w, h, options);
        r.pictures.retire(240);
        most = most.max(r.pictures.decoders());
    }
    let s = began.elapsed().as_secs_f64();
    println!("{w}x{h}: {count} frames in {s:.2} s, {:.0} per second, slowest {:.0} ms, {most} decoders", count as f64 / s, worst * 1000.0);
}
