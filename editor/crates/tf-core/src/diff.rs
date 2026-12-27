// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Short, factual description of what a change did.

use crate::model::*;
use crate::motion::Property;
use crate::time::{Rate, Ticks, seconds_label};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::json;

#[derive(Clone, Debug, Default, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Diff {
    /// One line per clip, track, caption, sequence or asset that changed.
    pub changes: Vec<String>,
    /// Notes whose link or position changed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<String>,
    /// Timeline span touched by the change, in frames.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub affected: Option<[String; 2]>,
    /// Sequence length before and after, when it changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<[String; 2]>,
}

fn f(rate: Rate, t: Ticks) -> String {
    format!("{}f", rate.frame_at(t))
}

fn fields(rate: Rate, a: &Clip, b: &Clip, tracks: (&str, &str)) -> Vec<String> {
    let mut out = vec![];
    let mut add = |name: &str, x: String, y: String| {
        if x != y {
            out.push(format!("{name} {x}→{y}"));
        }
    };
    add("track", tracks.0.into(), tracks.1.into());
    add("start", f(rate, a.start), f(rate, b.start));
    add("end", f(rate, a.end()), f(rate, b.end()));
    add("src", seconds_label(a.source_in), seconds_label(b.source_in));
    add("gain", format!("{}dB", a.gain_db), format!("{}dB", b.gain_db));
    add("fadeIn", f(rate, a.fade_in), f(rate, b.fade_in));
    add("fadeOut", f(rate, a.fade_out), f(rate, b.fade_out));
    add("crossfade", f(rate, a.crossfade), f(rate, b.crossfade));
    add("opacity", a.opacity.to_string(), b.opacity.to_string());
    let speed = |c: &Clip| format!("{}{}x", if c.reverse { "-" } else { "" }, c.speed);
    add("speed", speed(a), speed(b));
    let name = |v: serde_json::Value| v.as_str().unwrap_or_default().to_string();
    add("transition", name(json!(a.transition.kind)), name(json!(b.transition.kind)));
    add("blend", name(json!(a.blend)), name(json!(b.blend)));
    for p in Property::ALL {
        let keys = |c: &Clip| c.motion(p).map(|m| m.keys.clone()).unwrap_or_default();
        // Keys that moved with an edge of the clip are not a change of their own.
        let plain = |c: &Clip| keys(c).iter().map(|k| (k.at + c.start, k.value.to_bits(), format!("{:?}", k.ease))).collect::<Vec<_>>();
        if plain(a) != plain(b) && keys(a) != keys(b) {
            out.push(format!("{} keys {}→{}", p.name(), keys(a).len(), keys(b).len()));
        }
    }
    if a.transform != b.transform {
        out.push("transform".into());
    }
    for (name, changed) in [("crop", a.crop != b.crop), ("look", a.look != b.look), ("mask", a.mask != b.mask), ("key", a.key != b.key), ("pan", a.pan != b.pan), ("motionBlur", a.motion_blur != b.motion_blur)] {
        if changed {
            out.push(name.into());
        }
    }
    match (&a.content, &b.content) {
        (Content::Media { asset_id: x }, Content::Media { asset_id: y }) if x != y => out.push(format!("asset {x}→{y}")),
        (x, y) if x != y => out.push(if matches!(y, Content::Text(_)) { "text" } else { "content" }.into()),
        _ => {}
    }
    out
}

