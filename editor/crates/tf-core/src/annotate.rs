// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Notes pinned to frames. The anchor remembers which source material was marked. After every edit
//! the placement is derived again from the clips that carry that material now, so a note follows
//! moves, trims and splits, and says so when its fragment is gone.

use crate::geometry::{place, region_to_canvas, region_to_source};
use crate::model::*;
use crate::time::Ticks;

/// What the author marked.
pub struct Mark<'a> {
    pub sequence: &'a Sequence,
    pub start: Ticks,
    pub end: Ticks,
    pub range: bool,
    pub region: Option<Region>,
    /// Clip chosen explicitly, for example the one selected in the timeline.
    pub clip_id: Option<&'a str>,
}

/// Source size of a clip's picture, if it has one.
fn picture_size(project: &Project, clip: &Clip) -> Option<(f64, f64)> {
    let v = project.asset(clip.asset_id()?)?.video.as_ref()?;
    Some((v.width as f64, v.height as f64))
}

fn covers(project: &Project, seq: &Sequence, clip: &Clip, t: Ticks, x: f64, y: f64) -> bool {
    let (cw, ch) = (seq.width as f64, seq.height as f64);
    let s = clip.state_at(t);
    picture_size(project, clip).is_some_and(|(w, h)| place(cw, ch, w, h, &s.crop, &s.transform).covers(x * cw, y * ch))
}

/// Track whose material the mark refers to: the chosen clip's, else the topmost picture under the
/// marked point, else any picture, else sound.
fn marked_track<'a>(project: &Project, m: &Mark<'a>) -> Option<&'a Track> {
    if let Some(id) = m.clip_id {
        let (t, c) = m.sequence.locate(id)?;
        let track = &m.sequence.tracks[t];
        if track.clips[c].start < m.end && track.clips[c].end() > m.start {
            return Some(track);
        }
    }
    let (x, y) = m.region.map_or((0.5, 0.5), |r| (r.x + r.w / 2.0, r.y + r.h / 2.0));
    let pictures = || m.sequence.tracks.iter().rev().filter(|t| t.kind == TrackKind::Video && !t.hidden);
    let first = |t: &Track| t.clips.iter().find(|c| c.start < m.end && c.end() > m.start).cloned();
    pictures()
        .find(|t| first(t).is_some_and(|c| covers(project, m.sequence, &c, m.start.max(c.start), x, y)))
        .or_else(|| pictures().find(|t| first(t).is_some()))
        .or_else(|| m.sequence.tracks.iter().find(|t| t.kind == TrackKind::Audio && first(t).is_some()))
}

pub fn anchor(project: &Project, m: &Mark) -> Anchor {
    let track = marked_track(project, m);
    let hit: Vec<&Clip> = track.iter().flat_map(|t| &t.clips).filter(|c| c.start < m.end && c.end() > m.start).collect();
    let pieces = hit
        .iter()
        .map(|c| {
            let (from, to) = (m.start.max(c.start), m.end.min(c.end()));
            let (source_start, source_end) = c.uses(from, to);
            AnchorPiece { clip_id: c.id.clone(), lineage: c.lineage.clone(), asset_id: c.asset_id().map(Into::into), source_start, source_end }
        })
        .collect();
    let (cw, ch) = (m.sequence.width as f64, m.sequence.height as f64);
    let source_region = m.region.as_ref().and_then(|r| {
        let clip = hit.first()?;
        let (w, h) = picture_size(project, clip)?;
        let s = clip.state_at(m.start.max(clip.start));
        Some(region_to_source(r, &place(cw, ch, w, h, &s.crop, &s.transform), cw, ch, &s.crop))
    });
    Anchor {
        sequence_id: m.sequence.id.clone(),
        revision: project.revision,
        timeline_start: m.start,
        timeline_end: m.end,
        range: m.range,
        pieces,
        region: m.region,
        source_region,
    }
}

