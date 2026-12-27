// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

mod common;
use common::*;
use serde_json::json;
use tf_core::*;

#[test]
fn insert_places_picture_and_linked_sound_and_then_appends() {
    let p = run(&project(), json!([
        { "type": "clip.insert", "assetId": "cam", "duration": "48f" },
        { "type": "clip.insert", "assetId": "cam", "duration": "24f", "sourceIn": "5s" },
        { "type": "clip.insert", "assetId": "mus", "start": "0f", "duration": "72f" },
    ]));
    assert_eq!(spans(&p, "V1"), [(0, 48, 0.0), (48, 72, 5.0)]);
    assert_eq!(spans(&p, "A1"), [(0, 48, 0.0), (48, 72, 5.0)]);
    assert_eq!(spans(&p, "A2"), [(0, 72, 0.0)], "music takes the first audio track with room");
    let v = &p.active().tracks[0].clips[0];
    assert_eq!(p.active().linked(&v.id).len(), 2);
}

#[test]
fn split_keeps_the_left_id_and_cuts_linked_sound_at_the_same_frame() {
    let (p, pic, snd, _) = cut_project();
    let (q, o) = try_run(&p, json!([{ "type": "clip.split", "clipId": snd, "at": "100f" }])).unwrap();
    assert_eq!(spans(&q, "V1"), [(0, 100, 0.0), (100, 240, 100.0 / 24.0), (240, 480, 20.0)]);
    assert_eq!(spans(&q, "V1"), spans(&q, "A1"));
    assert!(q.clip(&pic).is_some() && q.clip(&snd).is_some());
    let right = &o.created[0].ids;
    assert_eq!(right.len(), 2);
    assert_eq!(q.active().linked(&right[0]).len(), 2, "right parts are linked with each other");
    assert_eq!(q.active().linked(&pic).len(), 2, "left parts stay linked");
    for at in ["0f", "240f", "300f"] {
        assert_eq!(try_run(&p, json!([{ "type": "clip.split", "clipId": pic, "at": at }])).unwrap_err().code, "invalid_argument");
    }
}

#[test]
fn trim_respects_source_limits_and_neighbours() {
    let (p, pic, _, second) = cut_project();
    let q = run(&p, json!([{ "type": "clip.trim", "clipId": pic, "start": "24f", "end": "200f" }]));
    assert_eq!(spans(&q, "V1")[0], (24, 200, 1.0));
    assert_eq!(spans(&q, "A1")[0], (24, 200, 1.0));
    let back = run(&q, json!([{ "type": "clip.trim", "clipId": pic, "start": "0f", "end": "240f" }]));
    assert_eq!(spans(&back, "V1"), spans(&p, "V1"), "trimming is non-destructive");
    let e = try_run(&p, json!([{ "type": "clip.trim", "clipId": pic, "end": "241f" }])).unwrap_err();
    assert_eq!((e.code, e.details.unwrap()["clipId"].as_str()), ("overlap", Some(second.as_str())));
    let e = try_run(&q, json!([{ "type": "clip.move", "clipIds": [pic], "start": "600f" }, { "type": "clip.trim", "clipId": pic, "start": "500f" }])).unwrap_err();
    assert_eq!((e.code, &e.details.unwrap()["op"]), ("source_limit", &json!(1)));
}

#[test]
fn ripple_trim_keeps_the_clip_in_place_and_moves_the_rest() {
    let (p, pic, _, _) = cut_project();
    let p = run(&p, json!([{ "type": "caption.add", "start": "300f", "end": "320f", "text": "later" }]));
    let q = run(&p, json!([{ "type": "clip.trim", "clipId": pic, "start": "48f", "ripple": "all" }]));
    assert_eq!(spans(&q, "V1"), [(0, 192, 2.0), (192, 432, 20.0)]);
    assert_eq!(FPS.frame_at(q.active().captions[0].start), 252);
    let q = run(&p, json!([{ "type": "clip.trim", "clipId": pic, "end": "264f", "ripple": "all" }]));
    assert_eq!(spans(&q, "V1"), [(0, 264, 0.0), (264, 504, 20.0)]);
    assert_eq!(FPS.frame_at(q.active().captions[0].start), 324);
}

