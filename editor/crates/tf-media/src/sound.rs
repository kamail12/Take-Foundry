// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Sound of one source as 48 kHz stereo, decoded in pieces when somebody listens. Nothing is written
//! to the disk, and only the last few seconds stay in memory.

use crate::os::{SoundReader, SoundTrack};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use tf_core::Result;

pub const RATE: usize = 48_000;
/// Waveform resolution.
pub const PEAKS_PER_SECOND: usize = 100;
/// One second, so that a piece starts on a whole sample at every sample rate.
const PIECE: i64 = RATE as i64;
/// Pieces kept per source, about 9 MB.
const KEPT: usize = 24;

/// Changing the tempo cuts sound into overlapping grains of this many samples and lays them out again.
const HOP: i64 = 960;
/// How far a grain may move to meet its neighbour in phase.
const SEARCH: i64 = 480;
/// Every so many grains the search starts afresh, so any place can be reached without all before it.
const GRAINS: i64 = 500;

/// Chosen grain positions per speed and group.
type Grains = HashMap<(u64, i64), Arc<Vec<i64>>>;

#[derive(Debug)]
pub struct Sound {
    track: SoundTrack,
    pieces: Mutex<Pieces>,
    grains: Mutex<Grains>,
}

#[derive(Debug, Default)]
struct Pieces {
    held: HashMap<i64, (Arc<Vec<f32>>, u64)>,
    clock: u64,
    /// A decoder that is about to deliver piece `n`, with samples it has read too far.
    running: Option<Running>,
}

#[derive(Debug)]
struct Running {
    next: i64,
    reader: SoundReader,
    rest: Vec<(i64, Vec<f32>)>,
    ended: bool,
}

/// Copies what overlaps from `(at, samples)` into the piece that starts at `from`.
fn lay(piece: &mut [f32], from: i64, at: i64, samples: &[f32]) {
    let to = from + piece.len() as i64 / 2;
    let (a, b) = (at.max(from), (at + samples.len() as i64 / 2).min(to));
    if a < b {
        piece[(a - from) as usize * 2..(b - from) as usize * 2].copy_from_slice(&samples[(a - at) as usize * 2..(b - at) as usize * 2]);
    }
}

impl Running {
    fn piece(&mut self) -> Result<Vec<f32>> {
        let (from, to) = (self.next * PIECE, (self.next + 1) * PIECE);
        let mut out = vec![0f32; PIECE as usize * 2];
        self.rest.retain(|(at, s)| {
            lay(&mut out, from, *at, s);
            at + s.len() as i64 / 2 > to
        });
        while !self.ended && self.rest.is_empty() {
            match self.reader.read_next()? {
                None => self.ended = true,
                Some((at, s)) => {
                    lay(&mut out, from, at, &s);
                    if at + s.len() as i64 / 2 > to {
                        self.rest.push((at, s));
                    }
                }
            }
        }
        self.next += 1;
        Ok(out)
    }
}

impl Sound {
    pub fn open(path: &Path) -> Result<Self> {
        Ok(Self { track: SoundTrack::open(path)?, pieces: Mutex::default(), grains: Mutex::default() })
    }

    fn piece(&self, n: i64) -> Result<Arc<Vec<f32>>> {
        let mut p = self.pieces.lock().unwrap();
        p.clock += 1;
        let clock = p.clock;
        if let Some((s, used)) = p.held.get_mut(&n) {
            *used = clock;
            return Ok(s.clone());
        }
        // Going a little further is quicker than starting again.
        if !p.running.as_ref().is_some_and(|r| (r.next..=r.next + 3).contains(&n)) {
            // Decoders need a run-up before they are exact, so one piece goes to waste.
            let first = (n - 1).max(0);
            p.running = Some(Running { next: first, reader: self.track.read(first * PIECE)?, rest: vec![], ended: false });
        }
        let mut run = p.running.take().unwrap();
        let warm = run.next;
        loop {
            let at = run.next;
            let made = Arc::new(run.piece()?);
            if at == n || at > warm {
                p.held.insert(at, (made.clone(), clock));
            }
            if at == n {
                while p.held.len() > KEPT {
                    let oldest = *p.held.iter().min_by_key(|(_, v)| v.1).unwrap().0;
                    p.held.remove(&oldest);
                }
                p.running = Some(run);
                return Ok(made);
            }
        }
    }

