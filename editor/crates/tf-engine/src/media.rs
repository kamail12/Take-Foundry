// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Bringing files into a project: import, relink, transcripts.

use crate::access;
use crate::session::{Caller, Committed, Session};
use crate::store::io;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tf_core::ops::Outcome;
use tf_core::*;
use tf_media::probe::{self, EXTENSIONS, Probed};

pub fn locate(s: &Session, caller: Caller, path: &str) -> Result<PathBuf> {
    match caller {
        Caller::Agent => access::check(s.dir(), Path::new(path)),
        Caller::User => s.dir().join(path).canonicalize().map_err(|_| CoreError::new("not_found", format!("{path} does not exist"))),
    }
}

/// Path as stored in the project: relative inside its folder, so the folder can move as a whole.
pub fn stored(dir: &Path, path: &Path) -> String {
    path.strip_prefix(dir).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

pub fn is_media(path: &Path) -> bool {
    path.extension().is_some_and(|e| EXTENSIONS.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(list) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = list.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        // Links are skipped: they could lead anywhere.
        let (Ok(kind), path) = (e.file_type(), e.path()) else { continue };
        if out.len() >= 5000 || e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if kind.is_dir() && depth > 0 {
            walk(&path, depth - 1, out);
        } else if kind.is_file() && is_media(&path) {
            out.push(path);
        }
    }
}

/// Probes many files at once.
pub fn probe_all(files: &[PathBuf]) -> Vec<Result<Probed>> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut found: Vec<(usize, Result<Probed>)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..files.len().min(8))
            .map(|_| {
                scope.spawn(|| {
                    let mut mine = vec![];
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(f) = files.get(i) else { return mine };
                        mine.push((i, probe::probe(f)));
                    }
                })
            })
            .collect();
        workers.into_iter().flat_map(|w| w.join().unwrap_or_default()).collect()
    });
    found.sort_by_key(|f| f.0);
    found.into_iter().map(|f| f.1).collect()
}

pub fn asset(id: String, name: String, path: String, p: Probed) -> Asset {
    Asset { id, kind: p.kind, name, path, fingerprint: p.fingerprint, duration: p.duration, video: p.video, audio: p.audio, origin: None }
}

/// The change shared by everything that edits the document outside timeline operations.
fn change(p: &Project, f: impl FnOnce(&mut Project) -> Result<Vec<String>>) -> Result<(Project, Outcome)> {
    let mut next = p.clone();
    next.revision += 1;
    let ids = f(&mut next)?;
    tf_core::validate::validate(&next)?;
    let revision = next.revision;
    tf_core::annotate::refresh(&mut next, revision);
    let created = if ids.is_empty() { vec![] } else { vec![ops::Created { op: 0, ids }] };
    Ok((next, Outcome { created, warnings: vec![] }))
}

pub fn direct(s: &Session, caller: Caller, label: &str, log: Value, f: impl FnOnce(&mut Project) -> Result<Vec<String>>) -> Result<Committed> {
    s.commit(caller, label, None, log, |p, _| change(p, f))
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    pub revision: u64,
    pub assets: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub failed: Vec<Value>,
}

pub fn import(s: &Arc<Session>, caller: Caller, paths: &[String]) -> Result<Imported> {
    let mut files = vec![];
    for p in paths {
        let real = locate(s, caller, p)?;
        if real.is_dir() { walk(&real, 4, &mut files) } else { files.push(real) }
    }
    if files.is_empty() {
        return Err(CoreError::invalid("There are no media files to import"));
    }
    let probed = probe_all(&files);
    let (mut fresh, mut failed) = (vec![], vec![]);
    for (path, result) in files.iter().zip(probed) {
        match result {
            Ok(p) => fresh.push((path.clone(), p)),
            Err(e) => failed.push(json!({ "path": path, "error": e.message })),
        }
    }
    if fresh.is_empty() {
        return Err(CoreError::new("unreadable_media", failed[0]["error"].as_str().unwrap_or_default().to_string()).with(json!({ "failed": failed })));
    }
    let (mut ids, mut added) = (vec![], vec![]);
    let known = s.project();
    if access::load().copy_media {
        for (path, p) in &mut fresh {
            if !path.starts_with(s.dir()) && !known.assets.iter().any(|a| a.fingerprint == p.fingerprint) {
                *path = take_in(s, path)?;
            }
        }
    }
    let is_new = |path: &str, p: &Probed| !known.assets.iter().any(|a| a.path == path && a.fingerprint == p.fingerprint);
    if !fresh.iter().any(|(path, p)| is_new(&stored(s.dir(), path), p)) {
        let ids = fresh.iter().filter_map(|(path, _)| known.assets.iter().find(|a| a.path == stored(s.dir(), path)).map(|a| a.id.clone())).collect();
        return Ok(Imported { revision: known.revision, assets: ids, failed });
    }
    let done = direct(s, caller, "Import media", json!({ "import": paths }), |p| {
        for (path, probed) in fresh {
            let at = stored(s.dir(), &path);
            if let Some(a) = p.assets.iter().find(|a| a.path == at && a.fingerprint == probed.fingerprint) {
                ids.push(a.id.clone());
                continue;
            }
            let id = p.alloc("a");
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            p.assets.push(asset(id.clone(), name, at, probed));
            ids.push(id.clone());
            added.push(id);
        }
        Ok(vec![])
    })?;
    s.queue_prepare(added);
    Ok(Imported { revision: done.revision, assets: ids, failed })
}

