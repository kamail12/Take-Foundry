// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Import of first-generation TakeFoundry projects: `.studio/project.json` with its rendered media.
//! The source is only read. Running the import again adds takes and notes made since.

use crate::media::{asset, probe_all};
use crate::session::{Caller, Committed, Session};
use crate::store::{io, now, write_atomic};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tf_core::ops::Outcome;
use tf_core::*;

const SYSTEM: &str = "takefoundry-legacy";
const STEMS: [&str; 5] = ["music", "effects", "red", "blue", "narration"];

#[derive(Deserialize)]
struct Document {
    project: Old,
    #[serde(default)]
    jobs: Vec<OldJob>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Old {
    title: String,
    fps: u32,
    scenes: Vec<Scene>,
    shots: Vec<OldShot>,
    #[serde(default)]
    notes: Vec<OldNote>,
    #[serde(default)]
    mix: BTreeMap<String, Channel>,
    #[serde(default)]
    transition_frames: i64,
}

#[derive(Deserialize, Clone)]
struct Channel {
    volume: f64,
    #[serde(default)]
    muted: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldShot {
    id: String,
    scene_id: String,
    title: String,
    #[serde(default)]
    plan: String,
    duration: f64,
    versions: Vec<Map<String, Value>>,
    approved: Option<u32>,
}

#[derive(Deserialize)]
struct OldClip {
    video: String,
    audio: String,
    #[serde(default)]
    tracks: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldNote {
    id: String,
    shot_id: String,
    version: u32,
    local_frame: i64,
    frame: i64,
    text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldJob {
    id: String,
    kind: String,
    status: String,
    #[serde(default)]
    selection: Vec<OldPick>,
    #[serde(default)]
    files: Vec<String>,
    #[serde(default)]
    mix: BTreeMap<String, Channel>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldPick {
    shot_id: String,
    version: u32,
}

struct Take0 {
    number: u32,
    seconds: f64,
    reason: String,
    settings: Value,
    clip: Option<OldClip>,
}

fn bad(what: impl Into<String>) -> CoreError {
    CoreError::new("bad_legacy_project", what)
}

/// Finds the document in a repository folder, a `.studio` folder or as a file.
pub fn find(path: &Path) -> Result<PathBuf> {
    [path.to_path_buf(), path.join(".studio/project.json"), path.join("project.json")]
        .into_iter()
        .find(|p| p.is_file())
        .ok_or_else(|| CoreError::new("not_found", format!("No first-generation TakeFoundry project in {}", path.display())))
}

struct Loaded {
    doc: Document,
    bytes: Vec<u8>,
    media: PathBuf,
    source: PathBuf,
}

fn load(path: &Path) -> Result<Loaded> {
    let source = find(path)?.canonicalize().map_err(io("Cannot open the project"))?;
    let bytes = std::fs::read(&source).map_err(io("Cannot open the project"))?;
    let doc: Document = serde_json::from_slice(&bytes).map_err(|e| bad(format!("This is not a first-generation TakeFoundry project: {e}")))?;
    if doc.project.shots.is_empty() || !(1..=120).contains(&doc.project.fps) {
        return Err(bad("The project has no shots or an impossible frame rate"));
    }
    let media = source.parent().unwrap().join("media");
    Ok(Loaded { doc, bytes, media, source })
}

fn takes(shot: &OldShot) -> Result<Vec<Take0>> {
    shot.versions
        .iter()
        .map(|v| {
            let mut settings = v.clone();
            let clip = settings.remove("clip").map(serde_json::from_value).transpose().map_err(|e| bad(format!("{}: {e}", shot.id)))?;
            let number = settings.remove("number").and_then(|n| n.as_u64()).ok_or_else(|| bad(format!("{} has a version without a number", shot.id)))?;
            Ok(Take0 {
                number: number as u32,
                seconds: settings.get("duration").and_then(Value::as_f64).unwrap_or(shot.duration),
                reason: settings.get("reason").and_then(Value::as_str).unwrap_or_default().into(),
                settings: Value::Object(settings),
                clip,
            })
        })
        .collect()
}

fn origin(shot: Option<&str>, take: Option<u32>, role: &str, job: Option<&str>) -> AssetOrigin {
    AssetOrigin { system: SYSTEM.into(), shot_id: shot.map(Into::into), take, role: Some(role.into()), job: job.map(Into::into), scene: None }
}

/// Every file worth keeping with a readable name and where it came from.
fn wanted(old: &Loaded) -> Result<Vec<(String, String, AssetOrigin)>> {
    let mut out = vec![];
    for shot in &old.doc.project.shots {
        for t in takes(shot)? {
            let Some(c) = &t.clip else { continue };
            let name = |what: &str| format!("{} · take {}{what}", shot.title, t.number);
            out.push((c.video.clone(), name(""), origin(Some(&shot.id), Some(t.number), "picture", None)));
            out.push((c.audio.clone(), name(" · mix"), origin(Some(&shot.id), Some(t.number), "mix", None)));
            for (role, file) in &c.tracks {
                out.push((file.clone(), name(&format!(" · {role}")), origin(Some(&shot.id), Some(t.number), role, None)));
            }
        }
    }
    for job in old.doc.jobs.iter().filter(|j| j.status == "done" && j.kind != "preview") {
        for f in job.files.iter().filter(|f| f.ends_with(".mp4") || f.ends_with(".wav")) {
            let stem = f.rsplit_once('.').map_or(f.as_str(), |s| s.0);
            let role = STEMS.into_iter().find(|s| stem.ends_with(&format!("-{s}"))).unwrap_or(if f.ends_with(".mp4") { "film" } else { "mix" });
            let label = if job.kind == "export" { "Export" } else { "Draft" };
            out.push((f.clone(), format!("{label} {} · {role}", job.id), origin(None, None, role, Some(&job.id))));
        }
    }
    if let Some((f, ..)) = out.iter().find(|(f, ..)| f.is_empty() || f.contains(['/', '\\']) || f.starts_with('.')) {
        return Err(bad(format!("Refusing the media name {f:?}")));
    }
    Ok(out)
}

struct Plan {
    /// Assets that are new to the project, with final paths, still without ids.
    assets: Vec<Asset>,
    missing: Vec<String>,
}

/// Copies new media next to the project. On APFS the copies share their blocks with the originals.
fn bring(old: &Loaded, dir: &Path, known: &Project) -> Result<Plan> {
    let folder = dir.join("media").join("takefoundry");
    std::fs::create_dir_all(&folder).map_err(io("Cannot create the media folder"))?;
    let (mut files, mut meta, mut missing) = (vec![], vec![], vec![]);
    for (file, name, from) in wanted(old)? {
        if known.assets.iter().any(|a| a.origin.as_ref() == Some(&from)) {
            continue;
        }
        let source = old.media.join(&file);
        if !source.is_file() {
            missing.push(file);
            continue;
        }
        let target = folder.join(&file);
        if !target.exists() {
            std::fs::copy(&source, &target).map_err(io(&format!("Cannot copy {file}")))?;
        }
        files.push(target);
        meta.push((format!("media/takefoundry/{file}"), name, from));
    }
    let mut assets = vec![];
    for (probed, (path, name, from)) in probe_all(&files).into_iter().zip(meta) {
        match probed {
            Ok(p) => assets.push(Asset { origin: Some(from), ..asset(String::new(), name, path, p) }),
            Err(_) => missing.push(path),
        }
    }
    Ok(Plan { assets, missing })
}

fn role_of<'a>(p: &'a Project, shot: &str, take: u32, role: &str) -> Option<&'a Asset> {
    p.assets.iter().find(|a| a.origin.as_ref().is_some_and(|o| o.shot_id.as_deref() == Some(shot) && o.take == Some(take) && o.role.as_deref() == Some(role)))
}

fn clip(p: &mut Project, a: &str, start: Ticks, duration: Ticks) -> Clip {
    Clip::new(p.alloc("c"), Content::Media { asset_id: a.into() }, start, duration, 0)
}

/// Puts one take per shot on the timeline of `seq`, picture and its mixed sound linked.
fn cut(p: &mut Project, seq: &mut Sequence, picks: &[(String, u32)], transition: Ticks, sound: bool) -> Result<()> {
    let mut at = 0;
    for (shot_id, number) in picks {
        let shot = p.shots.iter().find(|s| s.id == *shot_id).ok_or_else(|| CoreError::not_found("Shot", shot_id))?;
        let take = shot.takes.iter().find(|t| t.number == *number).ok_or_else(|| CoreError::not_found("Take", &number.to_string()))?.clone();
        let Some(picture) = take.picture_asset else { continue };
        let long = seq.rate.round(take.duration.min(p.asset(&picture).map_or(take.duration, |a| a.duration + seq.rate.frame_ticks() / 2)));
        let fade = if at > 0 { transition.min(long) } else { 0 };
        let link = p.alloc("l");
        let mut c = clip(p, &picture, at, long);
        (c.crossfade, c.link) = (fade, sound.then(|| link.clone()));
        seq.tracks[0].clips.push(c);
        if let Some(a) = take.audio_asset.filter(|_| sound) {
            let long = long.min(p.asset(&a).map_or(0, |a| a.duration));
            let mut c = clip(p, &a, at, seq.rate.floor(long + seq.rate.frame_ticks() / 100));
            (c.crossfade, c.link) = (fade, Some(link));
            seq.tracks.iter_mut().find(|t| t.kind == TrackKind::Audio).unwrap().clips.push(c);
        }
        at += long;
    }
    Ok(())
}

fn decibels(c: &Channel) -> (f64, bool) {
    if c.volume <= 0.0 { (0.0, true) } else { (((20.0 * c.volume.log10()) * 100.0).round() / 100.0, c.muted) }
}

pub struct Report {
    pub shots: usize,
    pub takes: usize,
    pub notes: usize,
    pub missing: Vec<String>,
}

/// Merges the old document into `p`. The timeline is built only when it is still empty.
fn merge(p: &mut Project, old: &Loaded, plan: Plan, archived: &str) -> Result<Report> {
    let o = &old.doc.project;
    let rate = Rate::new(o.fps, 1);
    let ticks = |s: f64| rate.round(tf_core::time::from_seconds(s));
    for mut a in plan.assets {
        a.id = p.alloc("a");
        p.assets.push(a);
    }
    for s in &o.scenes {
        if !p.scenes.iter().any(|x| x.id == s.id) {
            p.scenes.push(s.clone());
        }
    }
    let mut added = 0;
    for s in &o.shots {
        if !p.shots.iter().any(|x| x.id == s.id) {
            p.shots.push(Shot { id: s.id.clone(), scene_id: s.scene_id.clone(), title: s.title.clone(), plan: s.plan.clone(), takes: vec![], approved: None });
        }
        for t in takes(s)? {
            let id = |role| role_of(p, &s.id, t.number, role).map(|a| a.id.clone());
            let take = Take { number: t.number, reason: t.reason, duration: ticks(t.seconds), picture_asset: id("picture"), audio_asset: id("mix"), settings: t.settings };
            let shot = p.shots.iter_mut().find(|x| x.id == s.id).unwrap();
            match shot.takes.iter_mut().find(|x| x.number == t.number) {
                // A take that was still rendering last time.
                Some(have) if have.picture_asset.is_none() => *have = take,
                Some(_) => {}
                None => {
                    shot.takes.push(take);
                    added += 1;
                }
            }
        }
        let shot = p.shots.iter_mut().find(|x| x.id == s.id).unwrap();
        shot.approved = shot.approved.or(s.approved);
    }

    if p.sequences.iter().all(|s| s.duration() == 0) {
        let latest: Vec<(String, u32)> = p.shots.iter().filter_map(|s| Some((s.id.clone(), s.takes.iter().rev().find(|t| t.picture_asset.is_some())?.number))).collect();
        // Separate stems exist for the film as a whole. They fit only if it was cut from the same takes.
        let stems = old.doc.jobs.iter().rev().filter(|j| j.status == "done" && j.kind != "preview").find(|j| {
            j.selection.iter().map(|s| (s.shot_id.clone(), s.version)).eq(latest.iter().cloned())
                && p.assets.iter().any(|a| a.origin.as_ref().is_some_and(|x| x.job.as_deref() == Some(&j.id) && x.role.as_deref().is_some_and(|r| STEMS.contains(&r))))
        });
        let i = p.sequences.iter().position(|s| s.id == p.active_sequence).unwrap_or(0);
        let mut seq = p.sequences[i].clone();
        cut(p, &mut seq, &latest, rate.frame_start(o.transition_frames), stems.is_none())?;
        if let Some(job) = stems {
            seq.tracks.retain(|t| t.kind == TrackKind::Video);
            let end = seq.duration();
            for role in STEMS {
                let from = origin(None, None, role, Some(&job.id));
                let Some((id, long)) = p.assets.iter().find(|a| a.origin.as_ref() == Some(&from)).map(|a| (a.id.clone(), a.duration)) else { continue };
                let mut names = role.chars();
                let mut track = p.blank_track(&names.next().map_or(String::new(), |c| c.to_uppercase().chain(names).collect()), TrackKind::Audio);
                if let Some(c) = o.mix.get(role).or(job.mix.get(role)) {
                    (track.gain_db, track.muted) = decibels(c);
                }
                track.clips.push(clip(p, &id, 0, rate.floor(long.min(end) + rate.frame_ticks() / 100)));
                seq.tracks.push(track);
            }
        }
        p.sequences[i] = seq;
    }

    let mut notes = 0;
    for n in &o.notes {
        if p.annotations.iter().any(|a| a.origin.as_ref().is_some_and(|x| x.id == n.id)) {
            continue;
        }
        // The note belongs to the picture of its own take. If the timeline shows another take now,
        // the placement says so.
        let seq = p.active();
        let shown = seq.clips().find(|c| {
            let from = c.asset_id().and_then(|a| p.asset(a)).and_then(|a| a.origin.as_ref());
            from.is_some_and(|x| x.shot_id.as_deref() == Some(&n.shot_id) && x.role.as_deref() == Some("picture"))
        });
        let (from, to) = (rate.frame_start(n.local_frame), rate.frame_start(n.local_frame + 1));
        let start = shown.map_or(rate.frame_start(n.frame), |c| c.start + from - c.source_in);
        let picture = role_of(p, &n.shot_id, n.version, "picture").map(|a| a.id.clone());
        let anchor = Anchor {
            sequence_id: seq.id.clone(),
            revision: p.revision,
            timeline_start: start,
            timeline_end: start + to - from,
            range: false,
            pieces: shown.map(|c| AnchorPiece { clip_id: c.id.clone(), lineage: c.lineage.clone(), asset_id: picture, source_start: from, source_end: to }).into_iter().collect(),
            region: None,
            source_region: None,
        };
        let placement = annotate::locate(p, &anchor, None, p.revision);
        let id = p.alloc("n");
        p.annotations.push(Annotation {
            id,
            text: n.text.clone(),
            author: Author::User,
            // The old format did not record when a note was written.
            created_at: String::new(),
            anchor,
            placement,
            resolution: None,
            origin: Some(NoteOrigin { system: SYSTEM.into(), id: n.id.clone(), shot_id: n.shot_id.clone(), take: n.version, local_frame: n.local_frame, film_frame: n.frame }),
        });
        notes += 1;
    }
    let report = Report { shots: o.shots.len(), takes: added, notes, missing: plan.missing };
    let hash: String = Sha256::digest(&old.bytes).iter().map(|b| format!("{b:02x}")).collect();
    p.imports.push(ImportRecord {
        system: SYSTEM.into(),
        source: old.source.to_string_lossy().into(),
        sha256: hash,
        archived: archived.into(),
        at: now(),
        shots: report.shots,
        takes: report.takes,
        notes: report.notes,
    });
    Ok(report)
}

/// Keeps an untouched copy of the old document, so nothing the new format lacks is lost.
fn archive(old: &Loaded, dir: &Path) -> Result<String> {
    let hash: String = Sha256::digest(&old.bytes).iter().take(6).map(|b| format!("{b:02x}")).collect();
    let name = format!("imports/takefoundry-{hash}.json");
    std::fs::create_dir_all(dir.join("imports")).map_err(io("Cannot create the import folder"))?;
    write_atomic(&dir.join(&name), &old.bytes, false)?;
    Ok(name)
}

pub fn title(source: &Path) -> Result<String> {
    Ok(load(source)?.doc.project.title)
}

/// Creates a new project in `dir` from an old one.
pub fn import(source: &Path, dir: &Path, headless: bool) -> Result<(Arc<Session>, Report)> {
    let old = load(source)?;
    if dir.join(crate::store::DOCUMENT).exists() {
        return Err(CoreError::new("file_exists", format!("{} already holds a project", dir.display())));
    }
    std::fs::create_dir_all(dir).map_err(io("Cannot create the project folder"))?;
    let rate = Rate::new(old.doc.project.fps, 1);
    let mut p = Project::new(crate::store::random_hex(8), &old.doc.project.title, 960, 540, rate);
    let plan = bring(&old, dir, &p)?;
    if let Some(v) = plan.assets.iter().find_map(|a| a.video.as_ref()) {
        (p.sequences[0].width, p.sequences[0].height) = (v.width, v.height);
    }
    let name = archive(&old, dir)?;
    let report = merge(&mut p, &old, plan, &name)?;
    validate::validate(&p)?;
    Ok((Session::create(dir, p, headless)?, report))
}

/// Adds whatever is new in the old project since the last import. The timeline stays as it is.
pub fn refresh(s: &Arc<Session>, source: &Path) -> Result<(Committed, Report)> {
    let old = load(source)?;
    let known = s.project();
    let plan = bring(&old, s.dir(), &known)?;
    let name = archive(&old, s.dir())?;
    let mut report = None;
    let mut fresh = vec![];
    let done = s.commit(Caller::User, "Refresh from TakeFoundry 1", None, json!({ "source": old.source }), |p, _| {
        let mut next = p.clone();
        next.revision += 1;
        report = Some(merge(&mut next, &old, plan, &name)?);
        validate::validate(&next)?;
        let revision = next.revision;
        annotate::refresh(&mut next, revision);
        fresh = next.assets.iter().filter(|a| p.asset(&a.id).is_none()).map(|a| a.id.clone()).collect();
        Ok((next, Outcome::default()))
    })?;
    s.queue_prepare(fresh);
    Ok((done, report.unwrap()))
}

/// New sequence with the approved take of every shot, or the newest takes.
pub fn assemble(p: &mut Project, name: &str, approved: bool) -> Result<String> {
    let mut picks = vec![];
    for s in &p.shots {
        let take = if approved { s.approved } else { s.takes.iter().rev().find(|t| t.picture_asset.is_some()).map(|t| t.number) };
        picks.push((s.id.clone(), take.ok_or_else(|| CoreError::new("not_approved", format!("Shot \"{}\" has no approved take", s.title)))?));
    }
    if picks.is_empty() {
        return Err(CoreError::invalid("The project has no shots"));
    }
    let (w, h, rate) = (p.active().width, p.active().height, p.active().rate);
    let mut seq = p.blank_sequence(name, w, h, rate);
    cut(p, &mut seq, &picks, 0, true)?;
    let id = seq.id.clone();
    p.sequences.push(seq);
    p.active_sequence = id.clone();
    Ok(id)
}