    /// Fills `out` with stereo from sample `from` on. Silence where there is no sound.
    pub fn read(&self, from: i64, out: &mut [f32]) -> Result<()> {
        out.fill(0.0);
        let to = from + out.len() as i64 / 2;
        for n in from.max(0).div_euclid(PIECE)..(to + PIECE - 1).div_euclid(PIECE).max(0) {
            lay(out, from, n * PIECE, &self.piece(n)?);
        }
        Ok(())
    }

    /// Mono samples for comparing.
    fn mono(&self, from: i64, len: i64) -> Result<Vec<f32>> {
        let mut s = vec![0f32; len as usize * 2];
        self.read(from, &mut s)?;
        Ok(s.chunks_exact(2).map(|p| p[0] + p[1]).collect())
    }

    /// Source positions of the grains of one group. Each grain moves a little so that it continues
    /// the wave of the one before, which keeps the pitch.
    fn group(&self, speed: f64, g: i64) -> Result<Arc<Vec<i64>>> {
        if let Some(v) = self.grains.lock().unwrap().get(&(speed.to_bits(), g)) {
            return Ok(v.clone());
        }
        let ideal = |k: i64| ((k + 1) as f64 * HOP as f64 * speed).round() as i64 - HOP;
        let mut at = Vec::with_capacity(GRAINS as usize);
        at.push(ideal(g * GRAINS));
        for k in g * GRAINS + 1..(g + 1) * GRAINS {
            let goal = self.mono(at[at.len() - 1] + HOP, HOP)?;
            let near = self.mono(ideal(k) - SEARCH, HOP + 2 * SEARCH)?;
            let match_at = |d: usize, step: usize| {
                let (mut dot, mut own) = (0f32, 1e-6f32);
                for i in (0..HOP as usize).step_by(step) {
                    let v = near[d + i];
                    dot += v * goal[i];
                    own += v * v;
                }
                dot / own.sqrt()
            };
            let best = |list: &mut dyn Iterator<Item = usize>, step| list.map(|d| (d, match_at(d, step))).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0;
            let rough = best(&mut (0..=2 * SEARCH as usize).step_by(6), 6);
            let fine = best(&mut (rough.saturating_sub(5)..=(rough + 5).min(2 * SEARCH as usize)), 2);
            // Silence matches everywhere equally. Then the place in the middle is right.
            let quiet = goal.iter().all(|v| v.abs() < 1e-4);
            at.push(ideal(k) + if quiet { 0 } else { fine as i64 - SEARCH });
        }
        let at = Arc::new(at);
        self.grains.lock().unwrap().insert((speed.to_bits(), g), at.clone());
        Ok(at)
    }

    /// Like `read` for sound played `speed` times as fast at its natural pitch. Positions count
    /// samples of the result: sample `n` plays what the source has at `n * speed`.
    pub fn read_at(&self, speed: f64, from: i64, out: &mut [f32]) -> Result<()> {
        if speed == 1.0 {
            return self.read(from, out);
        }
        out.fill(0.0);
        let to = from + out.len() as i64 / 2;
        let mut grain = vec![0f32; HOP as usize * 4];
        for k in from.div_euclid(HOP) - 1..=(to - 1).div_euclid(HOP) {
            let at = self.group(speed, k.div_euclid(GRAINS))?[k.rem_euclid(GRAINS) as usize];
            self.read(at, &mut grain)?;
            for (i, s) in grain.chunks_exact(2).enumerate() {
                let n = k * HOP + i as i64 - from;
                if n >= 0 && n < to - from {
                    let w = 0.5 - 0.5 * ((i as f32 + 0.5) / HOP as f32 * std::f32::consts::PI).cos();
                    out[n as usize * 2] += s[0] * w;
                    out[n as usize * 2 + 1] += s[1] * w;
                }
            }
        }
        Ok(())
    }

    /// Loudest sample per 10 ms, 0 to 255, over the whole source.
    pub fn peaks(&self, seconds: f64, cancel: &dyn Fn() -> bool) -> Result<Vec<u8>> {
        let step = RATE / PEAKS_PER_SECOND;
        let mut out = vec![0f32; (seconds * PEAKS_PER_SECOND as f64).ceil() as usize];
        let mut reader = self.track.read(0)?;
        while let Some((at, samples)) = reader.read_next()? {
            for (i, s) in samples.chunks_exact(2).enumerate() {
                let Some(slot) = usize::try_from(at + i as i64).ok().and_then(|n| out.get_mut(n / step)) else { continue };
                *slot = slot.max(s[0].abs()).max(s[1].abs());
            }
            if cancel() {
                return Err(tf_core::CoreError::new("cancelled", "Stopped"));
            }
        }
        Ok(out.into_iter().map(|p| (p * 255.0).min(255.0) as u8).collect())
    }
}
