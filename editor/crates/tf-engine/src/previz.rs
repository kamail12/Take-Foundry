// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Everything an AI video generator needs to turn a rough shot into a finished one: a reference
//! clip, its first and last frame, the path of the camera and a description. Sends nothing anywhere.

use crate::scenes::{camera_file, made_from};
use crate::session::Session;
use crate::store::{io, read_json, write_atomic, write_json};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use tf_core::*;
use tf_media::export::{Progress, Request, export};
use tf_media::os::{Codec, Quality};

type V3 = [f64; 3];

fn vector(v: &Value) -> Option<V3> {
    let a = v.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn minus(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn length(a: V3) -> f64 {
    dot(a, a).sqrt()
}

struct Seen {
    at: V3,
    forward: V3,
    up: V3,
    fov: Option<f64>,
    /// Seconds from the start of the shot.
    time: f64,
}

/// Which way is up in the scene. Taken from the whole shot, since a single picture may be tilted.
fn upright(path: &[Seen]) -> V3 {
    let sum = path.iter().fold([0.0; 3], |a: V3, s| [a[0] + s.up[0], a[1] + s.up[1], a[2] + s.up[2]]);
    let main = (0..3).max_by(|i, j| sum[*i].abs().total_cmp(&sum[*j].abs())).unwrap();
    let mut up = [0.0; 3];
    up[main] = if sum[main] < 0.0 { -1.0 } else { 1.0 };
    up
}

/// Direction of view on the ground, and to the right of it. A camera that looks straight down keeps its own axes.
fn heading(s: &Seen, up: V3) -> (V3, V3) {
    let k = dot(s.forward, up);
    let flat = [s.forward[0] - up[0] * k, s.forward[1] - up[1] * k, s.forward[2] - up[2] * k];
    let n = length(flat);
    let ahead = if n > 0.2 { flat.map(|v| v / n) } else { s.forward };
    (ahead, cross(ahead, if n > 0.2 { up } else { s.up }))
}

/// How far the camera has turned to the right on every picture, in degrees. More than a circle counts in full.
fn turned(path: &[Seen], up: V3) -> Vec<f64> {
    let (ahead, right) = heading(&path[0], up);
    let angle = |s: &Seen| dot(s.forward, right).atan2(dot(s.forward, ahead)).to_degrees();
    let mut sum = 0.0;
    let mut out = vec![0.0];
    for w in path.windows(2) {
        sum += (angle(&w[1]) - angle(&w[0]) + 540.0).rem_euclid(360.0) - 180.0;
        out.push(sum);
    }
    out
}

/// Cuts a path where one sentence would hide something: the camera turns back, takes a detour or changes its pace.
/// Gives the first and the last picture of every part.
fn legs(path: &[Seen]) -> Vec<(usize, usize)> {
    let turn = turned(path, upright(path));
    let mut way = vec![0.0];
    for w in path.windows(2) {
        way.push(way[way.len() - 1] + length(minus(w[1].at, w[0].at)));
    }
    let mut out = vec![];
    let mut open = vec![(0, path.len() - 1)];
    while let Some((a, b)) = open.pop() {
        let share = |i: usize| (path[i].time - path[a].time) / (path[b].time - path[a].time).max(1e-9);
        // Places too close to an end are left out, so that no part is shorter than half a second.
        let inner = || (a + 1..b).filter(|&i| path[i].time - path[a].time >= 0.5 && path[b].time - path[i].time >= 0.5);
        let most = |off: &dyn Fn(usize) -> f64| inner().map(|i| (off(i), i)).max_by(|x, y| x.0.total_cmp(&y.0)).unwrap_or((0.0, a));
        let (walked, whole) = (way[b] - way[a], way[way.len() - 1]);
        let (low, high) = (turn[a].min(turn[b]), turn[a].max(turn[b]));
        let back = most(&|i| (turn[i] - high).max(low - turn[i]) / 20.0);
        let line = minus(path[b].at, path[a].at);
        let around = pivot(&path[a..=b]).is_some();
        let aside = most(&|i| {
            let d = minus(path[i].at, path[a].at);
            let k = (dot(d, line) / dot(line, line).max(1e-12)).clamp(0.0, 1.0);
            let off = length(minus(d, line.map(|v| v * k)));
            if around || walked <= whole * 0.05 { 0.0 } else { off / (walked * 0.25).max(1e-9) }
        });
        let pace = most(&|i| if walked <= whole * 0.05 { 0.0 } else { ((way[i] - way[a]) / walked - share(i)).abs() / 0.3 });
        let swing = turn[b] - turn[a];
        let rhythm = most(&|i| if swing.abs() < 20.0 { 0.0 } else { ((turn[i] - turn[a]) / swing - share(i)).abs() / 0.3 });
        let worst = [back, aside, pace, rhythm].into_iter().max_by(|x, y| x.0.total_cmp(&y.0)).unwrap();
        if worst.0 > 1.0 {
            open.extend([(worst.1, b), (a, worst.1)]);
        } else {
            out.push((a, b));
        }
    }
    out
}

/// The point all pictures look at, if there is one: closest to every line of sight.
fn pivot(path: &[Seen]) -> Option<V3> {
    let (mut m, mut v) = ([[0.0; 3]; 3], [0.0; 3]);
    for s in path {
        for (i, (row, sum)) in m.iter_mut().zip(&mut v).enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                let k = f64::from(i == j) - s.forward[i] * s.forward[j];
                *cell += k;
                *sum += k * s.at[j];
            }
        }
    }
    let whole = dot(m[0], cross(m[1], m[2]));
    if whole.abs() < 1e-6 * (path.len() as f64).powi(3) {
        return None;
    }
    // Cramer's rule. The matrix is symmetric, so its rows are its columns.
    let p = [dot(v, cross(m[1], m[2])) / whole, dot(m[0], cross(v, m[2])) / whole, dot(m[0], cross(m[1], v)) / whole];
    let near = path.iter().all(|s| {
        let d = minus(p, s.at);
        dot(d, s.forward) > 0.0 && length(cross(d, s.forward)) < 0.12 * length(d)
    });
    near.then_some(p)
}

