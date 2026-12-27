// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Notes must keep pointing at the marked material, or say clearly that it is gone.
mod common;
use common::*;
use serde_json::{Value, json};
use tf_core::*;

fn note(p: &Project) -> &Annotation {
    p.annotations.last().unwrap()
}
fn at(p: &Project) -> (LinkState, i64, i64) {
    let n = &note(p).placement;
    (n.link, FPS.frame_at(n.timeline_start), FPS.frame_at(n.timeline_end))
}
fn reason(p: &Project) -> Option<DetachReason> {
    note(p).placement.detached.as_ref().map(|d| d.reason)
}
/// Project with one note on frame 120, five seconds into the first clip.
fn pinned(extra: Value) -> (Project, String, String, String) {
    let (p, pic, snd, second) = cut_project();
    let mut op = json!({ "type": "annotation.add", "at": "120f", "text": "Rozjaśnij twarz" });
    op.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    (run(&p, json!([op])), pic, snd, second)
}

#[test]
fn a_note_stores_timeline_clip_source_time_and_revision() {
    let (base, ..) = cut_project();
    let (p, pic, ..) = pinned(json!({}));
    let n = note(&p);
    assert_eq!((n.anchor.revision, p.revision), (base.revision, base.revision + 1));
    assert_eq!((n.anchor.timeline_start, n.anchor.timeline_end, n.anchor.range), (f(120), f(121), false));
    let piece = &n.anchor.pieces[0];
    assert_eq!((piece.clip_id.as_str(), piece.asset_id.as_deref()), (pic.as_str(), Some("cam")));
    assert_eq!(piece.source_start, tf_core::time::from_seconds(5.0));
    assert_eq!(at(&p), (LinkState::Attached, 120, 121));
}

#[test]
fn moving_the_clip_moves_the_note() {
    let (p, pic, ..) = pinned(json!({}));
    let v2 = p.active().tracks[1].id.clone();
    let q = run(&p, json!([{ "type": "clip.move", "clipIds": [pic], "start": "600f", "trackId": v2 }]));
    assert_eq!(at(&q), (LinkState::Attached, 720, 721));
    assert_eq!(note(&q).anchor, note(&p).anchor, "the anchor itself never changes");
}

#[test]
fn trimming_keeps_the_note_on_its_picture_or_detaches_it() {
    let (p, pic, ..) = pinned(json!({}));
    let kept = run(&p, json!([{ "type": "clip.trim", "clipId": pic, "start": "100f" }]));
    assert_eq!(at(&kept), (LinkState::Attached, 120, 121));
    let closer = run(&p, json!([{ "type": "clip.trim", "clipId": pic, "start": "100f", "ripple": "all" }]));
    assert_eq!(at(&closer), (LinkState::Attached, 20, 21), "ripple moves the picture, the note follows");
    let edge = run(&p, json!([{ "type": "clip.trim", "clipId": pic, "start": "120f" }]));
    assert_eq!(at(&edge).0, LinkState::Attached, "the first remaining frame still counts");
    let lost = run(&p, json!([{ "type": "clip.trim", "clipId": pic, "start": "121f" }]));
    assert_eq!((at(&lost), reason(&lost)), ((LinkState::Detached, 120, 121), Some(DetachReason::TrimmedOut)));
    assert_eq!(note(&lost).placement.detached.as_ref().unwrap().revision, lost.revision);
    let back = run(&lost, json!([{ "type": "clip.trim", "clipId": pic, "start": "0f" }]));
    assert_eq!((at(&back), reason(&back)), ((LinkState::Attached, 120, 121), None), "revealing the frame again restores the link");
}