#[test]
fn move_takes_linked_clips_and_refuses_or_overwrites_collisions() {
    let (p, pic, _, second) = cut_project();
    let e = try_run(&p, json!([{ "type": "clip.move", "clipIds": [pic], "by": "24f" }])).unwrap_err();
    assert_eq!(e.code, "overlap");
    let q = run(&p, json!([{ "type": "clip.move", "clipIds": [pic], "by": "24f", "overwrite": true }]));
    assert_eq!(spans(&q, "V1"), [(24, 264, 0.0), (264, 480, 21.0)]);
    assert_eq!(spans(&q, "V1"), spans(&q, "A1"));
    assert!(q.clip(&second).is_some(), "the shortened clip keeps its id");
    let v2 = p.active().tracks[1].id.clone();
    let q = run(&p, json!([{ "type": "clip.move", "clipIds": [second], "start": "240f", "trackId": v2 }]));
    assert_eq!((spans(&q, "V1").len(), spans(&q, "V2").len(), spans(&q, "A1").len()), (1, 1, 2));
    // Over the first clip the linked sound finds the free track, without a target track it collides.
    let q = run(&p, json!([{ "type": "clip.move", "clipIds": [second], "start": "0f", "trackId": v2 }]));
    assert_eq!((spans(&q, "V2"), spans(&q, "A2")), (vec![(0, 240, 20.0)], vec![(0, 240, 20.0)]));
    assert_eq!(try_run(&p, json!([{ "type": "clip.move", "clipIds": [second], "start": "0f" }])).unwrap_err().code, "overlap");
    let a1 = p.active().tracks[2].id.clone();
    assert!(try_run(&p, json!([{ "type": "clip.move", "clipIds": [second], "trackId": a1 }])).is_err());
    assert!(try_run(&p, json!([{ "type": "clip.move", "clipIds": [pic], "by": "-1f" }])).is_err());
}

#[test]
fn moving_both_neighbours_together_does_not_collide_with_itself() {
    let (p, pic, _, second) = cut_project();
    let q = run(&p, json!([{ "type": "clip.move", "clipIds": [pic, second], "by": "10f" }]));
    assert_eq!(spans(&q, "V1"), [(10, 250, 0.0), (250, 490, 20.0)]);
}

#[test]
fn range_delete_cuts_every_track_and_closes_the_gap() {
    let (p, ..) = cut_project();
    let p = run(&p, json!([
        { "type": "clip.insert", "assetId": "mus", "start": "0f", "duration": "480f" },
        { "type": "caption.add", "start": "90f", "end": "130f", "text": "crosses the cut" },
        { "type": "caption.add", "start": "160f", "end": "190f", "text": "inside" },
        { "type": "caption.add", "start": "400f", "end": "420f", "text": "after" },
    ]));
    let q = run(&p, json!([{ "type": "range.delete", "start": "120f", "end": "360f" }]));
    assert_eq!(spans(&q, "V1"), [(0, 120, 0.0), (120, 240, 25.0)]);
    assert_eq!(spans(&q, "A1"), spans(&q, "V1"));
    assert_eq!(spans(&q, "A2"), [(0, 120, 0.0), (120, 240, 15.0)]);
    let caps: Vec<_> = q.active().captions.iter().map(|c| (FPS.frame_at(c.start), FPS.frame_at(c.end), c.text.as_str())).collect();
    assert_eq!(caps, [(90, 120, "crosses the cut"), (160, 180, "after")]);
    let gap = run(&p, json!([{ "type": "range.delete", "start": "120f", "end": "360f", "ripple": "none" }]));
    assert_eq!(spans(&gap, "V1"), [(0, 120, 0.0), (360, 480, 25.0)]);
    let texts = |p: &Project| p.active().captions.iter().map(|c| c.text.clone()).collect::<Vec<_>>();
    assert_eq!(texts(&gap), ["crosses the cut", "after"], "speech that is gone takes its caption along");
    for ripple in ["all", "none"] {
        let sliver = run(&p, json!([{ "type": "range.delete", "start": "92f", "end": "360f", "ripple": ripple }]));
        assert_eq!(texts(&sliver), ["after"], "two frames of a caption are not worth a flash");
    }
}

#[test]
fn ripple_delete_moves_overlays_and_shortens_a_bed_that_would_collide() {
    let (p, pic, _, _) = cut_project();
    let v2 = p.active().tracks[1].id.clone();
    let (p, _) = try_run(&p, json!([
        { "type": "clip.insert", "assetId": "ovl", "start": "300f", "duration": "48f", "trackId": v2 },
        { "type": "clip.insert", "assetId": "mus", "start": "0f", "duration": "360f" },
        { "type": "clip.insert", "assetId": "mus", "start": "360f", "duration": "120f", "trackId": p.active().tracks[3].id },
    ])).unwrap();
    let steps = json!([{ "type": "clip.delete", "clipIds": [pic], "ripple": "all" }]);
    let (q, o) = try_run(&p, steps).unwrap();
    assert_eq!(spans(&q, "V1"), [(0, 240, 20.0)]);
    assert_eq!(spans(&q, "V2"), [(60, 108, 0.0)]);
    assert_eq!(spans(&q, "A2"), [(0, 120, 0.0), (120, 240, 0.0)]);
    assert!(o.warnings[0].contains("lost its last 240 frames"), "{:?}", o.warnings);
    let only = run(&p, json!([{ "type": "clip.delete", "clipIds": [pic], "ripple": "tracks" }]));
    assert_eq!(spans(&only, "V2"), [(300, 348, 0.0)]);
}

