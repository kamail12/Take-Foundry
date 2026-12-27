// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Compact answers for agents: short lines instead of raw project objects.

use crate::session::{Selection, Session};
use serde_json::{Value, json};
use tf_core::captions::words_on_timeline;
use tf_core::motion::{Blend, ChromaKey, Look, Mask, Motion};
use tf_core::time::seconds_label;
use tf_core::*;

pub fn f(rate: Rate, t: Ticks) -> String {
    format!("{}f", rate.frame_at(t))
}

fn short(text: &str, max: usize) -> String {
    let flat = text.replace('\n', " / ");
    if flat.chars().count() <= max { flat } else { flat.chars().take(max).collect::<String>() + "…" }
}

/// "{blur:0.4,glow:0.2}" from an object, without what equals `plain`.
fn object(v: &impl serde::Serialize, plain: &impl serde::Serialize) -> String {
    let (v, plain) = (json!(v), json!(plain));
    let parts = v.as_object().into_iter().flatten().filter(|(k, x)| plain[k.as_str()] != **x).map(|(k, x)| format!("{k}:{}", x.as_str().map_or(x.to_string(), Into::into)));
    format!("{{{}}}", parts.collect::<Vec<_>>().join(","))
}

/// "c12 120f–360f src=4s asset=a3 gain=-3dB link=l4". What is not mentioned has its usual value.
pub fn clip_line(rate: Rate, c: &Clip) -> String {
    let mut out = format!("{} {}–{}", c.id, f(rate, c.start), f(rate, c.end()));
    match &c.content {
        Content::Media { asset_id } => out += &format!(" src={} asset={asset_id}", seconds_label(c.source_in)),
        Content::Text(t) => out += &format!(" text={:?}", short(&t.text, 60)),
        Content::Solid(s) => out += &format!(" solid={}{}", s.color, if s.to.is_empty() { String::new() } else { format!("→{}", s.to) }),
        Content::Adjust => out += " camera",
    }
    let mut add = |name: &str, value: String, on: bool| {
        if on {
            out += &format!(" {name}={value}");
        }
    };
    let word = |v: Value| v.as_str().unwrap_or_default().to_string();
    add("speed", format!("{}{}x", if c.reverse { "-" } else { "" }, c.speed), c.speed != 1.0 || c.reverse);
    add("gain", format!("{}dB", c.gain_db), c.gain_db != 0.0);
    add("pan", c.pan.to_string(), c.pan != 0.0);
    add("fadeIn", f(rate, c.fade_in), c.fade_in > 0);
    add("fadeOut", f(rate, c.fade_out), c.fade_out > 0);
    add("transition", format!("{}:{}", word(json!(c.transition.kind)), f(rate, c.crossfade)), c.crossfade > 0);
    add("opacity", c.opacity.to_string(), c.opacity != 1.0);
    add("transform", object(&c.transform, &Transform::default()), c.transform != Transform::default());
    add("crop", object(&c.crop, &Crop::default()), c.crop != Crop::default());
    add("look", object(&c.look, &Look::default()), c.look != Look::default());
    add("mask", object(&c.mask, &Mask::default()), c.mask != Mask::default());
    add("key", object(&c.key, &ChromaKey::default()), c.key != ChromaKey::default());
    add("blend", word(json!(c.blend)), c.blend != Blend::default());
    add("motionBlur", c.motion_blur.to_string(), c.motion_blur > 0.0);
    add("keys", c.motion.iter().map(|m| format!("{}:{}", m.property.name(), m.keys.len())).collect::<Vec<_>>().join(","), !c.motion.is_empty());
    add("link", c.link.clone().unwrap_or_default(), c.link.is_some());
    out
}