/// The movement of the camera in words, one entry per part of the shot. Units are those of the scene.
fn movement(path: &[Value]) -> Vec<Value> {
    let seen: Vec<Seen> = path
        .iter()
        .filter_map(|p| Some(Seen { at: vector(&p["position"])?, forward: vector(&p["forward"])?, up: vector(&p["up"])?, fov: p["fov"].as_f64(), time: p["seconds"].as_f64()? }))
        .collect();
    if seen.is_empty() {
        return vec![];
    }
    let up = upright(&seen);
    legs(&seen).into_iter().map(|(a, b)| json!({ "from": seen[a].time, "to": seen[b].time, "move": words(&seen[a..=b], up) })).collect()
}

fn words(seen: &[Seen], up: V3) -> String {
    let (a, b) = (&seen[0], &seen[seen.len() - 1]);
    let (ahead, right) = heading(a, up);
    let yaw = turned(seen, up)[seen.len() - 1];
    let tilt = |s: &Seen| dot(s.forward, up).clamp(-1.0, 1.0).asin().to_degrees();
    let pitch = tilt(b) - tilt(a);
    let d = minus(b.at, a.at);
    let travelled: f64 = seen.windows(2).map(|w| length(minus(w[1].at, w[0].at))).sum();
    let mut words = vec![];
    let far = |v: f64| v.abs() > 0.02 && v.abs() > travelled * 0.12;
    let centre = if yaw.abs() > 8.0 && travelled > 0.02 { pivot(seen) } else { None };
    if let Some(c) = centre {
        // Looking left all the way round means going to the right.
        words.push(format!("circles {} around the subject by {:.0}°", if yaw < 0.0 { "right" } else { "left" }, yaw.abs()));
        let (from, to) = (length(minus(a.at, c)), length(minus(b.at, c)));
        if (from - to).abs() > 0.08 * from {
            words.push(format!("{} from a distance of {from:.1} to {to:.1}", if to < from { "closing in" } else { "backing away" }));
        }
        if far(dot(d, up)) && pitch.abs() > 3.0 {
            words.push((if dot(d, up) > 0.0 { "rising" } else { "sinking" }).into());
        }
    } else {
        for (v, plus, minus) in [(dot(d, ahead), "moves forward", "pulls back"), (dot(d, right), "moves right", "moves left"), (dot(d, up), "rises", "sinks")] {
            if far(v) {
                words.push(format!("{} by {:.1}", if v > 0.0 { plus } else { minus }, v.abs()));
            }
        }
        if yaw.abs() > 2.0 {
            words.push(format!("turns {} by {:.0}°", if yaw > 0.0 { "right" } else { "left" }, yaw.abs()));
        }
        if pitch.abs() > 2.0 {
            words.push(format!("tilts {} by {:.0}°", if pitch > 0.0 { "up" } else { "down" }, pitch.abs()));
        }
    }
    if let (Some(x), Some(y)) = (a.fov, b.fov)
        && (x - y).abs() > 1.0
    {
        words.push(format!("zooms {} from {x:.0}° to {y:.0}° of view", if y < x { "in" } else { "out" }));
    }
    if words.is_empty() { "stands still".into() } else { words.join(", ") }
}

