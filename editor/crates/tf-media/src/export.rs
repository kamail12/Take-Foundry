// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Writes a range as a film file. Pictures go from the decoder over the graphics processor to the
//! encoder a few at a time, and sound is mixed along the way, so neither memory nor disk use grows
//! with the length of the film. The result appears under its final name only after it has been read
//! back and checked.

use crate::audio::{self, Levels, mix};
use crate::gpu::{Gpu, Ticket};
use crate::film::{Likeness, likeness};
use crate::library::Library;
use crate::os::{Codec, Encoder, Quality, Spec, Stream, Surface};
use crate::probe::io;
use crate::render::{Options, Renderer};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel, sync_channel};
use tf_core::time::TICKS_PER_SAMPLE;
use tf_core::*;

#[derive(Clone, Debug)]
pub struct Request {
    pub sequence_id: String,
    pub start: Ticks,
    pub end: Ticks,
    /// Final file. Must not exist unless `overwrite`.
    pub out: PathBuf,
    pub width: usize,
    pub height: usize,
    /// Frames per second of the file, the sequence's own when `None`. Movement is worked out for
    /// every frame, so a higher rate is smoother.
    pub rate: Option<Rate>,
    pub codec: Codec,
    pub quality: Quality,
    /// Megabits per second instead of a quality.
    pub bitrate: Option<f64>,
    /// The most bytes the file may take. It gets the best picture that fits, instead of a quality or a bit rate.
    pub limit: Option<u64>,
    pub overwrite: bool,
}

impl Request {
    pub fn spec(&self, rate: Rate) -> Spec {
        Spec { codec: self.codec, width: self.width, height: self.height, rate, quality: self.quality, bitrate: self.bitrate, sound: true, careful: false }
    }
    /// The best this codec does in this size. More bits would not show.
    fn finest(&self, rate: Rate) -> Spec {
        Spec { quality: Quality::High, bitrate: None, careful: true, ..self.spec(rate) }
    }
    /// What fills the limit: a bit rate, or the finest quality when there is room for it.
    pub fn fitting(&self, rate: Rate, limit: u64, seconds: f64) -> Spec {
        let (finest, full) = (self.finest(rate), self.filling(rate, limit, seconds));
        if full.bits() >= finest.bits() { finest } else { full }
    }
    /// The bit rate that fills the limit.
    fn filling(&self, rate: Rate, limit: u64, seconds: f64) -> Spec {
        let finest = self.finest(rate);
        // Tables of the file: a few bytes for every picture and every packet of sound.
        let tables = rate.as_f64() * 16.0 * 8.0 + 3000.0;
        let room = limit as f64 * 8.0 / seconds.max(0.01) - tables;
        let with = |b: f64| Spec { bitrate: Some(b), ..finest };
        let picture = |sound: u32| room * 0.985 - sound as f64;
        // Sound gives way as the picture gets smaller.
        let bits = [192_000, 128_000, 96_000, 64_000].into_iter().find(|s| with(picture(*s) / 1e6).sound_bits() == *s).map_or(picture(64_000), picture);
        with(bits.max(1000.0) / 1e6)
    }
}

#[derive(Debug, Default)]
pub struct Progress {
    pub done: AtomicI64,
    pub total: AtomicI64,
    pub cancel: AtomicBool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub file: PathBuf,
    pub width: usize,
    pub height: usize,
    pub fps: f64,
    pub frames: i64,
    /// Frames that went from the source to the encoder bit by bit.
    pub untouched: i64,
    pub seconds: f64,
    pub bytes: u64,
    pub codec: &'static str,
    pub elapsed: f64,
    pub levels: Levels,
    /// With a limit: how often the film was made until it fitted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub takes: Option<usize>,
    /// With a limit: how much of the picture is left.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub likeness: Option<Likeness>,
}

/// Pictures drawn ahead of the encoder, at 1080p. Larger ones take longer and need fewer.
const AHEAD: usize = 8;

