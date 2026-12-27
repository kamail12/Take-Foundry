// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! The mixer. Preview and export call the same code, and any stretch of the time line sounds the same
//! whether it is mixed alone or as part of the whole.

pub use crate::sound::{PEAKS_PER_SECOND, RATE, Sound};
use std::sync::Arc;
use tf_core::eval::{audible_tracks, dissolve_half};
use tf_core::time::TICKS_PER_SAMPLE;
use tf_core::*;

const BLOCK: i64 = 480;

pub fn gain(db: f64) -> f32 {
    if db <= -96.0 { 0.0 } else { 10f64.powf(db / 20.0) as f32 }
}

fn sample(t: Ticks) -> i64 {
    t.div_euclid(TICKS_PER_SAMPLE)
}

/// Supplies the sound of an asset. `None` leaves its clips silent, which only a preview may do.
pub type Sounds<'a> = dyn Fn(&str) -> Result<Option<Arc<Sound>>> + 'a;

/// Samples `[from, to)` of the time line as the clip plays them, without any gain.
fn heard(c: &Clip, sound: &Sound, from: i64, to: i64) -> Result<Vec<f32>> {
    let mut own = vec![0f32; (to - from) as usize * 2];
    if c.speed == 0.0 {
        return Ok(own);
    }
    let into = from - sample(c.start);
    let place = |t: Ticks| (sample(t) as f64 / c.speed).round() as i64;
    if c.reverse {
        sound.read_at(c.speed, place(c.source_out()) - into - (to - from), &mut own)?;
        let mut pairs: Vec<[f32; 2]> = own.chunks_exact(2).map(|p| [p[0], p[1]]).collect();
        pairs.reverse();
        own = pairs.concat();
    } else {
        sound.read_at(c.speed, place(c.source_in) + into, &mut own)?;
    }
    Ok(own)
}

/// One track without mute, solo or ducking, `[from, from + out.len() / 2)` in samples.
fn track_into(track: &Track, sounds: &Sounds, from: i64, out: &mut [f32]) -> Result<()> {
    let to = from + out.len() as i64 / 2;
    let clips = &track.clips;
    for (i, c) in clips.iter().enumerate() {
        let before = dissolve_half(clips, i);
        let after = if i + 1 < clips.len() { dissolve_half(clips, i + 1) } else { 0 };
        let (a, b) = (sample(c.start - before), sample(c.end() + after));
        let Some(asset) = c.asset_id().filter(|_| a < to && b > from) else { continue };
        let (first, last) = (a.max(from), b.min(to));
        let Some(sound) = sounds(asset)? else { continue };
        let own = heard(c, &sound, first, last)?;
        let (start, end) = (sample(c.start), sample(c.end()));
        let moving = c.motion.iter().any(|m| m.property.is_sound());
        let level = |n: i64| {
            let s = if moving { c.state_at(n * TICKS_PER_SAMPLE) } else { c.base() };
            let g = gain(s.gain_db + track.gain_db);
            [g * (1.0 - s.pan as f32).min(1.0), g * (1.0 + s.pan as f32).min(1.0)]
        };
        let fixed = level(start);
        let (fade_in, fade_out) = (sample(c.fade_in), sample(c.fade_out));
        let (lead, tail) = (sample(2 * before), sample(2 * after));
        let curve = |n: i64, len: i64| ((n as f32 + 0.5) / len as f32 * std::f32::consts::FRAC_PI_2).sin();
        const STEP: i64 = 64;
        let (mut left, mut right) = (fixed, fixed);
        for n in first..last {
            let mut now = fixed;
            if moving {
                // Exact at every 64th sample, straight lines between them.
                let k = n.rem_euclid(STEP);
                if k == 0 || n == first {
                    (left, right) = (level(n - k), level(n - k + STEP));
                }
                let f = k as f32 / STEP as f32;
                now = [left[0] + (right[0] - left[0]) * f, left[1] + (right[1] - left[1]) * f];
            }
            let mut g = 1.0;
            // Equal-power dissolve over the cut, sine-shaped fades at the ends.
            if n - a < lead {
                g *= curve(n - a, lead);
            } else if n - start < fade_in {
                g *= curve((n - start).max(0), fade_in);
            }
            if b - n <= tail {
                g *= curve(b - 1 - n, tail);
            } else if end - n <= fade_out {
                g *= curve((end - 1 - n).max(0), fade_out);
            }
            let (i, k) = ((n - from) as usize * 2, (n - first) as usize * 2);
            out[i] += own[k] * g * now[0];
            out[i + 1] += own[k + 1] * g * now[1];
        }
    }
    Ok(())
}