pub struct Wanted {
    pub start: Ticks,
    pub end: Ticks,
    pub name: String,
    pub prompt: String,
    /// Shorter side of the reference clip.
    pub resolution: usize,
}

pub fn make(s: &Arc<Session>, w: Wanted) -> Result<Value> {
    let p = s.project();
    let seq = p.active();
    let seconds = time::to_seconds(w.end - w.start);
    if seconds > 60.0 {
        return Err(CoreError::invalid("A reference is at most a minute long. Export one shot at a time"));
    }
    let mut warnings = vec![];
    if !(2.0..=15.0).contains(&seconds) {
        warnings.push(format!("The shot is {seconds:.1} s long. Video generators usually take 2 to 15 s"));
    }
    std::fs::create_dir_all(s.exports_dir()).map_err(io("Cannot create the exports folder"))?;
    let dir = (1..).map(|n| s.exports_dir().join(if n == 1 { w.name.clone() } else { format!("{} {n}", w.name) })).find(|d| !d.exists()).unwrap();
    std::fs::create_dir(&dir).map_err(io("Cannot create the folder"))?;
    let made = fill(s, &p, seq, &w, &dir, warnings);
    if made.is_err() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    made
}

fn fill(s: &Arc<Session>, p: &Project, seq: &Sequence, w: &Wanted, dir: &Path, mut warnings: Vec<String>) -> Result<Value> {
    let r = seq.rate;
    let short = seq.width.min(seq.height) as f64;
    let even = |v: u32| ((v as f64 * w.resolution as f64 / short / 2.0).round() as usize * 2).max(16);
    let request = Request {
        sequence_id: seq.id.clone(),
        start: w.start,
        end: w.end,
        out: dir.join("reference.mp4"),
        width: even(seq.width),
        height: even(seq.height),
        rate: None,
        codec: Codec::H264,
        quality: Quality::High,
        bitrate: None,
        limit: None,
        overwrite: false,
    };
    let report = export(&s.lib, p, &request, &Progress::default())?;
    for (name, t) in [("first.png", w.start), ("last.png", w.end - r.frame_ticks())] {
        write_atomic(&dir.join(name), &crate::picture::png(s, p, t)?, false)?;
    }

    let at = |t: Ticks| time::to_seconds(t - w.start);
    let (mut shots, mut path) = (vec![], vec![]);
    let pictures = seq.tracks.iter().filter(|t| t.kind == TrackKind::Video && !t.hidden).flat_map(|t| &t.clips).filter(|c| c.start < w.end && c.end() > w.start);
    for c in pictures {
        let (from, to) = (c.start.max(w.start), c.end().min(w.end));
        let mut shot = json!({ "clip": c.id, "from": at(from), "to": at(to) });
        if let Content::Text(t) = &c.content {
            shot["text"] = json!(t.text);
        }
        if let Some(a) = c.asset_id().and_then(|id| p.asset(id)) {
            shot["film"] = json!(a.name);
            let camera = made_from(a).and_then(|_| read_json::<Value>(&camera_file(&s.lib.resolve(a))));
            if let Some(camera) = camera {
                let fps = camera["fps"].as_f64().unwrap_or(r.as_f64());
                let inside: Vec<Value> = camera["frames"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|f| {
                        let source = time::from_seconds(f["frame"].as_f64()? / fps);
                        let shown = source >= c.source_in && source < c.source_in + ((to - c.start) as f64 * c.speed) as Ticks;
                        let t = c.start + ((source - c.source_in) as f64 / c.speed.max(1e-6)) as Ticks;
                        (shown && t >= from).then(|| {
                            let mut f = f.clone();
                            f.as_object_mut()?.shift_remove("frame");
                            f["seconds"] = json!((at(t) * 1000.0).round() / 1000.0);
                            Some(f)
                        })?
                    })
                    .collect();
                let camera = movement(&inside);
                if !camera.is_empty() {
                    shot["camera"] = json!(camera);
                }
                path.push(json!({ "clip": c.id, "path": inside }));
            }
        }
        shots.push(shot);
    }
    let films = shots.iter().filter(|x| x["film"].is_string()).count();
    if films > 1 {
        warnings.push(format!("{films} clips lie in this range. One continuous shot at a time gives the best result"));
    }
    let notes: Vec<Value> = p
        .annotations
        .iter()
        .filter(|n| n.anchor.sequence_id == seq.id && n.resolution.is_none() && n.placement.timeline_start < w.end && n.placement.timeline_end > w.start)
        .map(|n| json!({ "seconds": at(n.placement.timeline_start.max(w.start)), "text": n.text }))
        .collect();
    let length = time::to_seconds(w.end - w.start);
    let size = format!("{}x{}", report.width, report.height);
    let shot = json!({
        "title": w.name, "seconds": length, "fps": report.fps, "size": size, "shape": shape(seq.width, seq.height), "prompt": w.prompt,
        "files": { "reference": "reference.mp4", "first": "first.png", "last": "last.png" }, "shots": shots, "notes": notes,
    });
    write_json(&dir.join("shot.json"), &shot, false)?;
    if !path.is_empty() {
        write_atomic(&dir.join("camera.json"), json!(path).to_string().as_bytes(), false)?;
    }
    let mut text = String::new();
    if !w.prompt.is_empty() {
        text += &format!("{}\n\n", w.prompt.trim());
    }
    text += &format!("One continuous shot, {length:.1} seconds, {}.\n", shape(seq.width, seq.height));
    text += "Follow the reference clip for composition, timing and camera. Its plain shapes stand for the finished subjects, not for their look.\n";
    for x in &shots {
        let parts = x["camera"].as_array().map(Vec::as_slice).unwrap_or_default();
        for (i, c) in parts.iter().enumerate() {
            // The last part lasts until its last picture has been shown.
            let to = if i + 1 == parts.len() { &x["to"] } else { &c["to"] };
            text += &format!("From {:.1} s to {:.1} s the camera {}.\n", c["from"].as_f64().unwrap_or(0.0), to.as_f64().unwrap_or(0.0), c["move"].as_str().unwrap_or_default());
        }
        if let Some(t) = x["text"].as_str() {
            warnings.push(format!("The reference shows the title {t:?}. Hide the track if it should not be drawn into the film"));
        }
    }
    for n in &notes {
        text += &format!("At {:.1} s: {}\n", n["seconds"].as_f64().unwrap_or(0.0), n["text"].as_str().unwrap_or_default());
    }
    write_atomic(&dir.join("prompt.txt"), text.as_bytes(), false)?;
    let mut v = json!({ "folder": dir, "files": ["reference.mp4", "first.png", "last.png", "shot.json", "prompt.txt"], "size": size, "seconds": length, "prompt": text });
    if !path.is_empty() {
        v["files"].as_array_mut().unwrap().push(json!("camera.json"));
    }
    if !warnings.is_empty() {
        v["warnings"] = json!(warnings);
    }
    v["next"] = json!("When the finished film is there: media_import, then edit_batch with clip.swap on the clip shown here");
    Ok(v)
}

