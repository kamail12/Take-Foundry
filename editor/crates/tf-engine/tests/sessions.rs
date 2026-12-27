// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

mod common;
use common::*;
use serde_json::json;
use tf_core::*;
use tf_engine::{Caller, Host};

const AGENT: Caller = Caller::Agent;

#[test]
fn work_survives_a_crash_and_saves_are_backed_up() {
    let d = Desk::with_cut();
    let dir = d.project();
    let saved = d.user("project_save", json!({}))["saved"].as_u64().unwrap();
    d.user("clip_split", json!({ "clipId": "c8", "at": "60f", "expectedRevision": d.revision() }));
    d.session().flush().unwrap();
    let (on_disk, auto) = (std::fs::read(dir.join("project.json")).unwrap(), dir.join("autosave.json"));
    assert!(auto.is_file());
    // A crash: nobody closes anything. The copy stands in for the disk at that moment.
    let after = d.dir.path().join("after");
    std::fs::create_dir(&after).unwrap();
    std::fs::write(after.join("project.json"), &on_disk).unwrap();
    std::fs::copy(&auto, after.join("autosave.json")).unwrap();
    let h = Host::new(false).unwrap();
    h.open(&after).unwrap();
    let s = h.session().unwrap();
    assert!(s.recovered && s.state().saved == saved && s.project().revision == saved + 1);
    assert_eq!(s.project().active().tracks[0].clips.len(), 3);
    s.save().unwrap();
    assert!(!after.join("autosave.json").exists() && after.join(format!("backups/project-{saved:08}.json")).is_file());
    h.close().unwrap();
    // A torn document falls back to the autosave.
    std::fs::write(after.join("project.json"), &on_disk[..on_disk.len() / 2]).unwrap();
    std::fs::copy(&auto, after.join("autosave.json")).unwrap();
    h.open(&after).unwrap();
    assert!(h.session().unwrap().recovered);
    // Closing saves, so next time there is nothing to restore.
    h.close().unwrap();
    assert!(!after.join("autosave.json").exists());
    h.open(&after).unwrap();
    let s = h.session().unwrap();
    assert!(!s.recovered && s.state().saved == saved + 1 && s.project().revision == saved + 1);
    h.close().unwrap();
    // Both damaged: a clear refusal and nothing is overwritten.
    std::fs::write(after.join("project.json"), &on_disk[..on_disk.len() / 2]).unwrap();
    std::fs::write(after.join("autosave.json"), "{}").unwrap();
    assert_eq!(h.open(&after).unwrap_err().code, "bad_project");
}

#[test]
fn a_document_from_the_future_is_refused_untouched() {
    let d = Desk::new();
    let file = d.project().join("project.json");
    d.user("host_close", json!({}));
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    v["schemaVersion"] = json!(2);
    std::fs::write(&file, v.to_string()).unwrap();
    assert_eq!(d.refused(Caller::User, "host_open", json!({ "path": d.project() })).code, "newer_version");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), v.to_string());
}

#[test]
fn a_stale_edit_is_a_typed_conflict_that_tells_what_happened() {
    let d = Desk::with_cut();
    let seen = d.revision();
    d.user("clip_split", json!({ "clipId": "c8", "at": "30f", "expectedRevision": seen }));
    let e = d.refused(AGENT, "clip_trim", json!({ "clipId": "c8", "end": "100f", "expectedRevision": seen }));
    assert_eq!(e.code, "conflict");
    let details = e.details.unwrap();
    assert_eq!((&details["expected"], &details["current"]), (&json!(seen), &json!(seen + 1)));
    assert!(details["since"][0].as_str().unwrap().contains("user: Split"), "{details}");
    assert_eq!(d.revision(), seen + 1, "nothing changed");
}

#[test]
fn undo_makes_new_revisions_and_agents_leave_user_edits_alone() {
    let d = Desk::with_cut();
    let before = d.session().project();
    d.user("clip_split", json!({ "clipId": "c8", "at": "30f", "expectedRevision": d.revision() }));
    assert_eq!(d.refused(AGENT, "undo", json!({ "expectedRevision": d.revision() })).code, "not_yours");
    let split = d.session().project();
    d.user("undo", json!({ "expectedRevision": d.revision() }));
    let p = d.session().project();
    assert_eq!(p.revision, split.revision + 1);
    assert_eq!(p.sequences, before.sequences);
    assert_eq!(p.next_id, split.next_id, "ids are never handed out twice");
    d.user("redo", json!({ "expectedRevision": d.revision() }));
    assert_eq!(d.session().project().sequences, split.sequences);
    d.agent("clip_split", json!({ "clipId": "c8", "at": "10f", "expectedRevision": d.revision() }));
    d.agent("undo", json!({ "expectedRevision": d.revision() }));
    d.agent("redo", json!({ "expectedRevision": d.revision() }));
    d.user("undo", json!({ "expectedRevision": d.revision() }));
    assert_eq!(d.refused(AGENT, "redo", json!({ "expectedRevision": d.revision() })).code, "not_yours");
    assert_eq!(d.refused(Caller::User, "redo", json!({ "expectedRevision": 1 })).code, "conflict");
}

