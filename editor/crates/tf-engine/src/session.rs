// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! One open project: current document, undo, proposals, selection, jobs. Every change goes
//! through [`Session::commit`], whoever makes it.

use crate::jobs::{Job, JobState, Prep, run_exports};
use crate::scenes::{self, Making};
use crate::storage;
use crate::store::{self, Opened, Store};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::time::Duration;
use tf_core::diff::{Diff, diff};
use tf_core::ops::{Outcome, Stamp, Step};
use tf_core::*;
use tf_media::playback::Player;
use tf_media::{Library, Renderer};

const UNDO: usize = 200;
/// After this long without a request the preview stops its decoders.
const IDLE: Duration = Duration::from_secs(5);

/// Who sent a command. People may do things agents may not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Caller {
    User,
    Agent,
}

impl Caller {
    pub fn author(self) -> Author {
        match self {
            Caller::User => Author::User,
            Caller::Agent => Author::Agent,
        }
    }
}

/// What the person is looking at. Agents read it to know what "this" means.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Selection {
    pub playhead: Ticks,
    /// Marked stretch of time, end exclusive.
    pub range: Option<[Ticks; 2]>,
    pub clip_ids: Vec<String>,
    pub annotation_id: Option<String>,
}

pub struct Entry {
    pub project: Arc<Project>,
    pub label: String,
    pub author: Author,
}

pub struct Proposal {
    pub id: String,
    pub base: u64,
    pub label: String,
    pub steps: Vec<Step>,
    pub project: Arc<Project>,
    pub outcome: Outcome,
    pub diff: Diff,
    pub author: Author,
}

pub struct State {
    pub project: Arc<Project>,
    pub saved: u64,
    pub undo: Vec<Entry>,
    pub redo: Vec<Entry>,
    /// Author of each recent revision with a one-line summary, for conflict messages.
    pub recent: Vec<(u64, Author, String)>,
    pub selection: Selection,
    /// Grows with every selection change.
    pub looked: u64,
    /// Set when an agent asks the interface to show something.
    pub shown: u64,
    /// The same request also wants the cut to play from there.
    pub playing: bool,
    pub proposals: BTreeMap<String, Proposal>,
    pub counter: u64,
    pub jobs: Vec<Arc<Job>>,
    /// Films being made from code.
    pub making: Vec<Arc<Making>>,
    pub prep: HashMap<String, Prep>,
    pub save_error: Option<CoreError>,
    /// Agent edits wait for the person's approval.
    pub review: bool,
    /// Grows with anything an interface may want to redraw.
    pub tick: u64,
}

enum Work {
    Autosave(Arc<Project>),
    Flush(Sender<()>),
}

pub struct Session {
    pub lib: Arc<Library>,
    pub store: Store,
    pub recovered: bool,
    /// Without a window every commit is saved right away.
    pub headless: bool,
    state: Mutex<State>,
    changed: Condvar,
    /// Made when the first picture is asked for.
    pub still: Mutex<Option<Renderer>>,
    pub player: Mutex<Option<(String, Arc<Player>)>>,
    exports: Mutex<Sender<Arc<Job>>>,
    prepares: Mutex<Sender<String>>,
    disk: Mutex<Sender<Work>>,
    /// Newest revision on disk.
    written: AtomicU64,
    /// The folder may belong to another process by now.
    closed: AtomicBool,
}

pub struct Committed {
    pub revision: u64,
    pub outcome: Outcome,
    pub diff: Diff,
}

impl Session {
    pub fn create(dir: &Path, project: Project, headless: bool) -> Result<Arc<Self>> {
        let store = Store::create(dir, &project)?;
        Self::start(Opened { store, saved: project.revision, project, recovered: false }, headless)
    }

    pub fn open(dir: &Path, headless: bool) -> Result<Arc<Self>> {
        let opened = Store::open(dir)?;
        scenes::sweep(&opened.store.dir);
        crate::jobs::sweep(&opened.store.dir.join("exports"));
        Self::start(opened, headless)
    }