fn cancelled() -> CoreError {
    CoreError::new("cancelled", "Export cancelled")
}

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// A finished file under its temporary name.
struct Made {
    part: Temp,
    bytes: u64,
    untouched: i64,
    levels: Levels,
}

/// Room to ask for before starting. A full disk halfway through is worse than an early refusal.
pub fn bytes_needed(spec: &Spec, seconds: f64) -> u64 {
    (spec.bits() / 8.0 * seconds * 1.6 + seconds * 48_000.0) as u64 + (16 << 20)
}

struct Range {
    from: Ticks,
    total: i64,
    rate: Rate,
}

impl Range {
    fn at(&self, n: i64) -> Ticks {
        self.from + self.rate.frame_start(n)
    }
}

pub fn export(lib: &Arc<Library>, project: &Project, r: &Request, progress: &Progress) -> Result<Report> {
    let began = std::time::Instant::now();
    let seq = project.sequence(&r.sequence_id).ok_or_else(|| CoreError::not_found("Sequence", &r.sequence_id))?;
    let grid = |t: Ticks| seq.rate.frame_start(seq.rate.frame_at(t));
    let (from, to) = (grid(r.start), grid(r.end.min(seq.duration())));
    let rate = r.rate.unwrap_or(seq.rate);
    let total = ((to - from) as f64 / rate.frame_ticks() as f64).round() as i64;
    if to <= from || total <= 0 {
        return Err(CoreError::new("empty_range", "There is nothing to export in this range"));
    }
    let range = Range { from, total, rate };
    progress.done.store(0, Relaxed);
    progress.total.store(total, Relaxed);
    if r.out.exists() && !r.overwrite {
        return Err(CoreError::new("file_exists", format!("{} already exists", r.out.display())));
    }
    let dir = r.out.parent().filter(|d| d.is_dir()).ok_or_else(|| CoreError::new("io_error", "The export folder does not exist"))?;
    let seconds = tf_core::time::to_seconds(rate.frame_start(total));
    let need = r.limit.map_or_else(|| bytes_needed(&r.spec(rate), seconds), |l| 3 * l.min(bytes_needed(&r.finest(rate), seconds)));
    if let Ok(free) = fs4::available_space(dir)
        && free < need
    {
        return Err(CoreError::new("disk_full", format!("{} needs about {} MB free, {} MB available", dir.display(), need >> 20, free >> 20)));
    }

    let name = r.out.file_stem().unwrap_or_default().to_string_lossy();
    let mut take = |spec: Spec| -> Result<Made> {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let part = Temp(dir.join(format!(".{name}-{}-{stamp}.partial.{}", std::process::id(), r.codec.extension())));
        let (untouched, levels) = write(lib, project, seq, &range, spec, &part.0, r.limit, progress)?;
        verify(&part.0, &spec, total)?;
        let bytes = std::fs::metadata(&part.0).map_or(0, |m| m.len());
        Ok(Made { part, bytes, untouched, levels })
    };
    let (made, takes) = match r.limit {
        None => (take(r.spec(rate))?, None),
        Some(limit) => fit(r, rate, limit, seconds, &mut take).map(|(m, n)| (m, Some(n)))?,
    };
    let likeness = r.limit.map(|_| likeness(lib, project, seq, from, &made.part.0, (r.width, r.height), &progress.cancel)).transpose()?;
    if progress.cancel.load(Relaxed) {
        return Err(cancelled());
    }
    std::fs::File::open(&made.part.0).and_then(|f| f.sync_all()).map_err(io("Cannot finish the file"))?;
    if r.out.exists() && !r.overwrite {
        return Err(CoreError::new("file_exists", format!("{} appeared during the export", r.out.display())));
    }
    std::fs::rename(&made.part.0, &r.out).map_err(io("Cannot finish the file"))?;
    Ok(Report {
        file: r.out.clone(),
        width: r.width,
        height: r.height,
        fps: rate.as_f64(),
        frames: total,
        untouched: made.untouched,
        seconds,
        bytes: made.bytes,
        codec: r.codec.label(),
        elapsed: began.elapsed().as_secs_f64(),
        levels: made.levels,
        takes,
        likeness,
    })
}

