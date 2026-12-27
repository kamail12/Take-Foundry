// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Renders ahead of the playhead on its own thread. The interface asks for the frame it needs by
//! the sound clock. Late frames are skipped, so picture never falls behind sound.

use crate::library::Library;
use crate::render::{Canvas, Options, Renderer};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tf_core::{Project, TICKS_PER_SECOND};

type Ready = (i64, Arc<Canvas>);

pub struct Player {
    frames: Mutex<(Receiver<Ready>, Option<Ready>)>,
    wanted: Arc<AtomicI64>,
    stop: Arc<AtomicBool>,
    pub end: i64,
}

/// Pictures drawn at the same time.
const DEPTH: usize = 3;

impl Player {
    pub fn start(lib: Arc<Library>, project: Arc<Project>, sequence_id: &str, from: i64, w: usize, h: usize) -> Option<Self> {
        let seq = project.sequence(sequence_id)?.clone();
        let end = seq.rate.frame_at(seq.duration());
        let (tx, rx) = sync_channel(10);
        let (wanted, stop) = (Arc::new(AtomicI64::new(from)), Arc::new(AtomicBool::new(false)));
        let (want, halt) = (wanted.clone(), stop.clone());
        std::thread::spawn(move || {
            crate::os::hurry(true);
            let Ok(mut renderer) = Renderer::new(lib, 64, 0) else { return };
            let options = Options { strict: false };
            let mut n = from;
            // Pictures the graphics processor works on. The first one is wanted at once, later ones
            // overlap, so other programs that use it too do not slow every single picture down.
            let mut drawing = VecDeque::new();
            let mut depth = 0;
            loop {
                let more = n < end && !halt.load(Relaxed);
                if more {
                    n = n.max(want.load(Relaxed));
                    let t = seq.rate.frame_start(n);
                    let Ok(d) = renderer.begin(&project, &seq, t, w, h, options) else { return };
                    drawing.push_back((n, d));
                    renderer.prewarm(&project, &seq, t, 2 * TICKS_PER_SECOND, w, h, options);
                    renderer.pictures.retire(240);
                    n += 1;
                }
                if drawing.len() > if more { depth } else { 0 } {
                    let (at, d) = drawing.pop_front().unwrap();
                    let Ok(canvas) = d.finish() else { return };
                    if tx.send((at, Arc::new(canvas))).is_err() {
                        return;
                    }
                    depth = (depth + 1).min(DEPTH);
                } else if !more {
                    return;
                }
            }
        });
        Some(Self { frames: Mutex::new((rx, None)), wanted, stop, end })
    }

    /// Waits for the first picture, so sound does not start without it.
    pub fn ready(&self, wait: Duration) {
        let mut slot = self.frames.lock().unwrap();
        if slot.1.is_none() {
            slot.1 = slot.0.recv_timeout(wait).ok();
        }
    }

    /// Newest rendered frame that is due at `frame`, waiting briefly if none is ready.
    pub fn due(&self, frame: i64, wait: Duration) -> Option<Ready> {
        self.wanted.store(frame, Relaxed);
        let mut slot = self.frames.lock().unwrap();
        let mut best = None;
        loop {
            let next = match slot.1.take() {
                Some(f) => f,
                None => match slot.0.recv_timeout(if best.is_some() { Duration::ZERO } else { wait }) {
                    Ok(f) => f,
                    Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return best,
                },
            };
            if next.0 > frame {
                slot.1 = Some(next);
                return best;
            }
            best = Some(next);
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}