/// Copies a file into the project. On APFS the copy shares its blocks with the original.
fn take_in(s: &Session, path: &Path) -> Result<PathBuf> {
    let folder = s.dir().join("media");
    std::fs::create_dir_all(&folder).map_err(io("Cannot create the media folder"))?;
    let text = |t: Option<&std::ffi::OsStr>| t.unwrap_or_default().to_string_lossy().into_owned();
    let to = crate::jobs::free_name(&folder, &text(path.file_stem()), &text(path.extension()), &[]);
    std::fs::copy(path, &to).map_err(io(&format!("Cannot copy {}", path.display())))?;
    Ok(to)
}

/// Copies every file that lies outside the project into it, so the project folder is complete.
pub fn collect(s: &Arc<Session>, caller: Caller) -> Result<(u64, usize)> {
    let known = s.project();
    let mut copies = vec![];
    for a in &known.assets {
        let path = s.lib.resolve(a);
        if path.is_file() && !path.starts_with(s.dir()) {
            copies.push((a.id.clone(), stored(s.dir(), &take_in(s, &path)?)));
        }
    }
    if copies.is_empty() {
        return Ok((known.revision, 0));
    }
    let done = direct(s, caller, "Collect media", json!({ "collect": copies.len() }), |p| {
        for a in &mut p.assets {
            if let Some((_, path)) = copies.iter().find(|c| c.0 == a.id) {
                a.path = path.clone();
            }
        }
        Ok(vec![])
    })?;
    Ok((done.revision, copies.len()))
}

/// Points an asset at a file that moved. Another file is accepted only with `replace`.
pub fn relink(s: &Arc<Session>, caller: Caller, id: &str, path: &str, replace: bool) -> Result<Committed> {
    let real = locate(s, caller, path)?;
    let old = s.project().asset(id).cloned().ok_or_else(|| CoreError::not_found("Asset", id))?;
    let same = probe::fingerprint(&real)? == old.fingerprint;
    if !same && !replace {
        return Err(CoreError::new("different_file", format!("{} is not the file that was imported as {}. Confirm the replacement to use it anyway", real.display(), old.name)));
    }
    let fresh = if same { None } else { Some(probe::probe(&real)?) };
    let done = direct(s, caller, "Relink media", json!({ "relink": id, "path": path }), |p| {
        let a = p.assets.iter_mut().find(|a| a.id == id).ok_or_else(|| CoreError::not_found("Asset", id))?;
        a.path = stored(s.dir(), &real);
        if let Some(f) = fresh {
            if f.kind != a.kind {
                return Err(CoreError::invalid("The new file is of another kind"));
            }
            (a.fingerprint, a.duration, a.video, a.audio) = (f.fingerprint, f.duration, f.video, f.audio);
        }
        Ok(vec![])
    })?;
    s.queue_prepare([id.to_string()]);
    Ok(done)
}

/// Looks for every missing file in a folder, by content rather than by name.
pub fn find_missing(s: &Arc<Session>, caller: Caller, folder: &str) -> Result<Vec<String>> {
    let root = locate(s, caller, folder)?;
    let project = s.project();
    let missing: Vec<&Asset> = project.assets.iter().filter(|a| !s.lib.resolve(a).is_file()).collect();
    let mut files = vec![];
    walk(&root, 8, &mut files);
    let mut found = vec![];
    for f in files {
        let size = std::fs::metadata(&f).map_or(0, |m| m.len());
        let candidates: Vec<_> = missing.iter().filter(|a| a.fingerprint.size == size && !found.iter().any(|(id, _)| *id == a.id)).collect();
        if candidates.is_empty() {
            continue;
        }
        let print = probe::fingerprint(&f)?;
        found.extend(candidates.iter().filter(|a| a.fingerprint == print).map(|a| (a.id.clone(), f.clone())));
    }
    if found.is_empty() {
        return Ok(vec![]);
    }
    let ids: Vec<String> = found.iter().map(|f| f.0.clone()).collect();
    direct(s, caller, "Relink media", json!({ "relink": ids }), |p| {
        for (id, path) in &found {
            if let Some(a) = p.assets.iter_mut().find(|a| a.id == *id) {
                a.path = stored(s.dir(), path);
            }
        }
        Ok(vec![])
    })?;
    s.queue_prepare(ids.clone());
    Ok(ids)
}

pub fn read_text(s: &Session, caller: Caller, path: &str) -> Result<String> {
    let real = locate(s, caller, path)?;
    if std::fs::metadata(&real).map_or(0, |m| m.len()) > 32 << 20 {
        return Err(CoreError::invalid("The file is too large for a transcript"));
    }
    std::fs::read_to_string(&real).map_err(io("Cannot read the file"))
}

/// Attaches words with source times to an asset. Accepts word-timed JSON, SRT and WebVTT.
pub fn transcript(s: &Arc<Session>, caller: Caller, id: &str, path: &str, language: &str) -> Result<(Committed, usize)> {
    let text = read_text(s, caller, path)?;
    let words = match serde_json::from_str::<Value>(&text) {
        Ok(v) => tf_core::captions::parse_words(&v)?,
        Err(_) => tf_core::captions::words_from_cues(&tf_core::captions::parse_subtitles(&text)?),
    };
    let count = words.len();
    let done = direct(s, caller, "Import transcript", json!({ "transcript": id, "path": path }), |p| {
        let a = p.asset(id).ok_or_else(|| CoreError::not_found("Asset", id))?;
        if a.audio.is_none() {
            return Err(CoreError::invalid(format!("{} has no sound", a.name)));
        }
        p.transcripts.retain(|t| t.asset_id != id);
        p.transcripts.push(Arc::new(Transcript { asset_id: id.into(), language: language.into(), words }));
        Ok(vec![])
    })?;
    Ok((done, count))
}