#[test]
fn removing_or_trimming_an_overlay_or_an_effect_leaves_the_film_alone() {
    let (p, _, _, second) = cut_project();
    let v2 = p.active().tracks[1].id.clone();
    let a2 = p.active().tracks[3].id.clone();
    let p = run(&p, json!([
        { "type": "clip.insert", "assetId": "ovl", "start": "100f", "duration": "48f", "trackId": v2 },
        { "type": "clip.insert", "assetId": "ovl", "start": "400f", "duration": "48f", "trackId": v2 },
        { "type": "clip.insert", "assetId": "mus", "start": "50f", "duration": "60f", "trackId": a2 },
    ]));
    let on = |name: &str, n: usize| p.active().tracks.iter().find(|t| t.name == name).unwrap().clips[n].id.clone();
    let film = spans(&p, "V1");
    for op in [
        json!({ "type": "clip.delete", "clipIds": [on("V2", 0)], "ripple": "all" }),
        json!({ "type": "clip.delete", "clipIds": [on("A2", 0)], "ripple": "all" }),
        json!({ "type": "clip.trim", "clipId": on("V2", 0), "end": "120f", "ripple": "all" }),
        json!({ "type": "clip.trim", "clipId": on("V2", 0), "start": "120f", "ripple": "all" }),
        json!({ "type": "clip.trim", "clipId": on("A2", 0), "end": "60f", "ripple": "all" }),
    ] {
        let q = run(&p, json!([op]));
        assert_eq!((spans(&q, "V1"), spans(&q, "A1")), (film.clone(), film.clone()), "{op}");
        assert_eq!(spans(&q, "V2").last(), Some(&(400, 448, 0.0)), "{op}");
    }
    // Where the film has ended, the gap does close.
    let q = run(&p, json!([{ "type": "clip.delete", "clipIds": [second], "ripple": "none" }, { "type": "clip.insert", "assetId": "ovl", "start": "600f", "duration": "48f", "trackId": v2 }]));
    let q = run(&q, json!([{ "type": "clip.delete", "clipIds": [on("V2", 1)], "ripple": "all" }]));
    assert_eq!(spans(&q, "V2"), [(100, 148, 0.0), (552, 600, 0.0)]);
}

#[test]
fn locked_tracks_are_never_touched() {
    let (p, pic, snd, _) = cut_project();
    let a1 = p.active().tracks[2].id.clone();
    let p = run(&p, json!([{ "type": "track.set", "trackId": a1, "locked": true }]));
    for op in [
        json!({ "type": "clip.split", "clipId": pic, "at": "10f" }),
        json!({ "type": "clip.delete", "clipIds": [snd] }),
        json!({ "type": "clip.move", "clipIds": [pic], "by": "500f" }),
    ] {
        assert_eq!(try_run(&p, json!([op])).unwrap_err().code, "track_locked");
    }
    let q = run(&p, json!([{ "type": "range.delete", "start": "0f", "end": "10f" }]));
    assert_eq!(spans(&q, "A1"), spans(&p, "A1"));
}

#[test]
fn a_failed_batch_changes_nothing_and_names_the_operation() {
    let (p, pic, ..) = cut_project();
    let before = p.clone();
    let e = try_run(&p, json!([
        { "type": "clip.split", "clipId": pic, "at": "50f" },
        { "type": "clip.delete", "clipIds": ["c999"] },
    ])).unwrap_err();
    assert_eq!((e.code, &e.details.unwrap()["op"]), ("not_found", &json!(1)));
    assert_eq!(p, before);
}

#[test]
fn later_operations_can_use_ids_created_earlier_in_the_batch() {
    let (p, pic, ..) = cut_project();
    let q = run(&p, json!([
        { "type": "clip.split", "clipId": pic, "at": "100f", "as": "tail" },
        { "type": "clip.split", "clipId": "$tail", "at": "150f", "as": "end" },
        { "type": "clip.delete", "clipIds": ["$tail"], "ripple": "all" },
        { "type": "clip.set", "clipIds": ["$end.1"], "gainDb": -6 },
    ]));
    assert_eq!(spans(&q, "V1"), [(0, 100, 0.0), (100, 190, 6.25), (190, 430, 20.0)]);
    assert_eq!(q.active().tracks[2].clips[1].gain_db, -6.0);
    let e = try_run(&p, json!([{ "type": "clip.delete", "clipIds": ["$nope"] }])).unwrap_err();
    assert!(e.message.contains("nope"));
}