/// Everything about one clip, with times in frames. Keyframes count from the start of the clip.
pub fn clip(seq: &Sequence, c: &Clip) -> Value {
    let r = seq.rate;
    let mut v = json!(c);
    let track = seq.tracks.iter().find(|t| t.clips.iter().any(|x| x.id == c.id));
    for (k, t) in [("start", c.start), ("duration", c.duration), ("fadeIn", c.fade_in), ("fadeOut", c.fade_out)] {
        v[k] = json!(f(r, t));
    }
    v["end"] = json!(f(r, c.end()));
    v["sourceIn"] = json!(seconds_label(c.source_in));
    v["sourceOut"] = json!(seconds_label(c.source_out()));
    v["trackId"] = json!(track.map(|t| &t.id));
    let o = v.as_object_mut().unwrap();
    o.remove("crossfade");
    if c.crossfade > 0 {
        o["transition"]["duration"] = json!(f(r, c.crossfade));
    } else {
        o.remove("transition");
    }
    if !c.motion.is_empty() {
        let keys = |m: &Motion| m.keys.iter().map(|k| json!({ "at": f(r, k.at), "value": k.value, "ease": k.ease })).collect::<Vec<_>>();
        o.insert("motion".into(), c.motion.iter().map(|m| (m.property.name(), json!(keys(m)))).collect::<serde_json::Map<_, _>>().into());
    }
    v
}

pub fn asset_line(p: &Project, a: &Asset, online: bool) -> String {
    let mut out = format!("{} {:?}", a.id, a.name);
    if let Some(v) = &a.video {
        out += &format!(" {}x{}", v.width, v.height);
        if a.kind == AssetKind::Video {
            out += &format!(" {:.3}fps{}", v.rate.as_f64(), if v.vfr { " variable" } else { "" });
        }
    }
    if a.kind != AssetKind::Image {
        out += &format!(" {}", seconds_label(a.duration));
    }
    if a.audio.is_some() {
        out += " sound";
    }
    if p.transcript(&a.id).is_some() {
        out += " transcript";
    }
    if let Some(f) = crate::scenes::made_from(a) {
        out += &format!(" scene={}", f.name);
    }
    let uses = p.sequences.iter().flat_map(|s| s.clips()).filter(|c| c.asset_id() == Some(&a.id)).count();
    out += &format!(" uses={uses}");
    if !online {
        out += " OFFLINE";
    }
    out
}

pub fn link_name(l: LinkState) -> Value {
    json!(l)
}

fn source_point(p: &Project, asset: Option<&str>, t: Ticks) -> Value {
    let mut v = json!({ "sourceTime": seconds_label(t) });
    if let Some(a) = asset.and_then(|a| p.asset(a)) {
        v["assetId"] = json!(a.id);
        v["asset"] = json!(a.name);
        if let Some(i) = a.video.as_ref().filter(|i| a.kind == AssetKind::Video && !i.vfr) {
            v["sourceFrame"] = json!(f(i.rate, t));
        }
    }
    v
}

fn region(r: &Region) -> Value {
    let n = |v: f64| (v * 1000.0).round() / 1000.0;
    json!({ "x": n(r.x), "y": n(r.y), "w": n(r.w), "h": n(r.h) })
}

/// A note with everything needed to find its material: where it is now and what was marked when.
pub fn note(p: &Project, n: &Annotation) -> Value {
    let rate = p.sequence(&n.anchor.sequence_id).unwrap_or(p.active()).rate;
    let place = &n.placement;
    let mut now = json!({ "at": f(rate, place.timeline_start), "end": f(rate, place.timeline_end), "time": seconds_label(place.timeline_start) });
    if let [first, rest @ ..] = place.segments.as_slice() {
        now["clipId"] = json!(first.clip_id);
        let source = source_point(p, first.asset_id.as_deref(), first.source_start);
        now.as_object_mut().unwrap().extend(source.as_object().unwrap().clone());
        if n.anchor.range {
            now["sourceEnd"] = json!(seconds_label(first.source_end));
        }
        if !rest.is_empty() {
            now["segments"] = place.segments.iter().map(|s| json!(format!("{} {}–{} src={}–{}", s.clip_id, f(rate, s.timeline_start), f(rate, s.timeline_end), seconds_label(s.source_start), seconds_label(s.source_end)))).collect();
        }
    }
    if let Some(r) = &place.region {
        now["region"] = region(r);
    }
    let a = &n.anchor;
    let mut marked = json!({ "revision": a.revision, "at": f(rate, a.timeline_start), "end": f(rate, a.timeline_end) });
    if let Some(piece) = a.pieces.first() {
        marked["clipId"] = json!(piece.clip_id);
        let source = source_point(p, piece.asset_id.as_deref(), piece.source_start);
        marked.as_object_mut().unwrap().extend(source.as_object().unwrap().clone());
    }
    let mut v = json!({
        "id": n.id, "text": n.text, "status": if n.resolution.is_some() { "resolved" } else { "open" }, "link": place.link,
        "kind": if a.range { "range" } else { "frame" }, "by": n.author, "now": now, "marked": marked,
    });
    if place.link == LinkState::Detached {
        v["detached"] = json!(place.detached);
        v["now"] = json!({ "lastKnownAt": f(rate, place.timeline_start), "onTimeline": false });
    }
    if p.sequences.len() > 1 {
        v["sequenceId"] = json!(a.sequence_id);
    }
    if let Some(r) = &n.resolution {
        v["resolution"] = json!(r);
    }
    if let Some(o) = &n.origin {
        v["origin"] = json!(format!("shot {} take {} frame {}", o.shot_id, o.take, o.local_frame));
    }
    v
}