#[test]
fn proposals_change_nothing_until_accepted() {
    let d = Desk::with_cut();
    let base = d.revision();
    let ops = json!([
        { "type": "clip.split", "clipId": "c8", "at": "60f", "as": "cut" },
        { "type": "clip.delete", "clipIds": ["$cut"], "ripple": "all" },
        { "type": "caption.add", "start": "10f", "end": "50f", "text": "Start" },
    ]);
    let p = d.agent("edit_preview", json!({ "ops": ops, "expectedRevision": base, "label": "Tighten" }));
    assert_eq!((p["proposalId"].as_str(), d.revision()), (Some("p1"), base));
    assert_eq!(p["diff"]["duration"], json!(["240f", "180f"]));
    let (now, later) = (d.agent("preview_frame", json!({ "at": "100f" })), d.agent("preview_frame", json!({ "at": "100f", "proposalId": "p1" })));
    assert_ne!(now["layers"], later["layers"]);
    let done = d.agent("edit_commit", json!({ "proposalId": "p1" }));
    assert_eq!(done["revision"], json!(base + 1));
    assert_eq!(d.session().project().active().duration(), Rate::new(30, 1).frame_start(180));
    // One undo takes the whole transaction back.
    d.user("undo", json!({ "expectedRevision": d.revision() }));
    assert_eq!(d.session().project().active().duration(), Rate::new(30, 1).frame_start(240));
    let stale = d.agent("edit_preview", json!({ "ops": ops, "expectedRevision": d.revision() }));
    d.user("clip_split", json!({ "clipId": "c8", "at": "5f", "expectedRevision": d.revision() }));
    assert_eq!(d.refused(AGENT, "edit_commit", json!({ "proposalId": stale["proposalId"] })).code, "conflict");
    d.agent("edit_reject", json!({ "proposalId": stale["proposalId"] }));
    assert_eq!(d.refused(AGENT, "edit_commit", json!({ "proposalId": stale["proposalId"] })).code, "not_found");
}

#[test]
fn with_review_on_agent_edits_wait_for_the_person() {
    let d = Desk::with_cut();
    d.user("access_set", json!({ "review": true }));
    let base = d.revision();
    let r = d.agent("clip_trim", json!({ "clipId": "c8", "end": "90f", "expectedRevision": base }));
    assert_eq!((r["status"].as_str(), d.revision()), (Some("awaiting_approval"), base));
    assert_eq!(d.refused(AGENT, "edit_commit", json!({ "proposalId": r["proposalId"] })).code, "approval_required");
    // Notes are conversation, not edits.
    d.agent("annotation_add", json!({ "text": "Is this too long?", "at": "20f" }));
    let r = d.agent("clip_trim", json!({ "clipId": "c8", "end": "90f", "expectedRevision": d.revision() }));
    d.user("edit_commit", json!({ "proposalId": r["proposalId"] }));
    assert_eq!(d.session().project().clip("c8").unwrap().duration, Rate::new(30, 1).frame_start(90));
    // The setting belongs to this computer and survives reopening.
    d.user("host_close", json!({}));
    d.user("host_open", json!({ "path": d.project() }));
    assert!(d.session().state().review);
}