#[test]
fn the_same_batch_always_creates_the_same_ids() {
    let (p, pic, ..) = cut_project();
    let ops = json!([{ "type": "clip.split", "clipId": pic, "at": "50f" }, { "type": "caption.add", "start": "0f", "end": "10f", "text": "x" }]);
    assert_eq!(try_run(&p, ops.clone()).unwrap(), try_run(&p, ops).unwrap());
}

#[test]
fn properties_merge_and_are_checked() {
    let (p, pic, snd, _) = cut_project();
    let q = run(&p, json!([
        { "type": "clip.set", "clipIds": [pic], "transform": { "scale": 0.5, "x": 0.2 }, "opacity": 0.8 },
        { "type": "clip.set", "clipIds": [pic], "transform": { "y": -0.1 }, "fadeIn": "12f" },
        { "type": "clip.set", "clipIds": [snd], "gainDb": 3, "fadeOut": "1s" },
    ]));
    let c = q.clip(&pic).unwrap();
    assert_eq!((c.transform.scale, c.transform.x, c.transform.y, c.opacity, c.fade_in), (0.5, 0.2, -0.1, 0.8, f(12)));
    for bad in [
        json!({ "transform": { "scale": 0 } }),
        json!({ "transform": { "zoom": 2 } }),
        json!({ "opacity": 1.5 }),
        json!({ "gainDb": 3 }),
        json!({ "crop": { "left": 0.6, "right": 0.6 } }),
        json!({ "fadeIn": "200f", "fadeOut": "200f" }),
        json!({ "text": "not a title" }),
        json!({ "volume": 1 }),
    ] {
        let mut op = json!({ "type": "clip.set", "clipIds": [pic] });
        op.as_object_mut().unwrap().extend(bad.as_object().unwrap().clone());
        assert_eq!(try_run(&p, json!([op])).unwrap_err().code, "invalid_argument", "{op}");
    }
}

#[test]
fn crossfade_needs_a_neighbour_and_blends_symmetrically() {
    let (p, pic, _, second) = cut_project();
    assert_eq!(try_run(&p, json!([{ "type": "clip.transition", "clipId": pic, "duration": "10f" }])).unwrap_err().code, "not_adjacent");
    let q = run(&p, json!([{ "type": "clip.transition", "clipId": second, "duration": "24f" }]));
    let at = |n: i64| tf_core::eval::layers_at(q.active(), f(n)).iter().map(|l| (l.clip.id.clone(), l.opacity)).collect::<Vec<_>>();
    assert_eq!(at(227), [(pic.clone(), 1.0)]);
    assert_eq!(at(240), [(pic.clone(), 1.0), (second.clone(), 0.5)]);
    assert_eq!(at(252), [(second, 1.0)]);
    assert_eq!(q.active().tracks[2].clips[1].crossfade, f(24), "sound follows");
}

#[test]
fn vertical_copy_gets_new_ids_and_fills_the_canvas() {
    let (p, pic, ..) = cut_project();
    let main = p.active_sequence.clone();
    let q = run(&p, json!([{ "type": "sequence.add", "name": "Shorts", "width": 1080, "height": 1920, "copyOf": main, "fill": true }]));
    let seq = q.active();
    assert_eq!((seq.width, seq.height, seq.tracks.len()), (1080, 1920, 4));
    assert!(seq.clip(&pic).is_none());
    assert_eq!(seq.tracks[0].clips[0].transform.fit, Fit::Cover);
    assert_eq!(seq.linked(&seq.tracks[0].clips[0].id).len(), 2);
    assert_eq!(q.sequence(&main).unwrap(), p.active(), "the source sequence is untouched");
    let sound = seq.tracks.iter().filter(|t| t.kind == TrackKind::Audio).flat_map(|t| &t.clips);
    assert!(sound.map(|c| c.transform.fit).all(|f| f == Fit::Contain), "sound has no picture to fit");
}

#[test]
fn ducking_only_accepts_other_audio_tracks() {
    let (p, ..) = cut_project();
    let ids: Vec<String> = p.active().tracks.iter().map(|t| t.id.clone()).collect();
    let q = run(&p, json!([{ "type": "audio.duck", "trackId": ids[3], "by": [ids[2]], "amountDb": -12 }]));
    assert_eq!(q.active().tracks[3].duck.as_ref().unwrap().amount_db, -12.0);
    assert!(try_run(&p, json!([{ "type": "audio.duck", "trackId": ids[3], "by": [ids[3]], "amountDb": -12 }])).is_err());
    assert!(try_run(&p, json!([{ "type": "audio.duck", "trackId": ids[3], "by": [ids[0]], "amountDb": -12 }])).is_err());
    let off = run(&q, json!([{ "type": "audio.duck", "trackId": ids[3], "by": [ids[2]], "amountDb": 0 }]));
    assert!(off.active().tracks[3].duck.is_none());
}