    fn start(o: Opened, headless: bool) -> Result<Arc<Self>> {
        let lib = Arc::new(Library::new(storage::cache()?, o.store.dir.clone())?);
        let (exports, export_rx) = channel::<Arc<Job>>();
        let (prepares, prepare_rx) = channel::<String>();
        let (disk, disk_rx) = channel::<Work>();
        let revision = o.project.revision;
        let assets: Vec<String> = o.project.assets.iter().map(|a| a.id.clone()).collect();
        let session = Arc::new_cyclic(|me: &Weak<Session>| {
            let weak = me.clone();
            std::thread::spawn(move || {
                // Also after the project was handed over: what is still wanted has not been cancelled.
                for job in export_rx {
                    let Some(s) = weak.upgrade() else { return };
                    run_exports(&s, &job);
                }
            });
            let weak = me.clone();
            std::thread::spawn(move || {
                for id in prepare_rx {
                    let Some(s) = weak.upgrade().filter(|s| !s.closed.load(Relaxed)) else { return };
                    s.prepare(&id);
                }
            });
            let weak = me.clone();
            std::thread::spawn(move || {
                loop {
                    let first = match disk_rx.recv_timeout(IDLE) {
                        Ok(w) => w,
                        Err(RecvTimeoutError::Disconnected) => return,
                        Err(RecvTimeoutError::Timeout) => {
                            if let Some(s) = weak.upgrade()
                                && let Ok(mut still) = s.still.try_lock()
                                && let Some(still) = &mut *still
                            {
                                still.rest(IDLE);
                            }
                            continue;
                        }
                    };
                    // Dragging produces bursts. Only the newest document matters.
                    let (mut latest, mut waiting) = (None, vec![]);
                    let mut take = |w| match w {
                        Work::Autosave(p) => latest = Some(p),
                        Work::Flush(tx) => waiting.push(tx),
                    };
                    take(first);
                    disk_rx.try_iter().for_each(&mut take);
                    if let (Some(p), Some(s)) = (latest, weak.upgrade()) {
                        s.write(&p);
                    }
                    for tx in waiting {
                        let _ = tx.send(());
                    }
                }
            });
            Session {
                still: Mutex::default(),
                lib,
                store: o.store,
                recovered: o.recovered,
                headless,
                state: Mutex::new(State {
                    project: Arc::new(o.project),
                    saved: o.saved,
                    undo: vec![],
                    redo: vec![],
                    recent: vec![],
                    selection: Selection::default(),
                    looked: 0,
                    shown: 0,
                    playing: false,
                    proposals: BTreeMap::new(),
                    counter: 0,
                    jobs: vec![],
                    making: vec![],
                    prep: HashMap::new(),
                    save_error: None,
                    review: false,
                    tick: 1,
                }),
                changed: Condvar::new(),
                player: Mutex::new(None),
                exports: Mutex::new(exports),
                prepares: Mutex::new(prepares),
                disk: Mutex::new(disk),
                written: AtomicU64::new(revision),
                closed: AtomicBool::new(false),
            }
        });
        session.queue_prepare(assets);
        Ok(session)
    }

