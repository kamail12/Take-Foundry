// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Random edit sessions. Whatever happens, the timeline stays valid and notes tell the truth.
mod common;
use common::*;
use proptest::prelude::*;
use serde_json::{Value, json};
use tf_core::eval::layers_at;
use tf_core::*;

fn base() -> Project {
    let (p, ..) = cut_project();
    let v2 = p.active().tracks[1].id.clone();
    run(&p, json!([
        { "type": "clip.insert", "assetId": "ovl", "start": "60f", "duration": "120f", "trackId": v2 },
        { "type": "clip.insert", "assetId": "mus", "start": "0f", "duration": "480f" },
        { "type": "annotation.add", "at": "10f", "text": "a" },
        { "type": "annotation.add", "at": "130f", "text": "b", "region": { "x": 0.4, "y": 0.4, "w": 0.2, "h": 0.2 } },
        { "type": "annotation.add", "start": "200f", "end": "300f", "text": "c" },
        { "type": "annotation.add", "at": "479f", "text": "d" },
        { "type": "caption.add", "start": "100f", "end": "140f", "text": "e" },
    ]))
}

/// Turns three random numbers into an operation aimed at an existing clip.
fn op(p: &Project, kind: u8, pick: usize, n: i64) -> Value {
    let clips: Vec<&Clip> = p.active().clips().collect();
    let Some(c) = clips.get(pick % clips.len().max(1)) else { return json!({ "type": "gap.insert", "at": "0f", "duration": "10f" }) };
    let (a, d) = (FPS.frame_at(c.start), FPS.frame_at(c.duration));
    let inside = a + n.rem_euclid(d.max(2) - 1) + 1;
    let ripple = ["none", "tracks", "all"][pick % 3];
    let speed = [0.5, 0.75, 1.0, 1.3, 2.0, 7.0][n as usize % 6];
    let kind_of = ["dissolve", "whip", "push"][pick % 3];
    match kind % 11 {
        0 => json!({ "type": "clip.split", "clipId": c.id, "at": format!("{inside}f") }),
        1 => json!({ "type": "clip.trim", "clipId": c.id, "start": format!("{inside}f"), "ripple": ripple }),
        2 => json!({ "type": "clip.trim", "clipId": c.id, "end": format!("{inside}f"), "ripple": ripple }),
        3 => json!({ "type": "clip.move", "clipIds": [c.id], "by": format!("{}f", n % 200), "overwrite": pick.is_multiple_of(2) }),
        4 => json!({ "type": "clip.delete", "clipIds": [c.id], "ripple": ripple }),
        5 => json!({ "type": "range.delete", "start": format!("{}f", n % 400), "end": format!("{}f", n % 400 + 1 + pick as i64 % 90) }),
        6 => json!({ "type": "gap.insert", "at": format!("{}f", n % 400), "duration": format!("{}f", 1 + pick % 50) }),
        7 => json!({ "type": "clip.speed", "clipId": c.id, "speed": speed, "reverse": n % 5 == 0, "ripple": ripple }),
        8 => json!({ "type": "clip.freeze", "clipId": c.id, "at": format!("{inside}f"), "duration": format!("{}f", 1 + n % 40) }),
        9 => json!({ "type": "clip.transition", "clipId": c.id, "duration": format!("{}f", n % 40), "kind": kind_of }),
        _ => json!({ "type": "clip.trim", "clipId": c.id, "end": format!("{}f", a + d + n % 40), "ripple": ripple }),
    }
}