#[test]
fn captions_come_from_words_that_survive_the_cut() {
    let (mut p, ..) = cut_project();
    let s = tf_core::time::from_seconds;
    let word = |a: f64, b: f64, t: &str| Word { start: s(a), end: s(b), text: t.into() };
    p.transcripts = vec![std::sync::Arc::new(Transcript {
        asset_id: "cam".into(),
        language: "pl".into(),
        words: vec![word(1.0, 1.4, "Dzień"), word(1.5, 2.0, "dobry."), word(4.0, 4.5, "Cięcie"), word(12.0, 12.4, "wycięte"), word(21.0, 21.5, "Koniec")],
    })];
    let q = run(&p, json!([{ "type": "caption.generate" }]));
    let caps: Vec<_> = q.active().captions.iter().map(|c| (FPS.frame_at(c.start), c.text.as_str())).collect();
    assert_eq!(caps, [(24, "Dzień dobry."), (96, "Cięcie"), (264, "Koniec")]);
    let again = run(&q, json!([{ "type": "caption.generate", "maxChars": 8 }]));
    assert_eq!(again.active().captions.len(), 4, "regenerating replaces captions in range");
    let cut = run(&q, json!([{ "type": "range.delete", "start": "90f", "end": "120f" }]));
    assert_eq!(cut.active().captions.len(), 2);
}

#[test]
fn projects_reload_exactly_and_broken_ones_are_refused() {
    let (p, ..) = cut_project();
    let text = serde_json::to_string(&p).unwrap();
    let back: Project = serde_json::from_str(&text).unwrap();
    assert_eq!(back, p);
    let mut bad = p.clone();
    bad.sequences[0].tracks[0].clips[1].start = f(200);
    assert_eq!(tf_core::validate::validate(&bad).unwrap_err().code, "invalid_project");
    let mut newer = p.clone();
    newer.schema_version = 99;
    assert_eq!(tf_core::validate::validate(&newer).unwrap_err().code, "newer_version");
}

#[test]
fn diff_is_short_and_names_what_moved() {
    let (p, pic, ..) = cut_project();
    let q = run(&p, json!([{ "type": "clip.split", "clipId": pic, "at": "100f" }, { "type": "caption.add", "start": "0f", "end": "24f", "text": "Hej" }]));
    let d = tf_core::diff::diff(&p, &q);
    assert_eq!(d.changes.len(), 5, "{:?}", d.changes);
    assert!(d.changes.iter().any(|c| c.starts_with(&format!("~ {pic} end 240f→100f"))), "{:?}", d.changes);
    assert_eq!(d.affected, Some(["0f".into(), "240f".into()]));
    assert_eq!(d.duration, None);
}

#[test]
fn speed_changes_the_length_and_keeps_the_same_part_of_the_source() {
    let (p, pic, sound, second) = cut_project();
    let q = run(&p, json!([{ "type": "clip.speed", "clipId": pic, "speed": 2 }]));
    assert_eq!(spans(&q, "V1"), [(0, 120, 0.0), (120, 360, 20.0)], "what follows moves up");
    assert_eq!(spans(&q, "A1"), spans(&q, "V1"), "sound stays with its picture");
    let c = q.clip(&pic).unwrap();
    assert_eq!((c.source_out(), c.source_at(f(60))), (f(240), f(120)));
    let q = run(&q, json!([{ "type": "clip.speed", "clipId": pic, "speed": 1 }]));
    assert_eq!(spans(&q, "V1"), spans(&p, "V1"), "and back again");
    let q = run(&p, json!([{ "type": "clip.speed", "clipId": pic, "duration": "480f" }]));
    assert_eq!((q.clip(&sound).unwrap().speed, spans(&q, "V1")[1].0), (0.5, 480));
    // Halves of a fast clip still show what the whole one showed.
    let fast = run(&p, json!([{ "type": "clip.speed", "clipId": pic, "speed": 2 }]));
    let cut = run(&fast, json!([{ "type": "clip.split", "clipId": pic, "at": "50f" }, { "type": "clip.trim", "clipId": pic, "start": "20f" }]));
    for n in 20..120 {
        assert_eq!(cut.active().tracks[0].clip_at(f(n)).unwrap().source_at(f(n)), f(n * 2));
    }
    let more = try_run(&cut, json!([{ "type": "clip.trim", "clipId": pic, "end": "51f" }])).unwrap_err();
    assert_eq!(more.code, "overlap");
    let limit = try_run(&fast, json!([{ "type": "clip.trim", "clipId": second, "end": "2000f" }])).unwrap_err();
    assert_eq!(limit.details.unwrap()["available"], "720f");
    assert!(try_run(&p, json!([{ "type": "clip.speed", "clipId": pic, "speed": 0 }])).is_err());
}

