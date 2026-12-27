// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Pictures and sound for whoever is watching: raw data for the window, JPEG for agents.

use crate::host::Host;
use crate::session::Session;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tf_core::*;
use tf_media::pixels::Pixels;
use tf_media::render::{Canvas, Options, Renderer, preview_size};

fn encode(c: &Canvas) -> Result<Vec<u8>> {
    let mut out = vec![];
    jpeg_encoder::Encoder::new(&mut out, 82)
        .encode(&c.data, c.w as u16, c.h as u16, jpeg_encoder::ColorType::Rgba)
        .map_err(|e| CoreError::new("encode_failed", e.to_string()))?;
    Ok(out)
}

fn outline(c: &mut Canvas, r: Region) {
    let at = |v: f64, max: usize| ((v * max as f64) as i64).clamp(0, max as i64 - 1) as usize;
    let (x0, y0, x1, y1) = (at(r.x, c.w), at(r.y, c.h), at(r.x + r.w, c.w), at(r.y + r.h, c.h));
    let thick = (c.w.max(c.h) / 320).max(2);
    for y in y0..=y1 {
        for x in x0..=x1 {
            if x < x0 + thick || x + thick > x1 || y < y0 + thick || y + thick > y1 {
                let i = (y * c.w + x) * 4;
                c.data[i..i + 4].copy_from_slice(&[255, 56, 45, 255]);
            }
        }
    }
}

/// Draws one still. Afterwards only the decoders of this frame and of the one before stay open:
/// jumping around a long film would otherwise collect them.
fn draw(r: &mut Renderer, p: &Project, seq: &Sequence, t: Ticks, (w, h): (usize, usize)) -> Result<Canvas> {
    let before = r.pictures.requests();
    let c = r.frame(p, seq, t, w, h, Options { strict: false });
    let used = r.pictures.requests() - before;
    r.pictures.retire(2 * used);
    c
}

/// Lends the session's renderer.
fn with<T>(s: &Session, f: impl FnOnce(&mut Renderer) -> Result<T>) -> Result<T> {
    let mut slot = s.still.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_none() {
        *slot = Some(Renderer::new(s.lib.clone(), 96, 6)?);
    }
    f(slot.as_mut().unwrap())
}

const GAP: usize = 6;

/// Columns of a sheet that is at most `size` wide and high, and the longer side of its pictures:
/// as large as they can be. `shape` is the size of one picture before.
fn layout(size: usize, count: usize, shape: (usize, usize)) -> (usize, usize) {
    let (w, h) = (shape.0 as f64, shape.1 as f64);
    let room = |n: usize| (size + GAP) as f64 / n as f64 - GAP as f64;
    let scale = |columns: usize| (room(columns) / w).min((room(count.div_ceil(columns)) - label(size) as f64) / h);
    let columns = (1..=count).max_by(|a, b| scale(*a).total_cmp(&scale(*b))).unwrap_or(1);
    (columns, ((scale(columns) * w.max(h) / 2.0) as usize * 2).max(64))
}

/// Height of the strip with the time over each picture. It has to stay readable when a model gets the sheet scaled down.
fn label(size: usize) -> usize {
    (size / 64).clamp(18, 34)
}

/// Puts pictures of one size side by side, each under its label.
pub fn sheet(s: &Session, pictures: &[Canvas], labels: &[String], size: usize) -> Result<Vec<u8>> {
    let [first, rest @ ..] = pictures else { return Err(CoreError::invalid("There is no picture")) };
    if rest.is_empty() {
        return encode(first);
    }
    let strip = label(size);
    let written = with(s, |r| Ok(labels.iter().map(|l| r.texts.line(l, strip as f64 * 0.72)).collect::<Vec<_>>()))?;
    let columns = layout(size, pictures.len(), (first.w, first.h)).0;
    let (w, h, rows) = (first.w, first.h + strip, pictures.len().div_ceil(columns));
    let (sw, sh) = (columns * (w + GAP) - GAP, rows * (h + GAP) - GAP);
    let mut sheet = Canvas { w: sw, h: sh, data: Pixels::zeroed(sw * sh * 4) };
    let mut put = |data: &[u8], (pw, ph): (usize, usize), (x, y): (usize, usize), wide: usize| {
        for row in 0..ph.min(sh - y) {
            let to = ((y + row) * sw + x) * 4;
            let wide = pw.min(wide) * 4;
            sheet.data[to..to + wide].copy_from_slice(&data[row * pw * 4..][..wide]);
        }
    };
    for (i, c) in pictures.iter().enumerate() {
        let (x, y) = (i % columns * (w + GAP), i / columns * (h + GAP));
        put(&c.data, (c.w, c.h), (x, y + strip), w);
        if let Some(l) = written.get(i) {
            put(&l.data, (l.w, l.h.min(strip)), (x, y + strip.saturating_sub(l.h) / 2), w);
        }
    }
    encode(&sheet)
}