#[test]
fn agents_stay_inside_their_limits() {
    let d = Desk::with_cut();
    let secret = d.dir.path().join("elsewhere");
    std::fs::create_dir(&secret).unwrap();
    std::fs::copy(&footage().1, secret.join("private.wav")).unwrap();
    std::fs::write(secret.join("words.srt"), "1\n00:00:00,000 --> 00:00:01,000\nhidden\n").unwrap();
    let import = |p: &str| json!({ "paths": [p] });
    assert_eq!(d.refused(AGENT, "media_import", import(secret.to_str().unwrap())).code, "not_allowed");
    assert_eq!(d.refused(AGENT, "media_import", import("../elsewhere/private.wav")).code, "not_allowed");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&secret, d.project().join("innocent")).unwrap();
        assert_eq!(d.refused(AGENT, "media_import", import("innocent/private.wav")).code, "not_allowed");
        assert_eq!(d.refused(AGENT, "caption_import", json!({ "path": "innocent/words.srt", "expectedRevision": d.revision() })).code, "not_allowed");
    }
    for (name, args) in [
        ("shot_approve", json!({ "shotId": "x", "take": 1 })),
        ("access_set", json!({ "allow": "/" })),
        ("storage_set", json!({ "path": "/tmp" })),
        ("host_open", json!({ "path": "/" })),
        ("media_relink", json!({ "assetId": "a6", "path": secret })),
        ("media_find_missing", json!({ "path": secret })),
        ("export_start", json!({ "path": "/tmp/x.mp4" })),
        ("export_start", json!({ "overwrite": true })),
        ("caption_export", json!({ "format": "srt", "path": "/tmp/x.srt" })),
    ] {
        assert_eq!(d.refused(AGENT, name, args).code, "not_allowed", "{name}");
    }
    d.user("access_set", json!({ "allow": secret }));
    let got = d.agent("media_import", import(secret.join("private.wav").to_str().unwrap()));
    assert_eq!(got["assets"].as_array().unwrap().len(), 1);
    // Words written by a person are answered, not rewritten.
    d.user("annotation_add", json!({ "text": "Louder", "at": "10f" }));
    let id = d.agent("annotation_list", json!({}))["annotations"][0]["id"].clone();
    let e = d.refused(AGENT, "edit_batch", json!({ "expectedRevision": d.revision(), "ops": [{ "type": "annotation.delete", "id": id }] }));
    assert_eq!(e.code, "not_yours");
}

#[test]
fn a_note_tells_an_agent_exactly_what_to_change_and_gets_resolved() {
    let d = Desk::with_cut();
    d.user("annotation_add", json!({ "text": "Usuń ten fragment", "start": "150f", "end": "180f", "region": { "x": 0.25, "y": 0.25, "w": 0.5, "h": 0.5 } }));
    d.user("annotation_add", json!({ "text": "Tu zostaw", "at": "200f" }));
    let made = d.revision();
    let list = d.agent("annotation_list", json!({}));
    let n = &list["annotations"][0];
    assert_eq!((n["status"].as_str(), n["link"].as_str(), n["kind"].as_str()), (Some("open"), Some("attached"), Some("range")));
    assert_eq!((&n["now"]["at"], &n["now"]["end"], &n["now"]["clipId"]), (&json!("150f"), &json!("180f"), &json!("c11")));
    assert_eq!((&n["now"]["assetId"], &n["now"]["sourceTime"], &n["now"]["sourceEnd"], &n["now"]["sourceFrame"]), (&json!("a6"), &json!("5s"), &json!("6s"), &json!("150f")));
    assert_eq!(n["marked"]["revision"], json!(made - 2), "the version the author was looking at");
    let id = n["id"].as_str().unwrap();
    let picture = tf_engine::dispatch(&d.host, AGENT, "annotation_get", json!({ "id": id, "frame": true })).unwrap();
    assert!(picture.image.unwrap().starts_with(&[0xFF, 0xD8, 0xFF]));
    // The change and its answer are one step.
    let r = d.agent("edit_batch", json!({ "expectedRevision": made, "label": "Cut as asked", "ops": [
        { "type": "range.delete", "start": "150f", "end": "180f" },
        { "type": "annotation.resolve", "id": id, "note": "Fragment removed" },
    ] }));
    assert_eq!(r["diff"]["duration"], json!(["240f", "210f"]));
    let all = d.agent("annotation_list", json!({ "status": "all" }));
    let find = |t: &str| all["annotations"].as_array().unwrap().iter().find(|n| n["text"] == t).unwrap().clone();
    let (gone, kept) = (find("Usuń ten fragment"), find("Tu zostaw"));
    assert_eq!((gone["status"].as_str(), gone["link"].as_str()), (Some("resolved"), Some("detached")));
    assert_eq!((&gone["resolution"]["by"], &gone["resolution"]["note"]), (&json!("agent"), &json!("Fragment removed")));
    assert_eq!((&kept["now"]["at"], &kept["now"]["sourceFrame"], &kept["marked"]["at"]), (&json!("170f"), &json!("200f"), &json!("200f")));
    // And it is still there after saving and opening again.
    d.user("project_save", json!({}));
    d.user("host_close", json!({}));
    d.user("host_open", json!({ "path": d.project() }));
    assert_eq!(d.agent("annotation_list", json!({ "status": "all" }))["annotations"], all["annotations"]);
}

