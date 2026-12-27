// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! What is visible and audible at an instant. Preview and export both ask this module.

use crate::model::*;
use crate::motion::{Ease, State, Transition, TransitionKind};
use crate::time::Ticks;

#[derive(Clone, Debug, PartialEq)]
pub struct Layer<'a> {
    pub clip: &'a Clip,
    /// Instant of the source to show. May fall outside the trimmed part during a transition.
    pub source_time: Ticks,
    /// Position, look and mask at this instant.
    pub state: State,
    /// With fades.
    pub opacity: f64,
}

/// Change from one clip to the next.
#[derive(Clone, Debug, PartialEq)]
pub struct Passage<'a> {
    pub from: Layer<'a>,
    pub to: Layer<'a>,
    pub transition: &'a Transition,
    /// 0 shows the old clip only, 1 the new one.
    pub progress: f64,
}

#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum Node<'a> {
    Layer(Layer<'a>),
    Passage(Box<Passage<'a>>),
}

/// Smooth ramp used for dissolves, matching the look of first-generation cuts.
pub fn smooth(p: f64) -> f64 {
    let p = p.clamp(0.0, 1.0);
    p * p * (3.0 - 2.0 * p)
}

fn fade(clip: &Clip, t: Ticks) -> f64 {
    let into = t - clip.start;
    let left = clip.end() - t;
    let mut o = 1.0;
    if clip.fade_in > 0 && into < clip.fade_in {
        o *= into.max(0) as f64 / clip.fade_in as f64;
    }
    if clip.fade_out > 0 && left < clip.fade_out {
        o *= left.max(0) as f64 / clip.fade_out as f64;
    }
    o
}

fn layer(clip: &Clip, t: Ticks, fades: bool) -> Layer<'_> {
    let state = clip.state_at(t);
    let opacity = state.opacity * if fades { fade(clip, t) } else { 1.0 };
    Layer { clip, source_time: clip.source_at(t), state, opacity }
}

/// Half length of the transition into `clips[i]`, zero unless the previous clip touches it.
pub fn dissolve_half(clips: &[Clip], i: usize) -> Ticks {
    match i.checked_sub(1).map(|p| &clips[p]) {
        Some(prev) if clips[i].crossfade > 0 && prev.end() == clips[i].start => {
            (clips[i].crossfade / 2).min(prev.duration).min(clips[i].duration)
        }
        _ => 0,
    }
}

fn track_node(track: &Track, t: Ticks) -> Option<Node<'_>> {
    let clips = &track.clips;
    let next = clips.partition_point(|c| c.start <= t);
    // The transition into the next clip may have begun, or the one into this clip may still run.
    for i in [next, next.wrapping_sub(1)].into_iter().filter(|&i| i < clips.len()) {
        let half = dissolve_half(clips, i);
        let into = t - clips[i].start + half;
        if half > 0 && (0..2 * half).contains(&into) {
            let transition = &clips[i].transition;
            let p = into as f64 / (2 * half) as f64;
            let gentle = matches!(transition.kind, TransitionKind::Dissolve | TransitionKind::Dip) && transition.ease == Ease::default();
            return Some(Node::Passage(Box::new(Passage {
                from: layer(&clips[i - 1], t, i == next),
                to: layer(&clips[i], t, false),
                transition,
                progress: if gentle { smooth(p) } else { transition.ease.at(p) },
            })));
        }
    }
    let clip = clips.get(next.checked_sub(1)?).filter(|c| c.contains(t))?;
    Some(Node::Layer(layer(clip, t, true)))
}

/// What is on screen, from bottom to top.
pub fn nodes_at(seq: &Sequence, t: Ticks) -> Vec<Node<'_>> {
    let shown = seq.tracks.iter().filter(|t| t.kind == TrackKind::Video && !t.hidden);
    let nodes = shown.filter_map(|track| track_node(track, t));
    nodes.filter(|n| !matches!(n, Node::Layer(l) if l.opacity <= 0.0)).collect()
}

/// Every clip that takes part in the picture, from bottom to top. During a transition the new clip's
/// opacity includes how far it has come.
pub fn layers_at(seq: &Sequence, t: Ticks) -> Vec<Layer<'_>> {
    let mut out = vec![];
    for n in nodes_at(seq, t) {
        match n {
            Node::Layer(l) => out.push(l),
            Node::Passage(p) => {
                let Passage { from, mut to, progress, .. } = *p;
                to.opacity *= progress;
                out.extend([from, to]);
            }
        }
    }
    out.retain(|l| l.opacity > 0.0);
    out
}

pub fn captions_at(seq: &Sequence, t: Ticks) -> impl Iterator<Item = &Caption> {
    seq.captions.iter().filter(move |c| c.start <= t && t < c.end)
}

/// Audio tracks that reach the mix, after mute and solo.
pub fn audible_tracks(seq: &Sequence) -> Vec<&Track> {
    let solo = seq.tracks.iter().any(|t| t.kind == TrackKind::Audio && t.solo);
    seq.tracks.iter().filter(|t| t.kind == TrackKind::Audio && !t.muted && (!solo || t.solo)).collect()
}