/// Independent check of every note against the clips on the timeline.
fn notes_are_truthful(p: &Project) {
    let seq = p.active();
    for n in &p.annotations {
        let (mut live, mut gap) = (false, false);
        for piece in &n.anchor.pieces {
            let mut parts: Vec<_> = seq.clips().filter(|c| c.lineage == piece.lineage).map(|c| (c.source_in, c.source_out())).collect();
            parts.sort_unstable();
            // Half a frame may get lost when a clip at another speed is rounded to whole frames.
            let slack = (FPS.frame_ticks() / 2).min((piece.source_end - piece.source_start) / 2);
            let mut at = piece.source_start;
            for (a, b) in parts.into_iter().filter(|(a, b)| *a < piece.source_end && *b > piece.source_start) {
                live = true;
                gap |= a - at > slack;
                at = at.max(b);
            }
            gap |= piece.source_end - at > slack;
        }
        let expected = match (live, gap) {
            (false, _) => LinkState::Detached,
            (_, true) => LinkState::Partial,
            _ => LinkState::Attached,
        };
        assert_eq!(n.placement.link, expected, "{}", n.id);
        for s in &n.placement.segments {
            let c = seq.clip(&s.clip_id).expect("segment names a clip on the timeline");
            assert_eq!((s.timeline_start, s.timeline_end), c.plays(s.source_start, s.source_end));
            assert!(s.timeline_start >= c.start && s.timeline_end <= c.end(), "{s:?} {:?}", (c.start, c.end(), c.source_in, c.source_out(), c.speed, c.reverse, c.duration));
        }
        assert_eq!(n.placement.segments.is_empty(), n.placement.detached.is_some());
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 400, ..Default::default() })]

    #[test]
    fn random_sessions_keep_every_invariant(moves in prop::collection::vec((any::<u8>(), 0usize..1000, 0i64..5000), 1..25)) {
        let mut p = base();
        for (kind, pick, n) in moves {
            let step = op(&p, kind, pick, n);
            if let Ok((next, _)) = try_run(&p, json!([step])) {
                prop_assert_eq!(next.revision, p.revision + 1);
                tf_core::validate::validate(&next).unwrap();
                notes_are_truthful(&next);
                p = next;
            }
        }
    }

    #[test]
    fn splitting_changes_nothing_on_screen(cuts in prop::collection::vec((0usize..1000, 0i64..5000), 1..8)) {
        let start = base();
        let mut p = start.clone();
        for (pick, n) in cuts {
            if let Ok((next, _)) = try_run(&p, json!([op(&p, 0, pick, n)])) { p = next; }
        }
        for frame in 0..480 {
            let see = |p: &Project| layers_at(p.active(), f(frame)).iter().map(|l| (l.clip.asset_id().map(String::from), l.source_time, l.opacity.to_bits())).collect::<Vec<_>>();
            prop_assert_eq!(see(&start), see(&p), "frame {}", frame);
        }
    }

    #[test]
    fn removing_time_leaves_the_rest_identical(a in 0i64..470, len in 1i64..200) {
        let p = base();
        let q = run(&p, json!([{ "type": "range.delete", "start": format!("{a}f"), "end": format!("{}f", a + len) }]));
        for frame in (0..480).filter(|n| *n < a || *n >= a + len) {
            let moved = if frame < a { frame } else { frame - len };
            for (x, y) in p.active().tracks.iter().zip(&q.active().tracks) {
                let see = |t: &Track, n: i64| t.clip_at(f(n)).map(|c| (c.asset_id().map(String::from), c.source_at(f(n))));
                prop_assert_eq!(see(x, frame), see(y, moved), "track {} frame {}", x.name, frame);
            }
        }
    }

    #[test]
    fn linked_sound_never_drifts_from_its_picture(moves in prop::collection::vec((any::<u8>(), 0usize..1000, 0i64..5000), 1..20)) {
        let mut p = base();
        for (kind, pick, n) in moves {
            if let Ok((next, _)) = try_run(&p, json!([op(&p, kind, pick, n)])) { p = next; }
            let seq = p.active();
            for v in &seq.tracks[0].clips {
                for id in seq.linked(&v.id).iter().skip(1) {
                    let a = seq.clip(id).unwrap();
                    let (from, to) = (v.start.max(a.start), v.end().min(a.end()));
                    if from < to {
                        prop_assert!((v.source_at(from) - a.source_at(from)).abs() <= 8, "{} and {}", v.id, a.id);
                    }
                }
            }
        }
    }

    #[test]
    fn frames_and_ticks_round_trip(num in prop::sample::select(vec![24u32, 25, 30, 50, 60, 24000, 30000, 60000]), n in 0i64..10_000_000) {
        let r = Rate::new(num, if num > 1000 { 1001 } else { 1 });
        prop_assert!(r.is_exact());
        prop_assert_eq!(r.frame_at(r.frame_start(n)), n);
        prop_assert_eq!(r.frame_at(r.frame_start(n + 1) - 1), n);
        prop_assert_eq!(TimeArg::Text(format!("{n}f")).resolve(r).unwrap(), r.frame_start(n));
    }
}