/// One line per note for overviews.
pub fn note_line(p: &Project, n: &Annotation) -> String {
    let rate = p.sequence(&n.anchor.sequence_id).unwrap_or(p.active()).rate;
    let place = &n.placement;
    let at = if n.anchor.range { format!("{}–{}", f(rate, place.timeline_start), f(rate, place.timeline_end)) } else { f(rate, place.timeline_start) };
    let clip = place.segments.first().map_or(String::new(), |s| format!(" clip={}", s.clip_id));
    let state = if n.resolution.is_some() { " resolved" } else { "" };
    format!("{} {at}{clip} {}{state} {:?}", n.id, json!(place.link).as_str().unwrap_or(""), short(&n.text, 80))
}

/// Speech between two instants as lines "120f–168f words…", one per sentence or pause.
pub fn speech(p: &Project, seq: &Sequence, start: Ticks, end: Ticks, each_word: bool) -> Vec<String> {
    let words = words_on_timeline(p, seq, start, end);
    let r = seq.rate;
    if each_word {
        return words.iter().map(|w| format!("{} {}", f(r, w.start), w.text)).collect();
    }
    let cues = tf_core::captions::group_words(&words, 160, TICKS_PER_SECOND * 7 / 10);
    cues.iter().map(|c| format!("{}–{} {}", f(r, c.start), f(r, c.end), c.text)).collect()
}

/// Words of one asset between two moments of its own time.
pub fn asset_speech(t: &Transcript, start: Ticks, end: Ticks, each_word: bool) -> Vec<String> {
    let l = seconds_label;
    let words = t.words.iter().filter(|w| w.end > start && w.start < end);
    if each_word {
        return words.map(|w| format!("{} {}", l(w.start), w.text)).collect();
    }
    let words: Vec<_> = words.map(|w| tf_core::captions::TimelineWord { start: w.start, end: w.end, text: &w.text, clip_id: "" }).collect();
    tf_core::captions::group_words(&words, 160, TICKS_PER_SECOND * 7 / 10).iter().map(|c| format!("{}–{} {}", l(c.start), l(c.end), c.text)).collect()
}

pub fn selection(s: &Session, p: &Project, sel: &Selection) -> Value {
    let seq = p.active();
    let r = seq.rate;
    let line = |c: &Clip| {
        let track = seq.tracks.iter().find(|t| t.clips.iter().any(|x| x.id == c.id)).map_or("", |t| &t.name);
        format!("{track} {}", clip_line(r, c))
    };
    let mut v = json!({
        "revision": p.revision,
        "playhead": { "frame": f(r, sel.playhead), "time": seconds_label(sel.playhead), "timecode": r.timecode(sel.playhead) },
        "clips": sel.clip_ids.iter().filter_map(|id| seq.clip(id)).map(line).collect::<Vec<_>>(),
        "underPlayhead": seq.clips().filter(|c| c.contains(sel.playhead)).map(line).collect::<Vec<_>>(),
    });
    if let Some([a, b]) = sel.range {
        v["range"] = json!({ "start": f(r, a), "end": f(r, b), "length": seconds_label(b - a) });
    }
    if let Some(n) = sel.annotation_id.as_ref().and_then(|id| p.annotations.iter().find(|n| n.id == *id)) {
        v["annotation"] = note(p, n);
    }
    let _ = s;
    v
}