#[test]
fn splitting_hands_the_note_to_the_part_that_shows_it() {
    let (p, pic, ..) = pinned(json!({}));
    let (q, o) = try_run(&p, json!([{ "type": "clip.split", "clipId": pic, "at": "100f" }])).unwrap();
    let right = o.created[0].ids[0].clone();
    assert_eq!(at(&q), (LinkState::Attached, 120, 121));
    assert_eq!(note(&q).placement.segments[0].clip_id, right);
    let moved = run(&q, json!([{ "type": "clip.move", "clipIds": [right], "by": "1000f" }]));
    assert_eq!(at(&moved), (LinkState::Attached, 1120, 1121));
    let gone = run(&q, json!([{ "type": "clip.delete", "clipIds": [right] }]));
    assert_eq!(at(&gone).0, LinkState::Detached);
    let other = run(&q, json!([{ "type": "clip.delete", "clipIds": [pic], "ripple": "all" }]));
    assert_eq!(at(&other), (LinkState::Attached, 20, 21), "removing the other part leaves the note alone");
}

#[test]
fn deleting_the_clip_detaches_the_note_and_keeps_its_history() {
    let (p, pic, ..) = pinned(json!({}));
    let q = run(&p, json!([{ "type": "clip.delete", "clipIds": [pic], "ripple": "all" }]));
    assert_eq!((at(&q).0, reason(&q)), (LinkState::Detached, Some(DetachReason::ClipDeleted)));
    let n = note(&q);
    assert_eq!((n.text.as_str(), n.anchor.pieces[0].source_start), ("Rozjaśnij twarz", tf_core::time::from_seconds(5.0)));
    assert!(n.placement.segments.is_empty(), "a detached note never claims a clip");
    let later = run(&q, json!([{ "type": "caption.add", "start": "0f", "end": "9f", "text": "x" }]));
    assert_eq!(note(&later).placement.detached.as_ref().unwrap().revision, q.revision, "the first loss is the one recorded");
}

#[test]
fn deleting_time_around_and_over_the_note() {
    let (p, ..) = pinned(json!({}));
    let before = run(&p, json!([{ "type": "range.delete", "start": "24f", "end": "72f" }]));
    assert_eq!(at(&before), (LinkState::Attached, 72, 73));
    let after = run(&p, json!([{ "type": "range.delete", "start": "130f", "end": "200f" }]));
    assert_eq!(at(&after), (LinkState::Attached, 120, 121));
    let over = run(&p, json!([{ "type": "range.delete", "start": "110f", "end": "130f" }]));
    assert_eq!((at(&over), reason(&over)), ((LinkState::Detached, 110, 111), Some(DetachReason::TrimmedOut)));
    let gap = run(&p, json!([{ "type": "gap.insert", "at": "60f", "duration": "24f" }]));
    assert_eq!(at(&gap), (LinkState::Attached, 144, 145));
}

#[test]
fn overwriting_the_marked_frame_detaches_the_note() {
    let (p, pic, _, second) = pinned(json!({}));
    let q = run(&p, json!([{ "type": "clip.move", "clipIds": [second], "start": "110f", "overwrite": true }]));
    assert!(q.clip(&pic).is_some());
    assert_eq!((at(&q).0, reason(&q)), (LinkState::Detached, Some(DetachReason::TrimmedOut)));
}

#[test]
fn a_range_note_over_a_cut_tracks_each_clip() {
    let (p, pic, _, second) = cut_project();
    let p = run(&p, json!([{ "type": "annotation.add", "start": "200f", "end": "280f", "text": "Za długie przejście" }]));
    assert_eq!(at(&p), (LinkState::Attached, 200, 280));
    let clips: Vec<_> = note(&p).anchor.pieces.iter().map(|x| x.clip_id.clone()).collect();
    assert_eq!(clips, [pic.clone(), second.clone()]);
    let q = run(&p, json!([{ "type": "clip.trim", "clipId": pic, "end": "220f", "ripple": "all" }]));
    assert_eq!(at(&q), (LinkState::Partial, 200, 260));
    let q = run(&q, json!([{ "type": "clip.delete", "clipIds": [pic] }]));
    assert_eq!(at(&q), (LinkState::Partial, 220, 260));
    let q = run(&q, json!([{ "type": "clip.delete", "clipIds": [second] }]));
    assert_eq!(at(&q).0, LinkState::Detached);
    let cut = run(&p, json!([{ "type": "range.delete", "start": "230f", "end": "250f" }]));
    assert_eq!(at(&cut), (LinkState::Partial, 200, 260));
}