pub fn diff(old: &Project, new: &Project) -> Diff {
    let mut d = Diff::default();
    let mut span: Option<(Ticks, Ticks)> = None;
    let mut touch = |a: Ticks, b: Ticks| span = Some(span.map_or((a, b), |(x, y)| (x.min(a), y.max(b))));
    let active = new.active();
    let rate = active.rate;
    for seq in &new.sequences {
        let rate = seq.rate;
        let Some(before) = old.sequence(&seq.id) else {
            d.changes.push(format!("+ sequence {} \"{}\" {}x{}", seq.id, seq.name, seq.width, seq.height));
            continue;
        };
        if (&before.name, before.width, before.height, before.rate) != (&seq.name, seq.width, seq.height, seq.rate) {
            d.changes.push(format!("~ sequence {} \"{}\" {}x{}", seq.id, seq.name, seq.width, seq.height));
        }
        for track in &seq.tracks {
            match before.track(&track.id) {
                None => d.changes.push(format!("+ track {} {}", track.id, track.name)),
                Some(b) => {
                    let head = |t: &Track| Track { clips: vec![], ..t.clone() };
                    if head(b) != head(track) {
                        d.changes.push(format!("~ track {} {}", track.id, track.name));
                    }
                }
            }
            for clip in &track.clips {
                match before.locate(&clip.id) {
                    None => {
                        touch(clip.start, clip.end());
                        let what = clip.asset_id().unwrap_or(match clip.content {
                            Content::Solid(_) => "solid",
                            Content::Adjust => "adjust",
                            _ => "text",
                        });
                        let src = seconds_label(clip.source_in);
                        d.changes.push(format!("+ {} on {} {}–{} ({what} from {src})", clip.id, track.name, f(rate, clip.start), f(rate, clip.end())));
                    }
                    Some((t, c)) => {
                        let was = &before.tracks[t].clips[c];
                        let changed = fields(rate, was, clip, (&before.tracks[t].name, &track.name));
                        if !changed.is_empty() {
                            touch(was.start.min(clip.start), was.end().max(clip.end()));
                            d.changes.push(format!("~ {} {}", clip.id, changed.join(", ")));
                        }
                    }
                }
            }
        }
        for track in &before.tracks {
            if seq.track(&track.id).is_none() {
                d.changes.push(format!("- track {} {}", track.id, track.name));
            }
            for clip in track.clips.iter().filter(|c| seq.clip(&c.id).is_none()) {
                touch(clip.start, clip.end());
                d.changes.push(format!("- {} on {} {}–{}", clip.id, track.name, f(rate, clip.start), f(rate, clip.end())));
            }
        }
        let find = |list: &[Caption], id: &str| list.iter().find(|c| c.id == id).cloned();
        let (mut added, mut moved, mut removed) = (vec![], 0, 0);
        for c in &seq.captions {
            match find(&before.captions, &c.id) {
                None => added.push(c),
                Some(b) if b != *c => moved += 1,
                _ => continue,
            }
            touch(c.start, c.end);
        }
        for c in before.captions.iter().filter(|c| find(&seq.captions, &c.id).is_none()) {
            removed += 1;
            touch(c.start, c.end);
        }
        if added.len() <= 3 {
            for c in &added {
                d.changes.push(format!("+ caption {} {}–{} \"{}\"", c.id, f(rate, c.start), f(rate, c.end), c.text));
            }
        } else {
            d.changes.push(format!("+ {} captions {}–{}", added.len(), added[0].id, added.last().unwrap().id));
        }
        if moved > 0 {
            d.changes.push(format!("~ {moved} captions"));
        }
        if removed > 0 {
            d.changes.push(format!("- {removed} captions"));
        }
        if before.caption_style != seq.caption_style {
            d.changes.push("~ caption style".into());
        }
        if before.duration() != seq.duration() && seq.id == active.id {
            d.duration = Some([f(rate, before.duration()), f(rate, seq.duration())]);
        }
    }
    for seq in old.sequences.iter().filter(|s| new.sequence(&s.id).is_none()) {
        d.changes.push(format!("- sequence {} \"{}\"", seq.id, seq.name));
    }
    if old.active_sequence != new.active_sequence {
        d.changes.push(format!("active sequence {}→{}", old.active_sequence, new.active_sequence));
    }
    for a in new.assets.iter().filter(|a| old.asset(&a.id) != Some(a)) {
        d.changes.push(format!("{} asset {} {}", if old.asset(&a.id).is_some() { "~" } else { "+" }, a.id, a.name));
    }
    for a in old.assets.iter().filter(|a| new.asset(&a.id).is_none()) {
        d.changes.push(format!("- asset {} {}", a.id, a.name));
    }
    if old.title != new.title {
        d.changes.push(format!("title \"{}\"", new.title));
    }
    if old.transcripts != new.transcripts {
        d.changes.push("~ transcripts".into());
    }
    if old.shots != new.shots {
        d.changes.push("~ shots".into());
    }
    for n in &new.annotations {
        let state = |n: &Annotation| (n.placement.link, n.resolution.is_some(), n.text.clone());
        let name = |s: LinkState| serde_json::to_value(s).unwrap().as_str().unwrap_or_default().to_string();
        match old.annotations.iter().find(|o| o.id == n.id) {
            None => d.annotations.push(format!("+ {} at {}", n.id, f(rate, n.placement.timeline_start))),
            Some(o) if state(o) != state(n) || o.placement.timeline_start != n.placement.timeline_start => {
                let mut parts = vec![];
                if o.placement.link != n.placement.link {
                    parts.push(format!("{}→{}", name(o.placement.link), name(n.placement.link)));
                }
                if o.placement.timeline_start != n.placement.timeline_start {
                    parts.push(format!("at {}→{}", f(rate, o.placement.timeline_start), f(rate, n.placement.timeline_start)));
                }
                if o.resolution.is_some() != n.resolution.is_some() {
                    parts.push(if n.resolution.is_some() { "resolved" } else { "reopened" }.into());
                }
                if o.text != n.text {
                    parts.push("text".into());
                }
                d.annotations.push(format!("~ {} {}", n.id, parts.join(", ")));
            }
            _ => {}
        }
    }
    for o in old.annotations.iter().filter(|o| !new.annotations.iter().any(|n| n.id == o.id)) {
        d.annotations.push(format!("- {}", o.id));
    }
    d.affected = span.map(|(a, b)| [f(rate, a), f(rate, b)]);
    d
}