/// Derives where the anchored material is now. `previous` supplies the last known position.
pub fn locate(project: &Project, a: &Anchor, previous: Option<&Placement>, revision: u64) -> Placement {
    let last = previous.map_or((a.timeline_start, a.timeline_end), |p| (p.timeline_start, p.timeline_end));
    let detached = |reason| {
        let kept = previous.and_then(|p| p.detached.clone());
        Placement {
            link: LinkState::Detached,
            timeline_start: last.0,
            timeline_end: last.1,
            segments: vec![],
            region: a.region,
            detached: Some(kept.unwrap_or(Detached { reason, revision })),
        }
    };
    let Some(seq) = project.sequence(&a.sequence_id) else { return detached(DetachReason::SequenceDeleted) };
    if a.pieces.is_empty() {
        return Placement {
            link: LinkState::TimelineOnly,
            timeline_start: last.0,
            timeline_end: last.1,
            segments: vec![],
            region: a.region,
            detached: None,
        };
    }
    let (mut segments, mut replaced): (Vec<Segment>, bool) = (vec![], false);
    let mut missing = false;
    let carried = |id: &str| previous.is_some_and(|p| p.segments.iter().any(|s| s.clip_id == id));
    for piece in &a.pieces {
        // Trimming a cut open again can put the same material on the timeline twice. Every source
        // instant then belongs to one clip only: the one that carried it so far.
        let mut clips: Vec<&Clip> = seq.clips().filter(|c| c.lineage == piece.lineage).collect();
        clips.sort_by_key(|c| (!carried(&c.id), c.id != piece.clip_id, c.start));
        let mut open = vec![(piece.source_start, piece.source_end)];
        for clip in clips {
            let mut rest = vec![];
            for (start, end) in open {
                let (from, to) = (start.max(clip.source_in), end.min(clip.source_out()));
                if from >= to {
                    rest.push((start, end));
                    continue;
                }
                rest.extend([(start, from), (to, end)].into_iter().filter(|(a, b)| a < b));
                replaced |= clip.asset_id() != piece.asset_id.as_deref();
                let (timeline_start, timeline_end) = clip.plays(from, to);
                segments.push(Segment {
                    clip_id: clip.id.clone(),
                    asset_id: clip.asset_id().map(Into::into),
                    timeline_start,
                    timeline_end,
                    source_start: from,
                    source_end: to,
                });
            }
            open = rest;
        }
        // Changing the speed rounds a clip to whole frames. Less than half of one is no loss.
        let slack = (seq.rate.frame_ticks() / 2).min((piece.source_end - piece.source_start) / 2);
        missing |= open.iter().any(|(a, b)| b - a > slack);
    }
    if segments.is_empty() {
        let survives = a.pieces.iter().any(|p| seq.clips().any(|c| c.id == p.clip_id));
        return detached(if survives { DetachReason::TrimmedOut } else { DetachReason::ClipDeleted });
    }
    segments.sort_by_key(|s| s.timeline_start);
    let region = a.source_region.as_ref().zip(seq.clip(&segments[0].clip_id)).and_then(|(r, clip)| {
        let (w, h) = picture_size(project, clip)?;
        let (cw, ch) = (seq.width as f64, seq.height as f64);
        let s = clip.state_at(segments[0].timeline_start);
        Some(region_to_canvas(r, &place(cw, ch, w, h, &s.crop, &s.transform), cw, ch, &s.crop))
    });
    Placement {
        link: match () {
            _ if replaced => LinkState::SourceReplaced,
            _ if missing => LinkState::Partial,
            _ => LinkState::Attached,
        },
        timeline_start: segments[0].timeline_start,
        timeline_end: segments.iter().map(|s| s.timeline_end).max().unwrap(),
        region: region.or(a.region),
        segments,
        detached: None,
    }
}

/// Re-derives every note. Called once per committed change.
pub fn refresh(project: &mut Project, revision: u64) {
    let placed: Vec<Placement> =
        project.annotations.iter().map(|n| locate(project, &n.anchor, Some(&n.placement), revision)).collect();
    for (note, placement) in project.annotations.iter_mut().zip(placed) {
        note.placement = placement;
    }
}

/// Carries last known positions along when time is removed or inserted. Notes that still have their
/// material are placed again by [`refresh`]; the others stay next to the spot where it used to be.
pub fn shift(project: &mut Project, sequence_id: &str, map: impl Fn(Ticks) -> Ticks) {
    for note in project.annotations.iter_mut().filter(|n| n.anchor.sequence_id == sequence_id) {
        let p = &mut note.placement;
        let frame = if note.anchor.range { 1 } else { p.timeline_end - p.timeline_start };
        (p.timeline_start, p.timeline_end) = (map(p.timeline_start), map(p.timeline_end));
        p.timeline_end = p.timeline_end.max(p.timeline_start + frame);
    }
}