#[test]
fn a_marked_area_follows_reframing_of_its_picture() {
    let (p, pic, ..) = pinned(json!({ "region": { "x": 0.5, "y": 0.25, "w": 0.25, "h": 0.25 } }));
    let n = note(&p);
    assert_eq!(n.anchor.source_region, Some(Region { x: 0.5, y: 0.25, w: 0.25, h: 0.25 }));
    let q = run(&p, json!([{ "type": "clip.set", "clipIds": [pic], "transform": { "scale": 0.5 } }]));
    let r = note(&q).placement.region.unwrap();
    for (a, b) in [(r.x, 0.5), (r.y, 0.375), (r.w, 0.125), (r.h, 0.125)] {
        assert!((a - b).abs() < 1e-9, "{r:?}");
    }
    assert_eq!(note(&q).anchor.region, n.anchor.region, "the original marking is preserved");
    for bad in [json!({ "x": -0.1, "y": 0, "w": 0.1, "h": 0.1 }), json!({ "x": 0.9, "y": 0, "w": 0.2, "h": 0.1 }), json!({ "x": 0, "y": 0, "w": 0, "h": 0.1 })] {
        assert!(try_run(&p, json!([{ "type": "annotation.add", "at": "1f", "text": "x", "region": bad }])).is_err());
    }
}

#[test]
fn the_marked_area_decides_between_overlay_and_background() {
    let (p, pic, ..) = cut_project();
    let v2 = p.active().tracks[1].id.clone();
    let (p, o) = try_run(&p, json!([
        { "type": "clip.insert", "assetId": "ovl", "start": "0f", "duration": "240f", "trackId": v2, "as": "o" },
        { "type": "clip.set", "clipIds": ["$o"], "transform": { "scale": 0.25, "x": 0.35, "y": 0.35 } },
    ])).unwrap();
    let overlay = o.created[0].ids[0].clone();
    let hit = |x: f64, extra: Value| {
        let mut op = json!({ "type": "annotation.add", "at": "50f", "text": "x", "region": { "x": x, "y": x, "w": 0.05, "h": 0.05 } });
        op.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        note(&run(&p, json!([op]))).anchor.pieces[0].clip_id.clone()
    };
    assert_eq!(hit(0.85, json!({})), overlay);
    assert_eq!(hit(0.1, json!({})), pic);
    assert_eq!(hit(0.85, json!({ "clipId": pic })), pic, "an explicit choice wins");
    let whole = run(&p, json!([{ "type": "annotation.add", "at": "50f", "text": "x" }]));
    assert_eq!(note(&whole).anchor.pieces[0].clip_id, pic, "without an area the note is about the main picture");
}

#[test]
fn notes_over_empty_time_mark_time_and_move_with_ripple() {
    let p = run(&project(), json!([{ "type": "annotation.add", "at": "100f", "text": "Tu wejdzie plansza" }]));
    assert_eq!(at(&p), (LinkState::TimelineOnly, 100, 101));
    let q = run(&p, json!([{ "type": "gap.insert", "at": "50f", "duration": "10f" }]));
    assert_eq!(at(&q), (LinkState::TimelineOnly, 110, 111));
    let q = run(&q, json!([{ "type": "range.delete", "start": "0f", "end": "10f" }]));
    assert_eq!(at(&q), (LinkState::TimelineOnly, 100, 101));
}

