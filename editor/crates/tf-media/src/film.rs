// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! A finished film on its own: as a project with one clip, so everything that works on a timeline
//! works on it as well, and next to the film it was made from, to see what was lost.

use crate::library::Library;
use crate::probe::probe;
use crate::render::{Canvas, Options, Renderer};
use serde::Serialize;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use tf_core::ops::{self, Op};
use tf_core::*;

/// The file as the only clip of a sequence in its own size and rate.
pub fn as_project(path: &Path) -> Result<Project> {
    let p = probe(path)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let Some(v) = p.video.clone().filter(|_| p.kind == AssetKind::Video) else {
        return Err(CoreError::invalid(format!("{name} is not a film")));
    };
    let rate = [v.rate, v.rate.snap_to_standard(), Rate::new((v.rate.as_f64().round() as u32).max(1), 1)].into_iter().find(|r| r.is_exact()).unwrap_or(Rate::new(30, 1));
    let even = |v: u32| (v.div_ceil(2) * 2).clamp(16, 8192);
    let mut project = Project::new("film".into(), &name, even(v.width), even(v.height), rate);
    // The same for the same content, so that other films never pass for this one.
    let id = format!("film-{}", p.fingerprint.sha256.get(..16).unwrap_or_default());
    project.assets.push(Asset { id: id.clone(), kind: p.kind, name, path: path.to_string_lossy().into_owned(), fingerprint: p.fingerprint, duration: p.duration, video: p.video, audio: p.audio, origin: None });
    let whole: Op = serde_json::from_value(serde_json::json!({ "type": "clip.insert", "assetId": id, "start": "0f" })).expect("an operation");
    Ok(ops::apply(&project, &[whole.into()], &ops::Stamp { author: Author::User, at: String::new() })?.0)
}

/// How close a film is to what it was made from. 1 is the same picture.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Likeness {
    /// Structural similarity of brightness, the mean of several frames spread over the film.
    pub ssim: f64,
    /// The same at a quarter of the size. Grain averages out there, damage stays.
    pub shapes: f64,
    pub worst: f64,
    /// Time of the worst one in the new film.
    pub worst_at: String,
    pub verdict: &'static str,
}

/// Frames that are compared.
const COMPARED: i64 = 12;

/// Compares `made` with the sequence it shows. Its first frame lies at `from`.
pub fn likeness(lib: &Arc<Library>, p: &Project, seq: &Sequence, from: Ticks, made: &Path, (w, h): (usize, usize), stop: &AtomicBool) -> Result<Likeness> {
    let q = as_project(made)?;
    // A library of its own: the file still gets its final name, and nobody should look for it here.
    let own = Arc::new(Library::new(lib.cache_dir(), made.parent().unwrap_or(made).to_path_buf())?);
    let (mut before, mut after) = (Renderer::new(lib.clone(), 32, 0)?, Renderer::new(own, 32, 0)?);
    let (now, o) = (q.active(), Options { strict: true });
    let total = now.rate.frame_at(now.duration());
    let (mut sum, mut shapes, mut worst, mut count) = (0.0, 0.0, (f64::MAX, 0), 0);
    let mut last = -1;
    for i in 0..COMPARED {
        let n = total * (2 * i + 1) / (2 * COMPARED);
        if n == last || stop.load(Relaxed) {
            continue;
        }
        last = n;
        let t = now.rate.frame_start(n);
        let (a, b) = (Gray::of(&before.frame(p, seq, from + t, w, h, o)?), Gray::of(&after.frame(&q, now, t, w, h, o)?));
        let s = ssim(&a, &b);
        (sum, shapes, count) = (sum + s, shapes + ssim(&a.quarter(), &b.quarter()), count + 1);
        if s < worst.0 {
            worst = (s, t);
        }
        before.pictures.retire(1);
        after.pictures.retire(1);
    }
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    let (mean, shapes) = (sum / count.max(1) as f64, shapes / count.max(1) as f64);
    // No encoder keeps grain in a small file, and few people miss it. So the rest of the picture decides.
    let grain = shapes - mean > 0.05;
    let verdict = match (mean, shapes) {
        (0.98.., _) => "looks like the original",
        (0.95.., _) => "small losses, in fine detail and fast movement",
        (_, 0.97..) if grain => "the grain is gone, the rest is close to the original",
        (0.9.., _) => "visible losses",
        (_, 0.94..) if grain => "visible losses",
        _ => "poor picture",
    };
    Ok(Likeness { ssim: round(mean), shapes: round(shapes), worst: round(worst.0), worst_at: tf_core::time::seconds_label(worst.1), verdict })
}

/// The brightness of a picture.
struct Gray {
    w: usize,
    h: usize,
    data: Vec<f32>,
}

impl Gray {
    fn of(c: &Canvas) -> Self {
        // In the narrow range that films use, so the numbers can be compared with other tools.
        let part = 219.0 / 255.0;
        let data = c.data.as_chunks::<4>().0.iter().map(|p| 16.0 + part * (0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32)).collect();
        Self { w: c.w, h: c.h, data }
    }
    fn quarter(&self) -> Self {
        let (w, h) = (self.w / 4, self.h / 4);
        let mean = |x: usize, y: usize| (0..4).flat_map(|r| &self.data[(y * 4 + r) * self.w + x * 4..][..4]).sum::<f32>() / 16.0;
        Self { w, h, data: (0..w * h).map(|i| mean(i % w, i / w)).collect() }
    }
}

/// The usual measure: windows of 8 x 8 pixels, four apart.
fn ssim(a: &Gray, b: &Gray) -> f64 {
    let (w, h, a, b) = (a.w, a.h, &a.data, &b.data);
    let (c1, c2) = ((0.01f32 * 255.0).powi(2), (0.03f32 * 255.0).powi(2));
    let (mut sum, mut count) = (0.0, 0u32);
    for y in (0..=h.saturating_sub(8)).step_by(4) {
        for x in (0..=w.saturating_sub(8)).step_by(4) {
            let (mut sa, mut sb, mut aa, mut bb, mut ab) = (0f32, 0f32, 0f32, 0f32, 0f32);
            for row in y..y + 8 {
                let at = row * w + x;
                for (p, q) in a[at..at + 8].iter().zip(&b[at..at + 8]) {
                    sa += p;
                    sb += q;
                    aa += p * p;
                    bb += q * q;
                    ab += p * q;
                }
            }
            let (ma, mb) = (sa / 64.0, sb / 64.0);
            let (va, vb, cov) = (aa / 64.0 - ma * ma, bb / 64.0 - mb * mb, ab / 64.0 - ma * mb);
            sum += ((2.0 * ma * mb + c1) * (2.0 * cov + c2) / ((ma * ma + mb * mb + c1) * (va + vb + c2))) as f64;
            count += 1;
        }
    }
    sum / count.max(1) as f64
}