#[test]
fn reversed_clips_can_be_cut_and_trimmed() {
    let (p, pic, ..) = cut_project();
    let q = run(&p, json!([{ "type": "clip.speed", "clipId": pic, "reverse": true }]));
    let shown = |p: &Project, n: i64| FPS.frame_at(p.active().tracks[0].clip_at(f(n)).unwrap().source_at(f(n)));
    assert_eq!([0, 1, 239].map(|n| shown(&q, n)), [239, 238, 0]);
    let cut = run(&q, json!([{ "type": "clip.split", "clipId": pic, "at": "100f" }, { "type": "clip.trim", "clipId": pic, "start": "10f" }, { "type": "clip.trim", "clipId": pic, "end": "90f" }]));
    assert!((10..90).chain(100..240).all(|n| shown(&cut, n) == 239 - n));
    let wider = run(&cut, json!([{ "type": "clip.trim", "clipId": pic, "end": "100f" }, { "type": "clip.trim", "clipId": pic, "start": "0f" }]));
    assert!((0..240).all(|n| shown(&wider, n) == 239 - n));
}

#[test]
fn a_freeze_holds_one_frame_and_pushes_the_rest() {
    let (p, pic, ..) = cut_project();
    let (q, o) = try_run(&p, json!([{ "type": "clip.freeze", "clipId": pic, "at": "100f", "duration": "48f" }])).unwrap();
    let still = q.clip(&o.created[0].ids[0]).unwrap();
    assert_eq!((still.start, still.duration, still.speed), (f(100), f(48), 0.0));
    assert!([100, 120, 147].iter().all(|n| still.source_at(f(*n)) == f(100)));
    let after = q.active().tracks[0].clip_at(f(148)).unwrap();
    assert_eq!((after.source_at(f(148)), q.active().duration()), (f(100), f(528)));
    assert_eq!(q.active().tracks[2].clip_at(f(148)).unwrap().source_at(f(148)), f(100), "sound waits too");
}

#[test]
fn keys_follow_the_picture_through_cuts_and_speed() {
    let (p, pic, sound, _) = cut_project();
    let q = run(&p, json!([{ "type": "clip.keys", "clipId": pic, "property": "scale", "keys": [
        { "at": "24f", "value": 1, "ease": "linear" }, { "at": "-24f", "value": 3 }] }]));
    let scale = |p: &Project, n: i64| p.active().tracks[0].clip_at(f(n)).unwrap().state_at(f(n)).transform.scale;
    assert_eq!([0, 24, 120, 216, 239].map(|n| scale(&q, n)), [1.0, 1.0, 2.0, 3.0, 3.0]);
    let cut = run(&q, json!([{ "type": "clip.split", "clipId": pic, "at": "77f" }, { "type": "clip.trim", "clipId": pic, "start": "30f" }]));
    assert!((30..240).all(|n| (scale(&cut, n) - scale(&q, n)).abs() < 1e-9));
    let moved = run(&cut, json!([{ "type": "clip.trim", "clipId": pic, "start": "0f" }]));
    assert!((0..240).all(|n| (scale(&moved, n) - scale(&q, n)).abs() < 1e-9), "keys outside the clip were kept");
    let fast = run(&q, json!([{ "type": "clip.speed", "clipId": pic, "speed": 2 }]));
    assert!((0..120).all(|n| (scale(&fast, n) - scale(&q, n * 2)).abs() < 1e-9));
    // One property has one owner.
    let set = |ops| try_run(&q, ops).map(|_| ()).unwrap_err().code;
    assert_eq!(set(json!([{ "type": "clip.set", "clipIds": [pic], "transform": { "scale": 2 } }])), "animated");
    assert_eq!(set(json!([{ "type": "clip.keys", "clipId": pic, "property": "gainDb", "keys": [{ "at": "0f", "value": 0 }] }])), "invalid_argument");
    assert_eq!(set(json!([{ "type": "clip.keys", "clipId": sound, "property": "x", "keys": [{ "at": "0f", "value": 0 }] }])), "invalid_argument");
    assert_eq!(set(json!([{ "type": "clip.keys", "clipId": pic, "property": "opacity", "keys": [{ "at": "0f", "value": 2 }] }])), "invalid_argument");
    let clear = run(&q, json!([{ "type": "clip.keys", "clipId": pic, "property": "scale" }, { "type": "clip.set", "clipIds": [pic], "transform": { "scale": 2 } }]));
    assert_eq!(scale(&clear, 100), 2.0);
}