#[test]
fn an_agent_reads_only_the_selected_part() {
    let d = Desk::with_cut();
    let words: Vec<_> = (0..16).map(|i| json!({ "start": i as f64 * 0.5, "end": i as f64 * 0.5 + 0.4, "word": format!("słowo{i}") })).collect();
    std::fs::write(d.project().join("words.json"), json!({ "segments": [{ "words": words }] }).to_string()).unwrap();
    assert_eq!(d.agent("transcript_import", json!({ "assetId": "a6", "path": "words.json", "language": "pl" }))["words"], json!(16));
    let r = Rate::new(30, 1);
    d.user("selection_set", json!({ "playhead": r.frame_start(130), "range": [r.frame_start(120), r.frame_start(180)], "clipIds": ["c11"], "annotationId": null }));
    let s = d.agent("selection_get", json!({}));
    assert_eq!(s["range"], json!({ "start": "120f", "end": "180f", "length": "2s" }));
    assert_eq!(s["clips"], json!(["V1 c11 120f–240f src=4s asset=a6 link=l12"]));
    assert_eq!(s["speech"], json!(["120f–177f słowo8 słowo9 słowo10 słowo11"]));
    let t = d.agent("timeline_range", json!({}));
    assert_eq!((t["range"].clone(), t["total"].clone()), (json!(["120f", "180f"]), json!(2)));
    let hit = d.agent("transcript_search", json!({ "query": "SŁOWO9" }));
    assert!(hit["hits"][0].as_str().unwrap().starts_with("135f–147f c"), "{hit}");
    let quiet = d.agent("media_silences", json!({ "assetId": "a6", "minSeconds": 0.8 }));
    assert_eq!(quiet["total"], json!(4));
    let first = d.agent("timeline_range", json!({ "start": "0f", "end": "240f", "limit": 3 }));
    assert_eq!((first["lines"].as_array().unwrap().len(), &first["nextCursor"], &first["total"]), (3, &json!(3), &json!(4)));
}

#[test]
fn moved_media_is_found_by_content() {
    let d = Desk::with_cut();
    let (inside, moved) = (d.project().join("own.wav"), d.dir.path().join("archive/deep"));
    std::fs::copy(&footage().1, &inside).unwrap();
    let id = d.user("media_import", json!({ "paths": ["own.wav"] }))["assets"][0].as_str().unwrap().to_string();
    assert_eq!(d.session().project().asset(&id).unwrap().path, "own.wav", "paths inside the project are relative");
    std::fs::create_dir_all(&moved).unwrap();
    std::fs::rename(&inside, moved.join("renamed.wav")).unwrap();
    assert_eq!(d.agent("project_summary", json!({}))["offline"], json!([id]));
    assert_eq!(d.agent("media_search", json!({ "kind": "offline" }))["total"], json!(1));
    let other = footage().0.to_str().unwrap();
    assert_eq!(d.refused(Caller::User, "media_relink", json!({ "assetId": id, "path": other })).code, "different_file");
    let found = d.user("media_find_missing", json!({ "path": d.dir.path().join("archive") }));
    assert_eq!(found["found"], json!([id]));
    assert!(d.agent("project_summary", json!({})).get("offline").is_none());
}

#[test]
fn one_process_at_a_time_and_background_work_steps_aside() {
    let d = Desk::with_cut();
    let dir = d.project();
    let other = Host::new(true).unwrap();
    assert_eq!(other.open(&dir).unwrap_err().code, "project_in_use");
    d.user("host_close", json!({}));
    // An agent's background process holds the project. The window asks for it and gets it.
    other.open(&dir).unwrap();
    tf_engine::server::serve(&other, 0, None).unwrap();
    tf_engine::dispatch(&other, AGENT, "clip_split", json!({ "clipId": "c8", "at": "60f", "expectedRevision": other.session().unwrap().project().revision })).unwrap();
    d.user("host_open", json!({ "path": dir }));
    assert!(other.current().is_none());
    assert_eq!(d.session().project().active().tracks[0].clips.len(), 3, "the agent's edit was saved");
    assert!(!d.session().recovered, "background edits are saved properly");
}

#[cfg(unix)]
#[test]
fn work_that_stands_still_does_not_hold_a_process_forever() {
    use std::os::unix::fs::PermissionsExt;
    let d = Desk::with_cut();
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("asleep");
    std::fs::write(&program, "#!/bin/sh\nexec sleep 60\n").unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    tf_engine::scenes::drawn_by(program);
    d.agent("scene_write", json!({ "scene": "asleep", "files": { "scene.js": "export default () => () => {}" } }));
    assert_eq!(d.agent("scene_render", json!({ "scene": "asleep", "wait": 1 }))["state"], json!("running"));
    let began = std::time::Instant::now();
    d.host.finish_work(std::time::Duration::from_secs(1));
    let took = began.elapsed().as_secs_f64();
    assert!((1.0..5.0).contains(&took), "{took}");
    let e = d.user("scene_status", json!({ "wait": 5 }));
    assert!(!e.to_string().contains("\"running\""), "{e}");
}