pub fn summary(s: &Session) -> Value {
    let (p, sel, saved, waiting, running) = {
        let st = s.state();
        let busy = st.jobs.iter().filter(|j| matches!(j.state(), crate::jobs::JobState::Queued | crate::jobs::JobState::Running)).map(|j| j.id.clone()).collect::<Vec<_>>();
        (st.project.clone(), st.selection.clone(), st.saved, st.proposals.keys().cloned().collect::<Vec<_>>(), busy)
    };
    let seq = p.active();
    let r = seq.rate;
    let offline: Vec<&str> = p.assets.iter().filter(|a| !s.lib.resolve(a).is_file()).map(|a| a.id.as_str()).collect();
    let count = |k: AssetKind| p.assets.iter().filter(|a| a.kind == k).count();
    let open = p.annotations.iter().filter(|n| n.resolution.is_none());
    let mut v = json!({
        "revision": p.revision,
        "title": p.title,
        "folder": s.dir(),
        "sequence": { "id": seq.id, "name": seq.name, "size": format!("{}x{}", seq.width, seq.height), "fps": format!("{}/{}", r.num, r.den), "length": f(r, seq.duration()), "time": seconds_label(seq.duration()) },
        "tracks": seq.tracks.iter().map(|t| {
            let mut line = format!("{} {} {} clips={}", t.id, t.name, json!(t.kind).as_str().unwrap_or(""), t.clips.len());
            for (on, what) in [(t.hidden, "hidden"), (t.muted, "muted"), (t.solo, "solo"), (t.locked, "locked"), (t.duck.is_some(), "ducked")] {
                if on { line += &format!(" {what}"); }
            }
            if t.gain_db != 0.0 { line += &format!(" gain={}dB", t.gain_db); }
            line
        }).collect::<Vec<_>>(),
        "captions": seq.captions.len(),
        "assets": { "video": count(AssetKind::Video), "audio": count(AssetKind::Audio), "image": count(AssetKind::Image) },
        "annotations": { "open": open.clone().count(), "detached": open.filter(|n| n.placement.link == LinkState::Detached).count(), "all": p.annotations.len() },
        "playhead": f(r, sel.playhead),
        "unsaved": saved != p.revision,
    });
    if let Some([a, b]) = sel.range {
        v["selectedRange"] = json!([f(r, a), f(r, b)]);
    }
    if !offline.is_empty() {
        v["offline"] = json!(offline);
    }
    if p.sequences.len() > 1 {
        v["otherSequences"] = p.sequences.iter().filter(|x| x.id != seq.id).map(|x| json!(format!("{} {:?} {}x{} {}", x.id, x.name, x.width, x.height, f(x.rate, x.duration())))).collect();
    }
    if !p.transcripts.is_empty() {
        v["transcripts"] = p.transcripts.iter().map(|t| json!(format!("{} {} words {}", t.asset_id, t.words.len(), t.language))).collect();
    }
    if !p.shots.is_empty() {
        v["shots"] = json!(p.shots.len());
    }
    if !waiting.is_empty() {
        v["proposals"] = json!(waiting);
    }
    if !running.is_empty() {
        v["exports"] = json!(running);
    }
    v
}

/// Cuts a list into pages. The answer names the cursor of the next page.
pub fn page<T>(all: Vec<T>, cursor: Option<usize>, limit: Option<usize>) -> (Vec<T>, usize, Option<usize>) {
    let (from, limit, total) = (cursor.unwrap_or(0), limit.unwrap_or(50).clamp(1, 200), all.len());
    let next = (from + limit < total).then_some(from + limit);
    (all.into_iter().skip(from).take(limit).collect(), total, next)
}
