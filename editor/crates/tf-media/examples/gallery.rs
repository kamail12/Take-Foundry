// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Draws one frame of a project for each list of operations and puts them on one sheet.
//! cargo run --release -p tf-media --example gallery -- OUT.png WIDTH COLUMNS FILE.json [MEDIA...]
//! FILE.json: [{ "name": "...", "at": "15f", "ops": [...] }]. Media are assets "a", "b" and so on.
use std::sync::Arc;
use tf_core::*;
use tf_media::os::picture_file;
use tf_media::render::{Options, Renderer};
use tf_media::{Library, probe};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (w, columns): (usize, usize) = (a[1].parse().unwrap(), a[2].parse().unwrap());
    let list: Vec<serde_json::Value> = serde_json::from_slice(&std::fs::read(&a[3]).unwrap()).unwrap();
    let assets: Vec<Asset> = a[4..].iter().zip('a'..).map(|(path, id)| {
        let p = probe::probe(path.as_ref()).unwrap();
        Asset { id: id.into(), kind: p.kind, name: id.into(), path: path.clone(), fingerprint: p.fingerprint, duration: p.duration, video: p.video, audio: p.audio, origin: None }
    }).collect();
    let lib = Arc::new(Library::new(std::env::temp_dir().join("takefoundry-gallery"), "/".into()).unwrap());
    let mut r = Renderer::new(lib, 256, 0).unwrap();
    let h = w * 9 / 16;
    let rows = list.len().div_ceil(columns);
    let mut sheet = vec![0u8; w * columns * h * rows * 4];
    for (i, one) in list.iter().enumerate() {
        let mut p = Project::new("p".into(), "Gallery", 1920, 1080, Rate::new(30, 1));
        p.assets = assets.clone();
        let steps: Vec<ops::Step> = serde_json::from_value(one["ops"].clone()).unwrap();
        let p = ops::apply(&p, &steps, &ops::Stamp { author: Author::User, at: String::new() }).unwrap_or_else(|e| panic!("{}: {e}", one["name"])).0;
        let t = time::parse_time(one["at"].as_str().unwrap(), p.active().rate).unwrap();
        let began = std::time::Instant::now();
        let c = r.frame(&p, p.active(), t, w, h, Options { strict: true }).unwrap();
        println!("{} {:.1} ms", one["name"], began.elapsed().as_secs_f64() * 1000.0);
        for y in 0..h {
            let to = ((i / columns * h + y) * w * columns + i % columns * w) * 4;
            sheet[to..to + w * 4].copy_from_slice(&c.data[y * w * 4..(y + 1) * w * 4]);
        }
    }
    std::fs::write(&a[0], picture_file(w * columns, h * rows, &sheet, None).unwrap()).unwrap();
}