const TOO_LARGE: &str = "too_large";
/// How often a film is made anew when the encoder misses the size.
const TAKES: usize = 5;

/// Finds the largest file under the limit. The encoder is asked for a bit rate and lands within a
/// few percent of it, so mostly the first take fits.
fn fit(r: &Request, rate: Rate, limit: u64, seconds: f64, take: &mut dyn FnMut(Spec) -> Result<Made>) -> Result<(Made, usize)> {
    let mut spec = r.fitting(rate, limit, seconds);
    let (mut best, mut fits, mut over): (Option<Made>, f64, f64) = (None, 0.0, f64::MAX);
    let (mut smallest, mut takes): (Option<u64>, usize) = (None, 0);
    while takes < TAKES {
        takes += 1;
        let bits = spec.bits();
        let (bytes, made) = match take(spec) {
            Ok(m) => (m.bytes, Some(m)),
            // Stopped halfway. The rest would have been about as large as the beginning.
            Err(e) if e.code == TOO_LARGE => (e.details.as_ref().and_then(|d| d["bytes"].as_u64()).unwrap_or(limit * 2), None),
            Err(e) => return Err(e),
        };
        let used = bytes as f64 / limit as f64;
        // Fewer bits no longer make it smaller: this is as coarse as the encoder gets.
        let stuck = spec.bitrate.is_some() && used > 1.05 && smallest.is_some_and(|s| bytes as f64 > s as f64 * 0.95);
        if spec.bitrate.is_some() {
            smallest = Some(smallest.map_or(bytes, |s| s.min(bytes)));
        }
        if stuck {
            break;
        }
        let next = if used > 1.0 {
            over = bits;
            // The finest quality has no bit rate that says anything about the size.
            if spec.bitrate.is_none() { r.filling(rate, limit, seconds).bits() } else { (bits * 0.97 / used).max((fits + bits * 0.5) / 2.0) }
        } else {
            let gained = best.as_ref().is_none_or(|b| bytes as f64 > b.bytes as f64 * 1.03);
            if best.as_ref().is_none_or(|b| b.bytes < bytes) {
                best = made;
            }
            // More bits that change nothing: the film holds no more detail. Unless some rate went over.
            if used > 0.9 || spec.bitrate.is_none() || (!gained && over == f64::MAX) {
                break;
            }
            fits = bits;
            (bits * 0.97 / used).min(bits * 4.0).min(if over < f64::MAX { (bits + over) / 2.0 } else { f64::MAX })
        };
        spec = Spec { bitrate: Some(next / 1e6), ..spec };
    }
    best.map(|m| (m, takes)).ok_or_else(|| {
        let mb = |b: Option<u64>| (b.unwrap_or(limit) as f64 / 1e5).ceil() / 10.0;
        let other = if r.codec == Codec::H264 { ", codec hevc" } else { "" };
        CoreError::new("does_not_fit", format!("{seconds:.0} s in {}x{} do not go below {} MB here. Take a lower resolution or frame rate{other} or a shorter range", r.width, r.height, mb(smallest)))
            .with(serde_json::json!({ "limit": limit, "smallest": smallest }))
    })
}