#[test]
fn replacing_the_source_is_reported_not_hidden() {
    let mut p = project();
    let take = |n: u32, id: &str| Take { number: n, reason: String::new(), duration: f(240), picture_asset: Some(id.into()), audio_asset: None, settings: Value::Null };
    for id in ["w1", "w2"] {
        let mut a = asset(id, 10.0, true, false);
        a.origin = Some(AssetOrigin { system: "takefoundry-legacy".into(), shot_id: Some("wave".into()), take: None, role: Some("picture".into()), ..Default::default() });
        p.assets.push(a);
    }
    p.shots = vec![Shot { id: "wave".into(), scene_id: "x".into(), title: "Fala".into(), plan: String::new(), takes: vec![take(1, "w1"), take(2, "w2")], approved: None }];
    let (p, o) = try_run(&p, json!([{ "type": "clip.insert", "assetId": "w1", "start": "0f" }, { "type": "annotation.add", "at": "54f", "text": "Mocniej" }])).unwrap();
    let clip = o.created[0].ids[0].clone();
    let q = run(&p, json!([{ "type": "clip.take", "clipId": clip, "take": 2 }]));
    assert_eq!(at(&q), (LinkState::SourceReplaced, 54, 55));
    assert_eq!(note(&q).anchor.pieces[0].asset_id.as_deref(), Some("w1"));
    assert_eq!(note(&q).placement.segments[0].asset_id.as_deref(), Some("w2"));
    let back = run(&q, json!([{ "type": "clip.take", "clipId": clip, "take": 1 }]));
    assert_eq!(at(&back).0, LinkState::Attached);
    assert_eq!(try_run(&p, json!([{ "type": "clip.take", "clipId": clip, "take": 9 }])).unwrap_err().details.unwrap()["takes"], json!([1, 2]));
}

#[test]
fn an_agent_can_fix_and_resolve_in_one_batch() {
    let (p, _, snd, _) = pinned(json!({}));
    let id = note(&p).id.clone();
    let steps = serde_json::from_value::<Vec<tf_core::ops::Step>>(json!([
        { "type": "clip.set", "clipIds": [snd], "gainDb": 4 },
        { "type": "annotation.resolve", "id": id, "note": "Głos +4 dB" },
    ])).unwrap();
    let (q, _) = tf_core::ops::apply(&p, &steps, &stamp(Author::Agent)).unwrap();
    let r = note(&q).resolution.as_ref().unwrap();
    assert_eq!((r.by, r.revision, r.note.as_str()), (Author::Agent, q.revision, "Głos +4 dB"));
    assert_eq!(try_run(&q, json!([{ "type": "annotation.resolve", "id": id }])).unwrap_err().code, "already_resolved");
    let open = run(&q, json!([{ "type": "annotation.reopen", "id": id }]));
    assert!(note(&open).resolution.is_none());
}

#[test]
fn relinking_pins_a_detached_note_to_new_material() {
    let (p, pic, _, second) = pinned(json!({}));
    let q = run(&p, json!([{ "type": "clip.delete", "clipIds": [pic] }]));
    let id = note(&q).id.clone();
    let r = run(&q, json!([{ "type": "annotation.relink", "id": id, "at": "300f" }]));
    assert_eq!(at(&r), (LinkState::Attached, 300, 301));
    assert_eq!(note(&r).anchor.pieces[0].clip_id, second);
    assert!(try_run(&q, json!([{ "type": "annotation.relink", "id": id, "at": "100f" }])).is_err(), "nothing to link to");
}

#[test]
fn deleting_the_sequence_detaches_its_notes() {
    let (p, ..) = pinned(json!({}));
    let main = p.active_sequence.clone();
    let q = run(&p, json!([
        { "type": "sequence.add", "name": "Other", "width": 1080, "height": 1920 },
        { "type": "sequence.delete", "sequenceId": main },
    ]));
    assert_eq!((at(&q).0, reason(&q)), (LinkState::Detached, Some(DetachReason::SequenceDeleted)));
}

#[test]
fn material_shown_twice_keeps_the_note_on_the_clip_that_carried_it() {
    let (p, pic, ..) = pinned(json!({}));
    let (q, o) = try_run(&p, json!([
        { "type": "clip.split", "clipId": pic, "at": "100f", "as": "r" },
        { "type": "clip.move", "clipIds": ["$r"], "start": "1000f" },
    ])).unwrap();
    let right = o.created[0].ids[0].clone();
    assert_eq!(at(&q), (LinkState::Attached, 1020, 1021));
    let twice = run(&q, json!([{ "type": "clip.trim", "clipId": pic, "end": "140f" }]));
    assert_eq!(at(&twice), (LinkState::Attached, 1020, 1021));
    assert_eq!(note(&twice).placement.segments.len(), 1);
    let left = run(&twice, json!([{ "type": "clip.delete", "clipIds": [right] }]));
    assert_eq!(at(&left), (LinkState::Attached, 120, 121), "the other copy takes over");
}