    pub fn dir(&self) -> &Path {
        &self.store.dir
    }
    pub fn exports_dir(&self) -> PathBuf {
        self.dir().join("exports")
    }
    /// The document for a change. Refused once the project has been handed over.
    fn writable(&self) -> Result<MutexGuard<'_, State>> {
        let s = self.state();
        if self.closed.load(Relaxed) { Err(CoreError::new("no_project", "This project has been closed")) } else { Ok(s) }
    }
    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn project(&self) -> Arc<Project> {
        self.state().project.clone()
    }

    /// Wakes everyone waiting for news.
    pub fn touch(&self) {
        self.state().tick += 1;
        self.changed.notify_all();
    }

    /// Returns the news counter once it differs from `since`, or after `wait`.
    pub fn wait(&self, since: u64, wait: Duration) -> u64 {
        let guard = self.state();
        let (guard, _) = self.changed.wait_timeout_while(guard, wait, |s| s.tick == since).unwrap_or_else(|e| e.into_inner());
        guard.tick
    }

    fn write(&self, p: &Arc<Project>) {
        if self.closed.load(Relaxed) {
            return;
        }
        let result = if self.headless { self.store.save(p) } else { self.store.autosave(p) };
        if result.is_ok() {
            self.written.fetch_max(p.revision, Relaxed);
        }
        let mut s = self.state();
        if result.is_ok() && self.headless {
            s.saved = s.saved.max(p.revision);
        }
        let error = result.err();
        if s.save_error != error {
            s.save_error = error;
            drop(s);
            self.touch();
        }
    }

    /// Waits until everything committed so far is on disk.
    pub fn flush(&self) -> Result<()> {
        let (tx, rx) = channel();
        let _ = self.disk.lock().unwrap().send(Work::Flush(tx));
        let _ = rx.recv_timeout(Duration::from_secs(20));
        self.state().save_error.clone().map_or(Ok(()), Err)
    }

    pub fn save(&self) -> Result<u64> {
        self.flush()?;
        let p = self.project();
        self.store.save(&p)?;
        self.state().saved = p.revision;
        self.touch();
        Ok(p.revision)
    }

    fn conflict(s: &State, expected: u64) -> CoreError {
        let since: Vec<String> = s.recent.iter().filter(|(r, ..)| *r > expected).map(|(r, a, what)| format!("r{r} {}: {what}", json!(a).as_str().unwrap_or(""))).collect();
        CoreError::new("conflict", format!("The project is at revision {}, not {expected}. Review the changes and send the edit again", s.project.revision))
            .with(json!({ "expected": expected, "current": s.project.revision, "since": since }))
    }

    /// Runs `change` on the current document and stores the result as the next revision.
    pub fn commit(
        &self,
        caller: Caller,
        label: &str,
        expected: Option<u64>,
        log: Value,
        change: impl FnOnce(&Project, &Stamp) -> Result<(Project, Outcome)>,
    ) -> Result<Committed> {
        let mut s = self.writable()?;
        if let Some(e) = expected.filter(|e| *e != s.project.revision) {
            return Err(Self::conflict(&s, e));
        }
        let stamp = Stamp { author: caller.author(), at: store::now() };
        let (next, outcome) = change(&s.project, &stamp)?;
        let d = diff(&s.project, &next);
        let entry = Entry { project: s.project.clone(), label: label.into(), author: stamp.author };
        s.undo.push(entry);
        if s.undo.len() > UNDO {
            s.undo.remove(0);
        }
        s.redo.clear();
        Ok(self.advance(s, next, &stamp, label, outcome, d, log))
    }

    #[allow(clippy::too_many_arguments)]
    fn advance(&self, mut s: MutexGuard<State>, next: Project, stamp: &Stamp, label: &str, outcome: Outcome, d: Diff, log: Value) -> Committed {
        let revision = next.revision;
        s.project = Arc::new(next);
        let summary: Vec<&str> = d.changes.iter().chain(&d.annotations).take(3).map(String::as_str).collect();
        let more = (d.changes.len() + d.annotations.len()).saturating_sub(3);
        let summary = if more > 0 { format!("{} (+{more} more)", summary.join("; ")) } else { summary.join("; ") };
        s.recent.push((revision, stamp.author, format!("{label}: {summary}")));
        if s.recent.len() > 50 {
            s.recent.remove(0);
        }
        // Drop references to things that are gone.
        let p = s.project.clone();
        s.selection.clip_ids.retain(|id| p.clip(id).is_some());
        if s.selection.annotation_id.as_ref().is_some_and(|id| !p.annotations.iter().any(|n| n.id == *id)) {
            s.selection.annotation_id = None;
        }
        self.store.log(&json!({ "revision": revision, "at": stamp.at, "by": stamp.author, "label": label, "changes": d.changes, "annotations": d.annotations, "ops": log }));
        let _ = self.disk.lock().unwrap().send(Work::Autosave(p));
        s.tick += 1;
        drop(s);
        self.changed.notify_all();
        Committed { revision, outcome, diff: d }
    }

    pub fn edit(&self, caller: Caller, label: &str, expected: Option<u64>, steps: &[Step]) -> Result<Committed> {
        self.commit(caller, label, expected, json!(steps), |p, stamp| ops::apply(p, steps, stamp))
    }

    /// Steps back or forward. The document returns to its earlier content under a new revision number.
    pub fn travel(&self, caller: Caller, back: bool, expected: Option<u64>) -> Result<Committed> {
        let mut s = self.writable()?;
        if let Some(e) = expected.filter(|e| *e != s.project.revision) {
            return Err(Self::conflict(&s, e));
        }
        let from = if back { &mut s.undo } else { &mut s.redo };
        let entry = from.last().ok_or_else(|| CoreError::new("nothing_to_do", if back { "Nothing to undo" } else { "Nothing to redo" }))?;
        if caller == Caller::Agent && entry.author == Author::User {
            return Err(CoreError::new("not_yours", format!("The last change (\"{}\") was made by the user. Only the user can revert it", entry.label)));
        }
        let entry = from.pop().unwrap();
        let mut next = Project::clone(&entry.project);
        next.revision = s.project.revision + 1;
        next.next_id = next.next_id.max(s.project.next_id);
        let d = diff(&s.project, &next);
        // What the user reverted stays the user's decision.
        let author = if caller == Caller::User { Author::User } else { entry.author };
        let mirror = Entry { project: s.project.clone(), label: entry.label.clone(), author };
        if back { s.redo.push(mirror) } else { s.undo.push(mirror) }
        let stamp = Stamp { author: caller.author(), at: store::now() };
        let label = format!("{} \"{}\"", if back { "Undo" } else { "Redo" }, entry.label);
        Ok(self.advance(s, next, &stamp, &label, Outcome::default(), d, Value::Null))
    }

    pub fn propose(&self, caller: Caller, label: &str, expected: Option<u64>, steps: Vec<Step>) -> Result<String> {
        let mut s = self.state();
        if let Some(e) = expected.filter(|e| *e != s.project.revision) {
            return Err(Self::conflict(&s, e));
        }
        let stamp = Stamp { author: caller.author(), at: store::now() };
        let (project, outcome) = ops::apply(&s.project, &steps, &stamp)?;
        s.counter += 1;
        let id = format!("p{}", s.counter);
        let d = diff(&s.project, &project);
        let base = s.project.revision;
        s.proposals.insert(id.clone(), Proposal { id: id.clone(), base, label: label.into(), steps, project: Arc::new(project), outcome, diff: d, author: stamp.author });
        while s.proposals.len() > 20 {
            s.proposals.pop_first();
        }
        s.tick += 1;
        drop(s);
        self.changed.notify_all();
        Ok(id)
    }

    /// Applies a reviewed proposal. If the project has moved on, the same steps must still fit.
    pub fn accept(&self, caller: Caller, id: &str) -> Result<Committed> {
        let (steps, label, base, author) = {
            let s = self.state();
            let p = s.proposals.get(id).ok_or_else(|| CoreError::not_found("Proposal", id))?;
            if caller == Caller::Agent && s.review {
                return Err(CoreError::new("approval_required", format!("The user reviews agent edits. Proposal {id} is waiting for their decision")));
            }
            (p.steps.clone(), p.label.clone(), p.base, p.author)
        };
        let author = if author == Author::Agent { Caller::Agent } else { caller };
        let done = self.edit(author, &label, Some(base), &steps)?;
        self.reject(id)?;
        Ok(done)
    }

    pub fn reject(&self, id: &str) -> Result<()> {
        self.state().proposals.remove(id).ok_or_else(|| CoreError::not_found("Proposal", id))?;
        self.touch();
        Ok(())
    }

    pub fn select(&self, new: Selection) -> Result<()> {
        let mut s = self.state();
        if s.selection != new {
            s.selection = new;
            s.looked += 1;
            // Other windows and agents ask for the selection when they need it, so nobody is woken.
        }
        Ok(())
    }

    pub fn queue_prepare(&self, ids: impl IntoIterator<Item = String>) {
        let tx = self.prepares.lock().unwrap();
        let mut s = self.state();
        for id in ids {
            s.prep.insert(id.clone(), Prep::Queued);
            let _ = tx.send(id);
        }
        s.tick += 1;
        drop(s);
        self.changed.notify_all();
    }

    fn prepare(self: &Arc<Self>, id: &str) {
        let Some(asset) = self.project().asset(id).cloned() else { return };
        let set = |p: Prep| {
            self.state().prep.insert(id.into(), p);
            self.touch();
        };
        set(Prep::Running);
        let result = self.lib.source(&asset).and_then(|s| s.prepare());
        set(match result {
            Ok(()) => Prep::Ready,
            Err(e) if e.code == "media_offline" => Prep::Offline,
            Err(e) => Prep::Failed { error: e.message },
        });
        if !self.state().prep.values().any(|p| matches!(p, Prep::Queued | Prep::Running)) {
            self.lib.prune(crate::access::load().cache_limit << 20);
        }
    }

    pub fn enqueue(&self, by: Author, project: Arc<Project>, request: tf_media::export::Request, film: Option<PathBuf>) -> Arc<Job> {
        let mut s = self.state();
        s.counter += 1;
        let job = Arc::new(Job { id: format!("e{}", s.counter), project, request, film, by, progress: Default::default(), state: Mutex::new((JobState::Queued, None)) });
        s.jobs.push(job.clone());
        // Finished jobs keep their snapshot alive, so only recent ones stay listed.
        while s.jobs.len() > 50 {
            let Some(i) = s.jobs.iter().position(|j| !matches!(j.state(), JobState::Queued | JobState::Running)) else { break };
            s.jobs.remove(i);
        }
        s.tick += 1;
        drop(s);
        let _ = self.exports.lock().unwrap().send(job.clone());
        self.changed.notify_all();
        job
    }

    pub fn job(&self, id: &str) -> Result<Arc<Job>> {
        let job = self.state().jobs.iter().find(|j| j.id == id).cloned();
        job.ok_or_else(|| CoreError::new("not_found", format!("Export '{id}' does not exist in this session. export_status without an id also lists earlier ones")))
    }

    /// Stops work, makes sure the document is on disk and frees the folder. Threads that are still
    /// finishing something may keep the session alive a little longer, but they no longer write.
    pub fn close(&self) -> Result<()> {
        self.stop_work();
        self.hand_over()
    }

    pub fn stop_work(&self) {
        let (jobs, making) = { let s = self.state(); (s.jobs.clone(), s.making.clone()) };
        jobs.iter().for_each(|j| j.cancel());
        making.iter().for_each(|m| m.cancel());
    }

    /// How far exports and films in the making are. Empty when nothing is being made.
    pub fn at_work(&self) -> Vec<i64> {
        let s = self.state();
        let exports = s.jobs.iter().filter(|j| j.busy()).map(|j| j.progress.done.load(Relaxed));
        exports.chain(s.making.iter().filter(|m| m.busy()).map(|m| m.done())).collect()
    }

    /// Like `close`, but exports go on. They work from a snapshot and need the project no more.
    /// Films made from scenes end up in the project, so they stop.
    pub fn hand_over(&self) -> Result<()> {
        let making = self.state().making.clone();
        making.iter().for_each(|m| m.cancel());
        making.iter().for_each(|m| m.wait(Duration::from_secs(2)));
        *self.player.lock().unwrap() = None;
        self.flush()?;
        let mut state = self.state();
        self.closed.store(true, Relaxed);
        if state.saved < state.project.revision {
            // An autosave that is still there next time then means that the program ended by accident.
            if let Err(e) = self.store.save(&state.project) {
                self.closed.store(false, Relaxed);
                return Err(e);
            }
            state.saved = state.project.revision;
            self.written.fetch_max(state.saved, Relaxed);
        }
        drop(state);
        self.store.release();
        Ok(())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let p = self.project();
        if self.written.load(Relaxed) < p.revision {
            self.write(&p);
        }
        if !self.closed.load(Relaxed) {
            self.store.release();
        }
    }
}
