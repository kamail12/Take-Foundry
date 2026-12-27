// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Import of the real first-generation project that ships with the repository.
mod common;
use common::*;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use tf_core::*;
use tf_engine::{Caller, Host, dispatch};

fn template() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../demo/template")
}

fn listing(dir: &Path) -> Vec<(String, u64, std::time::SystemTime)> {
    let mut out: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().map(|e| (e.file_name().to_string_lossy().into(), e.metadata().unwrap().len(), e.metadata().unwrap().modified().unwrap())).collect();
    out.sort();
    out
}

#[test]
fn the_real_template_arrives_complete() {
    shared();
    let (h, dir) = (Host::new(false).unwrap(), tempfile::tempdir().unwrap());
    let before = (std::fs::read(template().join("project.json")).unwrap(), listing(&template().join("media")));
    let user = |name: &str, args: Value| dispatch(&h, Caller::User, name, args).unwrap_or_else(|e| panic!("{name}: {e}")).value;
    let r = user("legacy_import", json!({ "source": template(), "path": dir.path().join("film") }));
    assert_eq!((&r["shots"], &r["takes"], &r["notes"], &r["missing"]), (&json!(5), &json!(14), &json!(4), &json!([])));
    assert!(before == (std::fs::read(template().join("project.json")).unwrap(), listing(&template().join("media"))), "the old project is only read");

    let old: Value = serde_json::from_slice(&before.0).unwrap();
    let s = h.session().unwrap();
    let p = s.project();
    let fps = Rate::new(24, 1);
    let seq = p.active();
    assert_eq!((p.title.as_str(), seq.rate, seq.width, seq.height), ("Między bojami", fps, 960, 540));
    assert_eq!(seq.duration(), fps.frame_start(696));
    // Every shot, take, reason and setting is there.
    for shot in old["project"]["shots"].as_array().unwrap() {
        let mine = p.shots.iter().find(|x| x.id == shot["id"]).unwrap();
        assert_eq!((mine.title.as_str(), mine.plan.as_str(), mine.scene_id.as_str()), (shot["title"].as_str().unwrap(), shot["plan"].as_str().unwrap(), shot["sceneId"].as_str().unwrap()));
        let versions = shot["versions"].as_array().unwrap();
        assert_eq!(mine.takes.len(), versions.len());
        for (take, v) in mine.takes.iter().zip(versions) {
            assert_eq!((json!(take.number), json!(take.reason)), (v["number"].clone(), v["reason"].clone()));
            for key in ["roll", "wave", "zoom", "camera", "escort", "convoy", "duration"] {
                assert_eq!(take.settings.get(key), v.get(key), "{} take {} {key}", mine.id, take.number);
            }
            let picture = p.asset(take.picture_asset.as_ref().unwrap()).unwrap();
            assert!(picture.path.ends_with(v["clip"]["video"].as_str().unwrap()));
            let seconds = v["duration"].as_f64().or(shot["duration"].as_f64()).unwrap();
            assert_eq!(take.duration, tf_core::time::from_seconds(seconds));
            assert!((picture.duration - take.duration).abs() <= fps.frame_ticks(), "the file has the planned length");
        }
    }
    // The cut shows the newest takes back to back, with the stems of the matching draft.
    let v1 = &seq.tracks[0].clips;
    let starts: Vec<i64> = v1.iter().map(|c| fps.frame_at(c.start)).collect();
    assert_eq!(starts, [0, 72, 312, 384, 504]);
    let names: Vec<&str> = seq.tracks.iter().filter(|t| t.kind == TrackKind::Audio).map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["Music", "Effects", "Red", "Blue"]);
    assert!((seq.tracks[2].gain_db - 20.0 * 0.3f64.log10()).abs() < 0.01);
    // Notes keep identity and frame. Those about older takes say that the material was replaced.
    for old in old["project"]["notes"].as_array().unwrap() {
        let n = p.annotations.iter().find(|n| n.origin.as_ref().unwrap().id == old["id"]).unwrap();
        let o = n.origin.as_ref().unwrap();
        assert_eq!((json!(n.text), json!(o.shot_id), json!(o.take), json!(o.local_frame), json!(o.film_frame)), (old["text"].clone(), old["shotId"].clone(), old["version"].clone(), old["localFrame"].clone(), old["frame"].clone()));
        let piece = &n.anchor.pieces[0];
        assert_eq!(piece.source_start, fps.frame_start(o.local_frame));
        let from = p.asset(piece.asset_id.as_ref().unwrap()).unwrap().origin.as_ref().unwrap();
        assert_eq!((from.shot_id.as_deref(), from.take), (Some(o.shot_id.as_str()), Some(o.take)));
        assert_eq!(n.placement.link, LinkState::SourceReplaced);
    }
    let record = &p.imports[0];
    assert_eq!(std::fs::read(s.dir().join(&record.archived)).unwrap(), before.0);

    // Importing again finds nothing new, a new take and note in the old project arrive alone.
    let studio = tempfile::tempdir().unwrap();
    std::fs::create_dir(studio.path().join("media")).unwrap();
    for (name, ..) in before.1.iter().filter(|f| f.0.contains('.') && f.1 > 0 && template().join("media").join(&f.0).is_file()) {
        std::fs::copy(template().join("media").join(name), studio.path().join("media").join(name)).unwrap();
    }
    let mut newer = old.clone();
    let mut take = newer["project"]["shots"][0]["versions"][1].clone();
    take["number"] = json!(3);
    take["clip"]["video"] = json!("approach-v3.mp4");
    take["clip"]["audio"] = json!("approach-v3.wav");
    take["clip"].as_object_mut().unwrap().remove("tracks");
    newer["project"]["shots"][0]["versions"].as_array_mut().unwrap().push(take);
    newer["project"]["notes"].as_array_mut().unwrap().push(json!({ "id": "fresh", "sceneId": "crossing", "shotId": "approach", "version": 2, "localFrame": 10, "frame": 10, "seconds": 0.41, "localSeconds": 0.41, "text": "Nowa uwaga" }));
    for ext in ["mp4", "wav"] {
        std::fs::copy(template().join(format!("media/approach-v1.{ext}")), studio.path().join(format!("media/approach-v3.{ext}"))).unwrap();
    }
    std::fs::write(studio.path().join("project.json"), newer.to_string()).unwrap();
    let (_, same) = tf_engine::legacy::refresh(&s, &template()).unwrap();
    assert_eq!((same.takes, same.notes), (0, 0));
    let (_, fresh) = tf_engine::legacy::refresh(&s, studio.path()).unwrap();
    assert_eq!((fresh.takes, fresh.notes), (1, 1));
    let q = s.project();
    assert_eq!(q.sequences[0].tracks, p.sequences[0].tracks, "the timeline is left alone");
    assert_eq!(q.annotations.last().unwrap().placement.link, LinkState::Attached);
    // Switching to the new take keeps the older note honest.
    let clip = q.active().tracks[0].clips[0].id.clone();
    user("edit_batch", json!({ "expectedRevision": q.revision, "ops": [{ "type": "clip.take", "clipId": clip, "take": 3 }] }));
    assert_eq!(s.project().annotations.last().unwrap().placement.link, LinkState::SourceReplaced);

    // Approval stays with people, and the finished film needs every shot approved.
    let e = dispatch(&h, Caller::User, "sequence_assemble", json!({ "name": "Final", "approved": true })).unwrap_err();
    assert_eq!(e.code, "not_approved");
    for shot in ["approach", "wave", "exit", "pier", "farewell"] {
        user("shot_approve", json!({ "shotId": shot, "take": 1 }));
    }
    user("sequence_assemble", json!({ "name": "Final", "approved": true }));
    assert_eq!(s.project().active().duration(), fps.frame_start((3 + 4 + 3 + 5 + 8) * 24));
}