#[test]
fn ready_made_movements_never_show_the_edge_of_a_full_picture() {
    let (p, pic, _, second) = cut_project();
    let all = ["zoomIn", "zoomOut", "pan", "kenBurns", "focus", "shake", "pulse"];
    for preset in all {
        for direction in ["left", "up"] {
            let q = run(&p, json!([{ "type": "clip.animate", "clipIds": [pic], "preset": preset, "direction": direction, "region": { "x": 0.7, "y": 0.0, "w": 0.3, "h": 0.3 }, "hold": "24f" }]));
            let c = q.clip(&pic).unwrap();
            assert!(!c.motion.is_empty());
            for n in 0..240 {
                let s = c.state_at(f(n));
                let at = tf_core::geometry::place(1920.0, 1080.0, 1920.0, 1080.0, &s.crop, &s.transform);
                for (x, y) in [(1.0, 1.0), (1919.0, 1.0), (1.0, 1079.0), (1919.0, 1079.0)] {
                    let (u, v) = at.to_local(x, y);
                    let slip = 0.001;
                    assert!(u > -slip && u < 1.0 + slip && v > -slip && v < 1.0 + slip, "{preset} {direction} {n} {u} {v}");
                }
            }
        }
    }
    let q = run(&p, json!([{ "type": "clip.animate", "clipIds": [pic, second], "preset": "slideIn", "direction": "up" }, { "type": "clip.animate", "clipIds": [pic], "preset": "popOut" }]));
    let c = q.clip(&pic).unwrap();
    let y = |n: i64| c.state_at(f(n)).transform.y;
    assert!(y(0) >= 1.0 && y(12) == 0.0 && y(3) < y(1), "comes from below");
    assert!(c.state_at(f(228)).opacity == 1.0 && c.state_at(f(239)).opacity < 0.5);
    // `focus` really shows the region.
    let q = run(&p, json!([{ "type": "clip.animate", "clipIds": [pic], "preset": "focus", "region": { "x": 0.5, "y": 0.25, "w": 0.25, "h": 0.25 } }]));
    let s = q.clip(&pic).unwrap().state_at(f(100));
    let at = tf_core::geometry::place(1920.0, 1080.0, 1920.0, 1080.0, &s.crop, &s.transform);
    let (a, b) = (at.to_local(0.0, 0.0), at.to_local(1920.0, 1080.0));
    assert!([(a.0, 0.5), (a.1, 0.25), (b.0, 0.75), (b.1, 0.5)].iter().all(|(x, y)| (x - y).abs() < 1e-9), "{a:?} {b:?}");
}

#[test]
fn cameras_and_solids_find_a_track_and_looks_can_be_copied() {
    let (p, pic, _, second) = cut_project();
    let (q, o) = try_run(&p, json!([
        { "type": "solid.add", "start": "0f", "duration": "48f", "solid": { "color": "#D92D20", "to": "#331A17", "angle": 90 } },
        { "type": "camera.add", "start": "0f", "duration": "480f", "as": "cam" },
        { "type": "clip.animate", "clipIds": ["$cam"], "preset": "focus", "region": { "x": 0, "y": 0, "w": 0.5, "h": 0.5 } },
        { "type": "clip.set", "clipIds": [pic], "look": { "contrast": 0.2, "grain": 0.1 }, "mask": { "shape": "ellipse" }, "blend": "screen", "motionBlur": 0.5 },
        { "type": "clip.paste", "from": pic, "clipIds": [second], "what": ["look", "blend"] },
        { "type": "clip.transition", "clipId": second, "kind": "whip", "duration": "24f", "direction": "right" },
    ])).unwrap();
    let names: Vec<_> = q.active().tracks.iter().filter(|t| t.kind == TrackKind::Video).map(|t| (t.name.clone(), t.clips.len())).collect();
    assert_eq!(names, [("V1".into(), 2), ("V2".into(), 1), ("V3".into(), 1)], "the camera got a track of its own on top");
    assert_eq!(q.clip(&o.created[1].ids[0]).unwrap().content, Content::Adjust);
    let b = q.clip(&second).unwrap();
    assert_eq!((b.look.contrast, b.blend, b.mask.shape), (0.2, Blend::Screen, Shape::None));
    let nodes = tf_core::eval::nodes_at(q.active(), f(240));
    let tf_core::eval::Node::Passage(x) = &nodes[0] else { panic!("{nodes:?}") };
    assert_eq!((x.transition.kind, x.progress, x.from.clip.id.as_str()), (TransitionKind::Whip, 0.5, pic.as_str()));
    for bad in [json!({ "look": { "contrast": 3 } }), json!({ "look": { "sparkle": 1 } }), json!({ "mask": { "shape": "star" } }), json!({ "key": { "color": "green" } })] {
        let mut op = json!({ "type": "clip.set", "clipIds": [pic] });
        op.as_object_mut().unwrap().extend(bad.as_object().unwrap().clone());
        assert!(try_run(&p, json!([op])).is_err(), "{bad}");
    }
    let back: Project = serde_json::from_str(&serde_json::to_string(&q).unwrap()).unwrap();
    assert_eq!(back, q);
}

