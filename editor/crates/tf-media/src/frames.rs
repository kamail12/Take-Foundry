// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Frame-exact random access. An index tells which source frame is on screen at any instant, also for
//! variable frame rates, and the decoder then delivers exactly that frame and its successors.

use crate::os::{Reader, Stream, Surface};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tf_core::{CoreError, Rate, Result, TICKS_PER_SECOND, Ticks};

/// Presentation times of every frame, relative to the start of the file, and which are keyframes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameIndex {
    pub pts: Vec<Ticks>,
    pub keys: Vec<u32>,
}

impl FrameIndex {
    /// From times and keyframe marks in any order.
    pub fn new(mut found: Vec<(Ticks, bool)>) -> Result<Self> {
        found.sort_unstable();
        found.dedup_by_key(|f| f.0);
        if found.is_empty() {
            return Err(CoreError::new("unreadable_media", "The file has no video frames"));
        }
        let keys = found.iter().enumerate().filter(|(_, f)| f.1).map(|(i, _)| i as u32).collect();
        Ok(Self { pts: found.into_iter().map(|f| f.0).collect(), keys })
    }
    /// Frame on screen at `t`: the last one that starts at or before it.
    pub fn frame_at(&self, t: Ticks) -> usize {
        // Containers round timestamps, some to 1/600 of a second. That never spans a frame.
        let gap = (self.pts[self.pts.len() - 1] - self.pts[0]) / self.pts.len() as i64;
        let t = t + (gap / 8).clamp(TICKS_PER_SECOND / 10_000, TICKS_PER_SECOND / 500);
        self.pts.partition_point(|p| *p <= t).saturating_sub(1)
    }
    /// Frame whose time is closest to one reported by a decoder.
    fn nearest(&self, t: Ticks) -> usize {
        let i = self.pts.partition_point(|p| *p < t).min(self.pts.len() - 1);
        if i > 0 && t - self.pts[i - 1] < self.pts[i] - t { i - 1 } else { i }
    }
    pub fn key_before(&self, frame: usize) -> usize {
        self.keys[..self.keys.partition_point(|k| *k as usize <= frame)].last().map_or(0, |k| *k as usize)
    }
    /// Average rate.
    pub fn rate(&self) -> Rate {
        let (n, span) = (self.pts.len() as i128 - 1, (self.pts[self.pts.len() - 1] - self.pts[0]) as i128);
        if n < 1 || span <= 0 {
            return Rate::new(30, 1);
        }
        Rate::new(((n * TICKS_PER_SECOND as i128 * 1000 + span / 2) / span).clamp(1, 1_000_000) as u32, 1000)
    }
    /// True for a variable frame rate. A constant one varies by rounding only.
    pub fn uneven(&self) -> bool {
        let gaps = self.pts.windows(2).map(|w| w[1] - w[0]);
        let (lo, hi) = gaps.fold((i64::MAX, 0), |(l, h), g| (l.min(g), h.max(g)));
        // Millisecond containers round 16.67 ms to 16 or 17.
        self.pts.len() > 3 && hi - lo > TICKS_PER_SECOND * 21 / 10_000
    }
}

/// Size to decode at, `None` for the stored one.
pub type Scale = Option<(usize, usize)>;
type Key = (String, Scale);

struct Slot {
    key: Key,
    reader: Reader,
    next: usize,
    used: u64,
}

/// Running decoders plus a byte-bounded cache of recent frames.
pub struct Pictures {
    slots: Vec<Slot>,
    cache: HashMap<(Key, usize), (Arc<Surface>, u64)>,
    bytes: usize,
    clock: u64,
    last: Instant,
    pub max_bytes: usize,
    pub max_decoders: usize,
    /// How many earlier frames to keep when jumping back, so stepping backwards stays quick.
    pub lead: usize,
}

impl Pictures {
    pub fn new(max_bytes: usize, lead: usize) -> Self {
        Self { slots: vec![], cache: HashMap::new(), bytes: 0, clock: 0, last: Instant::now(), max_bytes, max_decoders: 8, lead }
    }