#[allow(clippy::too_many_arguments)]
fn write(lib: &Arc<Library>, p: &Project, seq: &Sequence, range: &Range, spec: Spec, out: &Path, limit: Option<u64>, progress: &Progress) -> Result<(i64, Levels)> {
    let (first, last) = (range.from.div_euclid(TICKS_PER_SAMPLE), range.at(range.total).div_euclid(TICKS_PER_SAMPLE));
    std::thread::scope(|scope| {
        let (tx, rx) = sync_channel(3);
        // One second at a time. The bounded channel keeps the mixer just ahead of the picture.
        let mixer = scope.spawn(move || {
            crate::os::hurry(false);
            let sounds = |id: &str| lib.sound(p, id).map(Some);
            let mut levels = Levels::default();
            let mut at = first;
            while at < last {
                let len = (last - at).min(audio::RATE as i64);
                let made = mix(seq, &sounds, at, len as usize);
                if let Ok((_, l)) = &made {
                    levels = Levels { peak: levels.peak.max(l.peak), over: levels.over + l.over };
                }
                let failed = made.is_err();
                if tx.send(made.map(|m| m.0)).is_err() || failed {
                    break;
                }
                at += len;
            }
            levels.peak = if levels.peak > 0.0 { 20.0 * levels.peak.log10() } else { -96.0 };
            levels
        });
        let done = pictures(lib, p, seq, range, spec, out, limit, progress, rx);
        let levels = mixer.join().map_err(|_| CoreError::new("export_failed", "The mixer stopped"))?;
        done.map(|n| (n, levels))
    })
}

enum Step {
    Picture(Ticket, Surface, i64),
    /// That was all of them, or all it asked to see again.
    Enough,
}

/// Draws on this thread and encodes on another one, so that neither waits for the other and a busy
/// graphics processor always has the next pictures ready.
#[allow(clippy::too_many_arguments)]
fn pictures(lib: &Arc<Library>, p: &Project, seq: &Sequence, range: &Range, spec: Spec, out: &Path, limit: Option<u64>, progress: &Progress, sound: Receiver<Result<Vec<f32>>>) -> Result<i64> {
    crate::os::hurry(false);
    let mut renderer = Renderer::new(lib.clone(), 96, 0)?;
    let gpu = renderer.gpu().clone();
    let encoder = Encoder::create(out, spec)?;
    let surfaces = encoder.surfaces();
    let options = Options { strict: true };
    let ahead = (AHEAD * 1920 * 1080 / (spec.width * spec.height)).clamp(AHEAD / 2, AHEAD);
    // While the encoder looks at the film more than once, its files say nothing about the size.
    let limit = limit.filter(|_| !encoder.looks_again());
    // Every picture counts once for each time it is encoded.
    progress.total.store(progress.done.load(Relaxed) + range.total * if encoder.looks_again() { 2 } else { 1 }, Relaxed);
    std::thread::scope(|scope| {
        let (tx, rx) = sync_channel(ahead);
        let (ask, asked) = channel();
        let film = scope.spawn(move || film(encoder, &gpu, range, out, limit, progress, sound, rx, ask));
        let mut draw = || {
            let (mut untouched, mut wanted) = (0, vec![(0, range.total)]);
            for look in 0.. {
                for n in wanted.into_iter().flat_map(|(a, b)| a..b) {
                    if progress.cancel.load(Relaxed) {
                        return Err(cancelled());
                    }
                    let t = range.at(n);
                    let surface = surfaces.next()?;
                    let ticket = match renderer.untouched(p, seq, t, &surface)? {
                        Some(copied) => {
                            untouched += (look == 0) as i64;
                            copied
                        }
                        None => renderer.film_frame(p, seq, t, &surface, spec.codec.transparent())?,
                    };
                    if tx.send(Step::Picture(ticket, surface, n)).is_err() {
                        return Ok(untouched); // The encoder has stopped and says why.
                    }
                    renderer.prewarm(p, seq, t, TICKS_PER_SECOND / 2, spec.width, spec.height, options);
                    renderer.pictures.retire(120);
                }
                let _ = tx.send(Step::Enough);
                match asked.recv() {
                    Ok(again) => wanted = again,
                    Err(_) => break,
                }
            }
            Ok(untouched)
        };
        let drawn = draw();
        drop(tx);
        let filmed = film.join().map_err(|_| CoreError::new("export_failed", "The encoder stopped"))?;
        drawn.and_then(|n| filmed.map(|_| n))
    })
}