/// Gain that lowers a track around the moments when its triggers are audible. It depends only on
/// nearby sound, so any chunk of the timeline gives the same result as a full pass.
fn ducking(seq: &Sequence, duck: &Duck, audible: &[&Track], sounds: &Sounds, from: i64, len: usize) -> Result<Vec<f32>> {
    let (attack, release) = (sample(duck.attack).max(1), sample(duck.release).max(1));
    const HOLD: i64 = 7200; // 150 ms, bridges the gaps between words
    let first = (from - release - HOLD).div_euclid(BLOCK);
    let last = (from + len as i64 + attack).div_euclid(BLOCK) + 1;
    let mut bus = vec![0f32; ((last - first) * BLOCK * 2) as usize];
    for t in audible.iter().filter(|t| duck.by.contains(&t.id)) {
        track_into(t, sounds, first * BLOCK, &mut bus)?;
    }
    let _ = seq;
    let threshold = gain(duck.threshold_db).powi(2);
    let on: Vec<bool> = bus.chunks(BLOCK as usize * 2).map(|b| b.iter().map(|s| s * s).sum::<f32>() / b.len() as f32 > threshold).collect();
    let n = on.len();
    let (mut since, mut until) = (vec![i64::MAX / 4; n], vec![i64::MAX / 4; n]);
    for i in 0..n {
        since[i] = if on[i] { 0 } else if i > 0 { since[i - 1] + BLOCK } else { i64::MAX / 4 };
        let j = n - 1 - i;
        until[j] = if on[j] { 0 } else if j + 1 < n { until[j + 1] + BLOCK } else { i64::MAX / 4 };
    }
    let depth = |i: usize| {
        let ahead = 1.0 - until[i] as f64 / attack as f64;
        let behind = 1.0 - (since[i] - HOLD).max(0) as f64 / release as f64;
        tf_core::eval::smooth(ahead.max(behind)) * duck.amount_db
    };
    let blocks: Vec<f32> = (0..n).map(|i| gain(depth(i))).collect();
    Ok((0..len as i64)
        .map(|k| {
            let at = from + k - first * BLOCK - BLOCK / 2;
            let i = at.div_euclid(BLOCK).clamp(0, n as i64 - 1) as usize;
            let f = at.rem_euclid(BLOCK) as f32 / BLOCK as f32;
            blocks[i] + (blocks[(i + 1).min(n - 1)] - blocks[i]) * f
        })
        .collect())
}

#[derive(Debug, Default, Clone, Copy, PartialEq, serde::Serialize)]
pub struct Levels {
    /// Highest level before limiting, in dBFS.
    pub peak: f32,
    /// Samples that would have clipped.
    pub over: u64,
}

/// Mixes `len` stereo frames starting at sample `from` of the timeline.
pub fn mix(seq: &Sequence, sounds: &Sounds, from: i64, len: usize) -> Result<(Vec<f32>, Levels)> {
    let mut out = vec![0f32; len * 2];
    let audible = audible_tracks(seq);
    for track in &audible {
        match &track.duck {
            Some(d) => {
                let mut own = vec![0f32; len * 2];
                track_into(track, sounds, from, &mut own)?;
                let g = ducking(seq, d, &audible, sounds, from, len)?;
                for (i, s) in own.iter().enumerate() {
                    out[i] += s * g[i / 2];
                }
            }
            None => track_into(track, sounds, from, &mut out)?,
        }
    }
    let mut levels = Levels::default();
    for s in &mut out {
        levels.peak = levels.peak.max(s.abs());
        levels.over += (s.abs() > 1.0) as u64;
        *s = s.clamp(-1.0, 1.0);
    }
    Ok((out, levels))
}

/// Pauses in the sound of an asset, from its waveform.
pub fn silences(peaks: &[u8], threshold_db: f64, min: Ticks) -> Vec<(Ticks, Ticks)> {
    let limit = (gain(threshold_db) * 255.0).max(1.0) as u8;
    let step = TICKS_PER_SECOND / PEAKS_PER_SECOND as i64;
    let (mut out, mut from) = (vec![], None);
    for (i, p) in peaks.iter().chain([&255]).enumerate() {
        let at = i as i64 * step;
        match (from, *p < limit) {
            (None, true) => from = Some(at),
            (Some(a), false) => {
                if at - a >= min {
                    out.push((a, at));
                }
                from = None;
            }
            _ => {}
        }
    }
    out
}