/// Longer side of one picture in a sheet of this size.
pub fn cell(size: usize, count: usize, shape: (usize, usize)) -> usize {
    if count < 2 { size } else { layout(size.max(320), count, shape).1 }
}

pub fn jpeg(s: &Arc<Session>, p: &Project, times: &[Ticks], size: usize, mark: Option<Region>) -> Result<Vec<u8>> {
    let seq = p.active();
    let size = if times.len() > 1 { size.max(320) } else { size };
    let mut pictures = with(s, |renderer| {
        let each = preview_size(seq, cell(size, times.len(), (seq.width as usize, seq.height as usize)));
        times.iter().map(|t| draw(renderer, p, seq, *t, each)).collect::<Result<Vec<_>>>()
    })?;
    if let ([c], Some(r)) = (pictures.as_mut_slice(), mark) {
        outline(c, r);
    }
    // Both notations can be used as they are in the next command.
    let labels: Vec<String> = times.iter().map(|t| format!("{}  {}", tf_core::time::seconds_label(*t), crate::view::f(seq.rate, *t))).collect();
    sheet(s, &pictures, &labels, size)
}

/// One frame in the size of the sequence.
pub fn png(s: &Arc<Session>, p: &Project, t: Ticks) -> Result<Vec<u8>> {
    let seq = p.active();
    let c = with(s, |r| r.frame(p, seq, t, seq.width as usize, seq.height as usize, Options { strict: true }))?;
    tf_media::os::picture_file(c.w, c.h, &c.data, None)
}

/// Frame number, width and height as little-endian integers, then RGBA rows.
fn raw(frame: i64, c: &Canvas) -> Vec<u8> {
    let mut out = Vec::with_capacity(16 + c.data.len());
    out.extend(frame.to_le_bytes());
    out.extend((c.w as u32).to_le_bytes());
    out.extend((c.h as u32).to_le_bytes());
    out.extend(&c.data[..]);
    out
}

const RAW: &str = "application/octet-stream";

/// Binary answers for the window: `frame`, `due`, `pcm`, `peaks` and `thumbs`.
pub fn blob(h: &Arc<Host>, kind: &str, q: &HashMap<String, String>) -> Result<(&'static str, Vec<u8>)> {
    tf_media::os::hurry(true);
    let s = h.session()?;
    let text = |k: &str| q.get(k).map(String::as_str).ok_or_else(|| CoreError::invalid(format!("{k} is missing")));
    let number = |k: &str| text(k)?.parse::<i64>().map_err(|_| CoreError::invalid(format!("{k} is not a number")));
    let source = || {
        let p = s.project();
        let id = text("asset")?;
        s.lib.source(p.asset(id).ok_or_else(|| CoreError::not_found("Asset", id))?)
    };
    match kind {
        "frame" => {
            let p = match q.get("proposal") {
                Some(id) => s.state().proposals.get(id).map(|p| p.project.clone()).ok_or_else(|| CoreError::not_found("Proposal", id))?,
                None => s.project(),
            };
            let seq = p.active();
            let frame = number("frame")?.max(0);
            let size = preview_size(seq, number("size")?.clamp(64, 1920) as usize);
            let c = with(&s, |r| draw(r, &p, seq, seq.rate.frame_start(frame), size))?;
            Ok((RAW, raw(frame, &c)))
        }
        "due" => {
            let player = s.player.lock().unwrap().as_ref().filter(|(id, _)| Some(id) == q.get("player")).map(|(_, p)| p.clone());
            let player = player.ok_or_else(|| CoreError::new("stopped", "Playback has stopped"))?;
            // Nothing ready yet is an empty answer, not an error.
            let got = player.due(number("frame")?, Duration::from_millis(250));
            Ok((RAW, got.map_or(vec![], |(n, c)| raw(n, &c))))
        }
        "pcm" => {
            let p = s.project();
            let (from, len) = (number("from")?.max(0), number("len")?.clamp(1, 480_000) as usize);
            // A clip without readable sound stays silent in the preview.
            let sounds = |id: &str| Ok(s.lib.sound(&p, id).ok());
            let (samples, _) = tf_media::audio::mix(p.active(), &sounds, from, len)?;
            Ok((RAW, samples.iter().flat_map(|v| v.to_le_bytes()).collect()))
        }
        "peaks" => Ok((RAW, source()?.peaks()?.to_vec())),
        "thumbs" => Ok(("image/jpeg", source()?.thumbs()?)),
        _ => Err(CoreError::not_found("Data", kind)),
    }
}