/// Size of an unfinished film. With its table of contents in front, it grows among the notes first.
fn written(out: &Path) -> u64 {
    let notes = std::fs::read_dir(out.with_extension("notes")).into_iter().flatten().flatten().filter_map(|e| e.metadata().ok());
    notes.chain(std::fs::metadata(out)).map(|m| m.len()).sum()
}

/// Takes finished pictures in order and writes them with their sound. The file is completed only
/// when all of them have come and the encoder does not `ask` for more.
#[allow(clippy::too_many_arguments)]
fn film(mut encoder: Encoder, gpu: &Gpu, range: &Range, out: &Path, limit: Option<u64>, progress: &Progress, sound: Receiver<Result<Vec<f32>>>, steps: Receiver<Step>, ask: Sender<Vec<(i64, i64)>>) -> Result<()> {
    crate::os::hurry(false);
    let mut heard = 0;
    let mut hear = |encoder: &mut Encoder, until: Ticks| {
        while heard <= until && encoder.sound_waiting() < 8 {
            let Ok(samples) = sound.recv() else {
                encoder.sound_ends();
                break;
            };
            let samples = samples?;
            heard += samples.len() as i64 / 2 * TICKS_PER_SAMPLE;
            encoder.sound(samples);
        }
        Ok::<_, CoreError>(())
    };
    for step in steps {
        let Step::Picture(ticket, surface, n) = step else {
            encoder.pass_ends()?;
            let again = loop {
                if progress.cancel.load(Relaxed) {
                    return Err(cancelled());
                }
                if let Some(again) = encoder.asks()? {
                    break again;
                }
                hear(&mut encoder, Ticks::MAX)?;
                std::thread::sleep(std::time::Duration::from_micros(500));
            };
            let frame = |t: Ticks| (tf_core::time::to_seconds(t) * range.rate.as_f64()).round().clamp(0.0, range.total as f64) as i64;
            let again: Vec<_> = again.into_iter().map(|(a, b)| (frame(a), frame(b))).filter(|(a, b)| b > a).collect();
            progress.total.store(progress.done.load(Relaxed) + again.iter().map(|(a, b)| b - a).sum::<i64>(), Relaxed);
            if again.is_empty() {
                for samples in sound {
                    encoder.sound(samples?);
                }
                return encoder.finish(range.rate.frame_start(range.total));
            }
            let _ = ask.send(again);
            continue;
        };
        // Sound runs a second ahead, so the file has both close together. An encoder that will look
        // again keeps the file waiting, and the sound waits with it.
        hear(&mut encoder, range.rate.frame_start(n) + TICKS_PER_SECOND)?;
        gpu.wait(&ticket)?;
        encoder.picture(&surface, range.rate.frame_start(n))?;
        progress.done.fetch_add(1, Relaxed);
        // No need to finish a file that is too large already.
        if n % 64 == 63
            && let bytes = written(out)
            && limit.is_some_and(|l| bytes > l)
        {
            return Err(CoreError::new(TOO_LARGE, "The file is larger than allowed").with(serde_json::json!({ "bytes": bytes * range.total as u64 / (n as u64 + 1) })));
        }
    }
    Ok(())
}

/// Reads the finished file back: size, exact frame count, length of picture and sound.
fn verify(file: &Path, spec: &Spec, total: i64) -> Result<()> {
    let wrong = |what: String| CoreError::new("verification_failed", format!("The exported file is not right: {what}"));
    let film = Stream::open(file)?;
    if film.size != (spec.width, spec.height) {
        return Err(wrong(format!("{}x{}", film.size.0, film.size.1)));
    }
    let frames = film.index.pts.len() as i64;
    if frames != total {
        return Err(wrong(format!("{frames} frames instead of {total}")));
    }
    let facts = crate::os::probe(file)?;
    let off = (facts.duration - spec.rate.frame_start(total)).abs();
    if facts.audio.is_none() || off > spec.rate.frame_ticks().max(TICKS_PER_SECOND / 20) {
        return Err(wrong(format!("length differs by {}", tf_core::time::seconds_label(off))));
    }
    Ok(())
}