    fn slot(&mut self, key: &Key, s: &Stream, frame: usize, lead: usize) -> Result<usize> {
        // A new decoder has to begin at the last keyframe. One that is already past it, or nearly
        // there, always arrives first. Without this rule late playback would seek for ever.
        let key_frame = s.index.key_before(frame);
        let near = |next: usize| next <= frame && key_frame <= next + 24;
        let running = (0..self.slots.len()).filter(|i| self.slots[*i].key == *key && near(self.slots[*i].next));
        if let Some(i) = running.max_by_key(|i| self.slots[*i].next) {
            return Ok(i);
        }
        if self.slots.len() >= self.max_decoders {
            let oldest = (0..self.slots.len()).min_by_key(|i| self.slots[*i].used).unwrap();
            self.slots.swap_remove(oldest);
        }
        let start = frame.saturating_sub(lead).max(key_frame);
        self.slots.push(Slot { key: key.clone(), reader: s.read(start, key.1)?, next: start, used: self.clock });
        Ok(self.slots.len() - 1)
    }

    /// Starts a decoder ahead of time so a cut does not wait for it.
    pub fn prewarm(&mut self, id: &str, s: &Stream, frame: usize, scale: Scale) -> Result<()> {
        let key = (id.to_string(), scale);
        if !self.cache.contains_key(&(key.clone(), frame)) {
            self.clock += 1;
            let i = self.slot(&key, s, frame, 0)?;
            self.slots[i].used = self.clock;
        }
        Ok(())
    }

    /// Stops decoders that the last `requests` requests had no use for.
    pub fn retire(&mut self, requests: u64) {
        self.slots.retain(|s| self.clock - s.used <= requests);
    }

    /// Stops every decoder once nobody has asked for a picture for a while, and lets go of the frames.
    pub fn rest(&mut self, after: Duration) -> bool {
        let quiet = self.last.elapsed() >= after;
        if quiet {
            self.slots.clear();
            self.cache.clear();
            self.bytes = 0;
        }
        quiet
    }

    /// Pictures asked for so far.
    pub fn requests(&self) -> u64 {
        self.clock
    }

    pub fn decoders(&self) -> usize {
        self.slots.len()
    }

    fn keep(&mut self, key: &Key, n: usize, p: &Arc<Surface>) {
        self.bytes += p.bytes();
        if let Some((old, _)) = self.cache.insert((key.clone(), n), (p.clone(), self.clock)) {
            self.bytes -= old.bytes();
        }
        while self.bytes > self.max_bytes && self.cache.len() > 1 {
            let oldest = self.cache.iter().min_by_key(|((_, f), (_, used))| (*used, *f)).map(|(k, _)| k.clone()).unwrap();
            self.bytes -= self.cache.remove(&oldest).unwrap().0.bytes();
        }
    }

    /// Newest picture up to `frame`, for the damaged end of a file.
    fn earlier(&self, key: &Key, frame: usize) -> Option<Arc<Surface>> {
        self.cache.iter().filter(|((k, f), _)| k == key && *f <= frame).max_by_key(|((_, f), _)| *f).map(|(_, (p, _))| p.clone())
    }

    pub fn get(&mut self, id: &str, s: &Stream, frame: usize, scale: Scale) -> Result<Arc<Surface>> {
        self.get_from(id, s, frame, scale, self.lead)
    }

    /// `lead` frames before this one are decoded and kept as well, when a decoder has to start.
    pub fn get_from(&mut self, id: &str, s: &Stream, frame: usize, scale: Scale, lead: usize) -> Result<Arc<Surface>> {
        self.clock += 1;
        self.last = Instant::now();
        let clock = self.clock;
        let key = (id.to_string(), scale);
        if let Some((p, used)) = self.cache.get_mut(&(key.clone(), frame)) {
            *used = clock;
            // Still in use, even while a slow source repeats one frame.
            if let Some(slot) = self.slots.iter_mut().filter(|s| s.key == key && s.next > frame).min_by_key(|s| s.next) {
                slot.used = clock;
            }
            return Ok(p.clone());
        }
        let i = self.slot(&key, s, frame, lead)?;
        self.slots[i].used = clock;
        loop {
            let (at, p) = match self.slots[i].reader.read_next() {
                Ok(Some((at, p))) => (at, Arc::new(p)),
                other => {
                    self.slots.swap_remove(i);
                    let error = other.err().unwrap_or_else(|| CoreError::new("decode_failed", "The file has no more frames"));
                    return self.earlier(&key, frame).ok_or(error);
                }
            };
            let n = s.index.nearest(at);
            self.slots[i].next = n + 1;
            self.keep(&key, n, &p);
            if n == frame {
                return Ok(p);
            }
            if n > frame {
                // The decoder left this one out.
                return Ok(self.earlier(&key, frame).unwrap_or(p));
            }
        }
    }

    pub fn forget(&mut self, id: &str) {
        self.slots.retain(|s| s.key.0 != id);
        self.cache.retain(|(k, _), (p, _)| k.0 != id || { self.bytes -= p.bytes(); false });
    }
}