#[test]
fn a_finished_film_takes_the_place_of_the_rough_one() {
    let mut p = project();
    p.assets.extend([asset("rough", 4.0, true, false), asset("done", 4.0, true, true), asset("short", 1.0, true, false), asset("song", 9.0, false, true)]);
    let (p, o) = try_run(&p, json!([{ "type": "clip.insert", "assetId": "rough", "start": "0f" }, { "type": "clip.insert", "assetId": "rough", "start": "120f" }])).unwrap();
    let ids: Vec<String> = o.created.iter().flat_map(|c| c.ids.clone()).collect();
    let (first, second) = (ids[0].clone(), ids[1].clone());
    let p = run(&p, json!([{ "type": "clip.set", "clipIds": [first], "transform": { "scale": 1.5 }, "fadeIn": "10f" }]));

    let q = run(&p, json!([{ "type": "clip.swap", "clipId": first, "assetId": "done" }]));
    let (old, new) = (p.active().clip(&first).unwrap(), q.active().clip(&first).unwrap());
    assert_eq!(new.asset_id(), Some("done"));
    assert_eq!((new.start, new.duration, &new.transform, &new.motion), (old.start, old.duration, &old.transform, &old.motion));
    assert_eq!(q.active().clip(&second).unwrap().asset_id(), Some("rough"));

    // A shorter film keeps its place and says so, a whole one moves the rest along.
    let (q, o) = try_run(&p, json!([{ "type": "clip.swap", "clipId": first, "assetId": "short" }])).unwrap();
    assert_eq!((q.active().clip(&first).unwrap().duration, q.active().clip(&second).unwrap().start), (f(24), f(120)));
    assert!(o.warnings[0].contains("shortened to 24f"), "{:?}", o.warnings);
    let q = run(&p, json!([{ "type": "clip.swap", "clipId": first, "assetId": "short", "whole": true }]));
    assert_eq!((q.active().clip(&first).unwrap().duration, q.active().clip(&second).unwrap().start), (f(24), f(48)));
    let q = run(&p, json!([{ "type": "clip.swap", "clipId": first, "assetId": "short", "sourceIn": "20f" }]));
    assert_eq!((q.active().clip(&first).unwrap().source_in, q.active().clip(&first).unwrap().duration), (f(20), f(4)));

    assert_eq!(try_run(&p, json!([{ "type": "clip.swap", "clipId": first, "assetId": "song" }])).unwrap_err().code, "invalid_argument");
    assert_eq!(try_run(&p, json!([{ "type": "clip.swap", "clipId": first, "assetId": "none" }])).unwrap_err().code, "not_found");
}

#[test]
fn swapping_takes_the_linked_sound_along() {
    let mut p = project();
    p.assets.extend([asset("camera", 4.0, true, true), asset("graded", 4.0, true, true), asset("mute", 4.0, true, false)]);
    let (p, o) = try_run(&p, json!([{ "type": "clip.insert", "assetId": "camera", "start": "0f" }])).unwrap();
    let (picture, sound) = (o.created[0].ids[0].clone(), o.created[0].ids[1].clone());
    let used = |p: &Project| [&picture, &sound].map(|id| p.active().clip(id).unwrap().asset_id().unwrap().to_string());
    assert_eq!(used(&run(&p, json!([{ "type": "clip.swap", "clipId": picture, "assetId": "graded" }]))), ["graded", "graded"]);
    // Without sound of its own the old one plays on.
    assert_eq!(used(&run(&p, json!([{ "type": "clip.swap", "clipId": picture, "assetId": "mute" }]))), ["mute", "camera"]);
}

#[test]
fn the_short_list_names_every_choice() {
    let of = |op: &str| ops::signatures().into_iter().find(|s| s.0 == op).unwrap().1;
    for (op, field, names) in [
        ("clip.transition", "kind?:", "dissolve dip wipe slide push iris zoom whip spin blur flash glitch pixelate"),
        ("clip.animate", "preset:", "zoomIn zoomOut pan focus kenBurns orbit shake pulse slideIn slideOut popIn popOut spinIn blurIn blurOut typewriter"),
        ("clip.keys", "property:", "x y scale rotation tiltX tiltY opacity cropLeft cropTop cropRight cropBottom maskX maskY maskW maskH exposure contrast highlights shadows temperature tint saturation hue blur sharpen glow vignette grain aberration pixelate radius shadow reveal gainDb pan"),
    ] {
        let line = of(op);
        let listed = line.split(field).nth(1).unwrap().split([',', ')']).next().unwrap();
        let sorted = |s: &str, by: char| { let mut v: Vec<String> = s.split(by).map(String::from).collect(); v.sort(); v };
        assert_eq!(sorted(listed, '|'), sorted(names, ' '), "{op}");
    }
    assert!(of("clip.keys").contains("keys?:[KeyArg]"));
    assert!(ops::shapes()["Ease"].contains("inOut") && ops::shapes()["Ease"].contains("[x1, y1, x2, y2]"));
}