#[test]
fn the_imported_cut_looks_and_sounds_like_the_old_draft() {
    shared();
    let (h, dir) = (Host::new(false).unwrap(), tempfile::tempdir().unwrap());
    let user = |name: &str, args: Value| dispatch(&h, Caller::User, name, args).unwrap_or_else(|e| panic!("{name}: {e}")).value;
    user("legacy_import", json!({ "source": template(), "path": dir.path().join("film") }));
    let job = user("export_start", json!({ "name": "same" }));
    // A busy computer may need more than one long wait.
    let r = (0..5).map(|_| user("export_status", json!({ "id": job["id"], "wait": 30 }))).find(|r| r["state"] != "running").expect("the export ends");
    assert_eq!((&r["state"], &r["report"]["frames"]), (&json!("done"), &json!(696)), "{r}");
    // Both files side by side, frame by frame, through the same reader.
    let session = h.session().unwrap();
    let film = |path: &str| {
        let f = tf_media::probe::probe(Path::new(path)).unwrap();
        let mut p = Project::new("p".into(), "Compare", 480, 270, Rate::new(24, 1));
        p.assets.push(Asset { id: "a".into(), kind: f.kind, name: "a".into(), path: path.into(), fingerprint: f.fingerprint, duration: f.duration, video: f.video, audio: f.audio, origin: None });
        let step = json!([{ "type": "clip.insert", "assetId": "a", "start": "0f" }]);
        ops::apply(&p, &serde_json::from_value::<Vec<ops::Step>>(step).unwrap(), &ops::Stamp { author: Author::User, at: String::new() }).unwrap().0
    };
    let (new, old) = (film(r["report"]["file"].as_str().unwrap()), film(template().join("media/draft-j15.mp4").to_str().unwrap()));
    let mut show = tf_media::Renderer::new(session.lib.clone(), 64, 0).unwrap();
    for n in (0..696).step_by(29) {
        let mut at = |p: &Project| {
            show.forget("a");
            session.lib.set_base("/".into());
            show.frame(p, p.active(), p.active().rate.frame_start(n), 480, 270, tf_media::render::Options { strict: true }).unwrap()
        };
        let (a, b) = (at(&new), at(&old));
        let mse = a.data.iter().zip(&b.data[..]).map(|(x, y)| (*x as f64 - *y as f64).powi(2)).sum::<f64>() / a.data.len() as f64;
        let psnr = 10.0 * (255.0f64.powi(2) / mse.max(1e-9)).log10();
        assert!(psnr > 32.0, "frame {n} differs, {psnr:.1} dB");
    }
}

#[test]
fn broken_or_hostile_documents_are_refused() {
    shared();
    let (h, dir) = (Host::new(false).unwrap(), tempfile::tempdir().unwrap());
    let mut doc: Value = serde_json::from_slice(&std::fs::read(template().join("project.json")).unwrap()).unwrap();
    doc["project"]["shots"][0]["versions"][0]["clip"]["video"] = json!("../../../etc/passwd");
    let studio = dir.path().join("old");
    std::fs::create_dir_all(&studio).unwrap();
    let run = |text: String| {
        std::fs::write(studio.join("project.json"), text).unwrap();
        dispatch(&h, Caller::User, "legacy_import", json!({ "source": studio, "path": dir.path().join("new") })).unwrap_err().code
    };
    assert_eq!(run(doc.to_string()), "bad_legacy_project");
    assert_eq!(run("{\"project\":{}}".into()), "bad_legacy_project");
    assert_eq!(run("nonsense".into()), "bad_legacy_project");
    assert!(h.current().is_none() && !dir.path().join("new/project.json").exists());
}