fn shape(w: u32, h: u32) -> String {
    let (mut a, mut b) = (w, h);
    while b > 0 {
        (a, b) = (b, a % b);
    }
    format!("{}:{}", w / a.max(1), h / a.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(seconds: f64, position: V3, forward: V3, fov: f64) -> Value {
        json!({ "seconds": seconds, "position": position, "forward": forward, "up": [0.0, 1.0, 0.0], "fov": fov })
    }
    fn say(path: &[Value]) -> Vec<String> {
        movement(path).iter().map(|m| m["move"].as_str().unwrap().into()).collect()
    }
    /// Four seconds in 41 pictures.
    fn film(at: impl Fn(f64) -> (V3, f64)) -> Vec<Value> {
        (0..=40).map(|i| i as f64 / 10.0).map(|t| { let (p, turn) = at(t); let a = turn.to_radians(); seen(t, p, [a.sin(), 0.0, -a.cos()], 40.0) }).collect()
    }

    #[test]
    fn camera_moves_are_put_into_words() {
        let ahead = [0.0, 0.0, -1.0];
        let two = |a: V3, b: V3, fov| say(&[seen(0.0, a, ahead, 40.0), seen(1.0, b, ahead, fov)]);
        assert_eq!(two([0.0; 3], [0.0; 3], 40.0), ["stands still"]);
        assert_eq!(two([0.0, 1.0, 6.0], [0.0, 1.0, 3.0], 25.0), ["moves forward by 3.0, zooms in from 40° to 25° of view"]);
        assert_eq!(two([0.0; 3], [2.0, 0.0, 0.0], 40.0), ["moves right by 2.0"]);
        // Around the origin, always looking at it.
        let ring = |turn: f64, grow: f64| {
            say(&film(|t| {
                let (a, r) = ((turn * t / 4.0).to_radians(), 5.0 + grow * t / 4.0);
                ([a.sin() * r, 0.0, a.cos() * r], -turn * t / 4.0)
            }))
        };
        assert_eq!(ring(90.0, 0.0), ["circles right around the subject by 90°"]);
        assert_eq!(ring(-270.0, 0.0), ["circles left around the subject by 270°"]);
        assert_eq!(ring(45.0, -2.0), ["circles right around the subject by 45°, closing in from a distance of 5.0 to 3.0"]);
        assert_eq!(say(&film(|t| ([0.0; 3], 7.5 * t))), ["turns right by 30°"]);
    }

    #[test]
    fn a_path_that_turns_back_or_changes_pace_is_told_in_parts() {
        // Right by 120 degrees and back again. Start and end look the same.
        let there_and_back = movement(&film(|t| ([0.0; 3], 60.0 * (2.0 - (t - 2.0).abs()))));
        assert_eq!(there_and_back, [json!({ "from": 0.0, "to": 2.0, "move": "turns right by 120°" }), json!({ "from": 2.0, "to": 4.0, "move": "turns left by 120°" })]);
        // Slow for three seconds, then away.
        assert_eq!(say(&film(|t| ([0.0, 0.0, -0.1 * t - 30.0 * (t - 3.0).max(0.0)], 0.0))), ["moves forward by 0.3", "moves forward by 30.1"]);
        // Looks around at once, then waits.
        assert_eq!(say(&film(|t| ([0.0; 3], 90.0 * t.min(1.0)))), ["turns right by 90°", "stands still"]);
        // Out to the side and back.
        assert_eq!(say(&film(|t| ([2.0 - (t - 2.0).abs(), 0.0, 0.0], 0.0))), ["moves right by 2.0", "moves left by 2.0"]);
        // A camera held at an angle still turns around the upright axis.
        let mut held = film(|t| ([0.0; 3], 20.0 * t));
        held[0]["up"] = json!([0.4, 0.9, 0.0]);
        assert_eq!(say(&held), ["turns right by 80°"]);
    }
}
