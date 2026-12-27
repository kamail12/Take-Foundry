// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Exports and media preparation run on their own threads, one at a time each.

use crate::session::Session;
use crate::store;
use serde::Serialize;
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use tf_core::*;
use tf_media::export::{Progress, Report, Request, export};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum JobState {
    Queued,
    Running,
    Done,
    Failed,
    Cancelled,
}

pub struct Job {
    pub id: String,
    pub project: Arc<Project>,
    pub request: Request,
    /// The finished film it is made from. `project` holds nothing but that film then.
    pub film: Option<PathBuf>,
    pub by: Author,
    pub progress: Progress,
    pub state: Mutex<(JobState, Option<Result<Report>>)>,
}

impl Job {
    pub fn state(&self) -> JobState {
        self.state.lock().unwrap().0
    }
    pub fn busy(&self) -> bool {
        matches!(self.state(), JobState::Queued | JobState::Running)
    }
    pub fn view(&self) -> serde_json::Value {
        let (state, result) = &*self.state.lock().unwrap();
        let rate = self.project.sequence(&self.request.sequence_id).map_or(Rate::new(30, 1), |s| s.rate);
        let (done, total) = (self.progress.done.load(Relaxed), self.progress.total.load(Relaxed));
        let mut v = json!({
            "id": self.id, "state": state, "file": self.request.out, "revision": self.project.revision,
            "range": [format!("{}f", rate.frame_at(self.request.start)), format!("{}f", rate.frame_at(self.request.end))],
        });
        if let Some(film) = &self.film {
            v.as_object_mut().unwrap().remove("revision");
            v["from"] = json!(film);
        }
        if let Some(limit) = self.request.limit {
            v["limit"] = json!(limit);
        }
        match (state, result) {
            (JobState::Running, _) => v["progress"] = json!({ "frames": done, "of": total }),
            (_, Some(Ok(r))) => v["report"] = json!(r),
            (_, Some(Err(e))) => v["error"] = json!(e),
            _ => {}
        }
        v
    }
    pub fn cancel(&self) {
        self.progress.cancel.store(true, Relaxed);
        let mut s = self.state.lock().unwrap();
        if s.0 == JobState::Queued {
            s.0 = JobState::Cancelled;
        }
    }
}

pub fn run_exports(session: &Arc<Session>, job: &Arc<Job>) {
    {
        let mut s = job.state.lock().unwrap();
        if s.0 != JobState::Queued {
            return;
        }
        s.0 = JobState::Running;
    }
    session.touch();
    let result = export(&session.lib, &job.project, &job.request, &job.progress);
    if !matches!(&result, Err(e) if e.code == "cancelled") {
        // Which revision produced which file. Whoever asked may be gone by now and reads it here.
        let mut line = json!({ "at": store::now(), "by": job.by, "revision": job.project.revision, "sequence": job.request.sequence_id, "start": job.request.start, "end": job.request.end });
        if let Some(film) = &job.film {
            (line["revision"], line["from"]) = (serde_json::Value::Null, json!(film));
        }
        match &result {
            Ok(r) => line["report"] = json!(r),
            Err(e) => (line["file"], line["error"]) = (json!(job.request.out), json!(e)),
        }
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(session.exports_dir().join("index.jsonl")).and_then(|mut f| {
            use std::io::Write;
            writeln!(f, "{line}")
        });
    }
    let state = match &result {
        Ok(_) => JobState::Done,
        Err(e) if e.code == "cancelled" => JobState::Cancelled,
        Err(_) => JobState::Failed,
    };
    *job.state.lock().unwrap() = (state, Some(result));
    session.touch();
}

/// The last exports that ended before this session or outside of it, newest first.
pub fn earlier(session: &Session, known: &[Arc<Job>]) -> Vec<serde_json::Value> {
    let log = std::fs::read_to_string(session.exports_dir().join("index.jsonl")).unwrap_or_default();
    let lines = log.lines().rev().filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok());
    lines
        .filter_map(|l| {
            let file = l["report"]["file"].as_str().or(l["file"].as_str())?.to_string();
            let path = std::path::Path::new(&file);
            if known.iter().any(|j| j.request.out == path) || l["error"].is_null() && !path.exists() {
                return None;
            }
            let mut v = json!({ "at": l["at"], "state": "done", "file": file, "revision": l["revision"] });
            if !l["error"].is_null() {
                (v["state"], v["error"]) = (json!("failed"), l["error"].clone());
            }
            Some(v)
        })
        .take(5)
        .collect()
}

/// Unfinished films of a process that was killed. A day later nobody is still writing them.
pub fn sweep(exports: &std::path::Path) {
    for e in std::fs::read_dir(exports).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let old = e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|a| a.as_secs() > 24 * 3600));
        if old && name.starts_with('.') && name.contains(".partial.") {
            let _ = if e.path().is_dir() { std::fs::remove_dir_all(e.path()) } else { std::fs::remove_file(e.path()) };
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Prep {
    #[default]
    Queued,
    Running,
    Ready,
    Offline,
    Failed {
        error: String,
    },
}

/// A free file name in `dir`: "name.mp4", then "name 2.mp4" and so on.
pub fn free_name(dir: &std::path::Path, stem: &str, ext: &str, taken: &[PathBuf]) -> PathBuf {
    (1..).map(|n| dir.join(if n == 1 { format!("{stem}.{ext}") } else { format!("{stem} {n}.{ext}") }))
        .find(|p| !p.exists() && !taken.contains(p))
        .unwrap()
}
