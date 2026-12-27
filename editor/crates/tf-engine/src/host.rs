// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! The running program: which project is open, and how other processes find it.

use crate::access;
use crate::session::Session;
use crate::storage::{self, Moving};
use crate::store::{read_json, write_json};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tf_core::*;

/// Lets the command line and agents of the same user reach the open project.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Beacon {
    /// Empty while a window waits for one to be chosen.
    pub project: String,
    pub port: u16,
    pub token: String,
    pub pid: u32,
    pub headless: bool,
}

pub struct Host {
    pub headless: bool,
    session: RwLock<Option<Arc<Session>>>,
    /// Grows whenever another project is opened or closed.
    pub epoch: AtomicU64,
    server: Mutex<Option<(u16, String)>>,
    pub moving: Moving,
    guests: Arc<Mutex<Guests>>,
    /// Projects a window has taken over while their exports were still running here.
    handed_over: Mutex<Vec<Arc<Session>>>,
}

/// Work without any progress for this long is given up, so that no process stays behind for ever.
/// Checking a finished film counts as standing still and takes a while for long ones.
const STANDSTILL: Duration = Duration::from_secs(300);

/// Requests that are being answered. Once the door is shut no further ones get in.
#[derive(Default)]
struct Guests {
    inside: usize,
    shut: bool,
}

pub struct Guest(Arc<Mutex<Guests>>);

impl Drop for Guest {
    fn drop(&mut self) {
        self.0.lock().unwrap().inside -= 1;
    }
}

fn beacon_dir() -> Result<PathBuf> {
    Ok(storage::settings()?.join("open"))
}
/// Where a window without a project says that it is there.
fn waiting_file() -> Result<PathBuf> {
    Ok(beacon_dir()?.join("window.json"))
}
fn beacon_file(project: &Path) -> Result<PathBuf> {
    let hash: String = Sha256::digest(project.to_string_lossy().as_bytes()).iter().take(10).map(|b| format!("{b:02x}")).collect();
    Ok(beacon_dir()?.join(format!("{hash}.json")))
}

/// Process that has this project open, if it answers.
pub fn find_open(project: &Path) -> Option<Beacon> {
    let b: Beacon = read_json(&beacon_file(project).ok()?)?;
    crate::client::alive(&b).then_some(b)
}

/// Everything open right now: windows first, among them those with a project.
pub fn all_open() -> Vec<Beacon> {
    let list = beacon_dir().and_then(|d| std::fs::read_dir(d).map_err(crate::store::io(""))).into_iter().flatten().flatten();
    let mut found: Vec<Beacon> = list.filter_map(|e| read_json(&e.path())).filter(crate::client::alive).collect();
    found.sort_by_key(|b| (b.headless, b.project.is_empty()));
    found
}

impl Host {
    pub fn new(headless: bool) -> Result<Arc<Self>> {
        Ok(Arc::new(Self {
            headless,
            session: RwLock::new(None),
            epoch: AtomicU64::new(1),
            server: Mutex::new(None),
            moving: Moving::default(),
            guests: Arc::default(),
            handed_over: Mutex::default(),
        }))
    }

    pub fn session(&self) -> Result<Arc<Session>> {
        self.current().ok_or_else(|| CoreError::new("no_project", "No project is open. See project_list, then project_open or project_create"))
    }
    pub fn current(&self) -> Option<Arc<Session>> {
        self.session.read().unwrap().clone()
    }

    pub fn served(&self, port: u16, token: String) {
        *self.server.lock().unwrap() = Some((port, token));
        self.announce();
    }

    fn announce(&self) {
        let Some((port, token)) = self.server.lock().unwrap().clone() else { return };
        let open = self.current();
        if open.is_none() && self.headless {
            return;
        }
        let file = open.as_ref().map_or_else(waiting_file, |s| beacon_file(s.dir()));
        let (Ok(dir), Ok(file)) = (beacon_dir(), file) else { return };
        let _ = std::fs::create_dir_all(dir);
        let project = open.map_or(String::new(), |s| s.dir().to_string_lossy().into());
        let _ = write_json(&file, &Beacon { project, port, token, pid: std::process::id(), headless: self.headless }, true);
    }

    pub fn admit(&self) -> Option<Guest> {
        let mut g = self.guests.lock().unwrap();
        g.inside += usize::from(!g.shut);
        (!g.shut).then(|| Guest(self.guests.clone()))
    }

    fn at_work(&self) -> Vec<i64> {
        let mut all = self.handed_over.lock().unwrap().clone();
        all.extend(self.current());
        all.iter().flat_map(|s| s.at_work()).collect()
    }

    /// Lets exports and films finish, whoever asked for them. Those that stand still for `patience`
    /// are stopped.
    pub fn finish_work(&self, patience: Duration) {
        let (mut seen, mut moved) = (vec![], Instant::now());
        loop {
            let now = self.at_work();
            if now.is_empty() {
                return;
            }
            if now != seen {
                (seen, moved) = (now, Instant::now());
            } else if moved.elapsed() > patience {
                self.handed_over.lock().unwrap().iter().chain(&self.current()).for_each(|s| s.stop_work());
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Closes the project once nobody else is using it and everything asked for is made. A command
    /// that is done must not take the project away from another one that found it here. Those who
    /// come later open it themselves.
    pub fn close_after_guests(&self) -> Result<()> {
        loop {
            self.finish_work(STANDSTILL);
            let mut g = self.guests.lock().unwrap();
            g.shut = g.inside == 0;
            if g.shut {
                break;
            }
            drop(g);
            std::thread::sleep(Duration::from_millis(5));
        }
        // The last guest may have asked for something on the way out.
        self.finish_work(STANDSTILL);
        self.close()
    }

    /// The program ends: closes the project and takes back the word that a window is there.
    pub fn leave(&self) -> Result<()> {
        let closed = self.close();
        self.quiet();
        closed
    }

    fn quiet(&self) {
        if let Ok(file) = waiting_file()
            && read_json::<Beacon>(&file).is_some_and(|b| b.pid == std::process::id())
        {
            let _ = std::fs::remove_file(file);
        }
    }

    pub fn adopt(&self, s: Arc<Session>) -> Result<()> {
        self.close()?;
        s.state().review = access::grant(s.dir()).review;
        if !self.headless {
            access::remember(s.dir(), &s.project().title);
        }
        *self.session.write().unwrap() = Some(s);
        self.epoch.fetch_add(1, Relaxed);
        self.announce();
        self.quiet();
        Ok(())
    }

    /// Opens a project. A background process that holds it is asked to let go first.
    pub fn open(&self, dir: &Path) -> Result<()> {
        let real = dir.canonicalize().map_err(|_| CoreError::new("not_found", format!("{} does not exist", dir.display())))?;
        let real = if real.is_file() { real.parent().unwrap_or(&real).to_path_buf() } else { real };
        if self.current().is_some_and(|s| s.dir() == real) {
            return Ok(());
        }
        let began = Instant::now();
        loop {
            match Session::open(&real, self.headless) {
                Ok(s) => return self.adopt(s),
                Err(e) if e.code == "project_in_use" && !self.headless => {
                    match find_open(&real) {
                        Some(b) if b.headless => drop(crate::client::call(&b, "host_release", &serde_json::json!({}))),
                        Some(_) => return Err(e),
                        None => {}
                    }
                    if began.elapsed() > Duration::from_secs(4) {
                        return Err(e);
                    }
                    std::thread::sleep(Duration::from_millis(60));
                }
                Err(e) => return Err(e),
            }
        }
    }

    /// Keeps everything in another folder from now on. An open project comes back at its new place.
    pub fn settle(&self, folder: &Path, bring: bool) -> Result<PathBuf> {
        let open = self.current().map(|s| s.dir().to_path_buf());
        let before = storage::projects().ok();
        // Checked before the project closes, so a bad choice changes nothing.
        storage::target(folder)?;
        self.close()?;
        self.moving.done.store(0, Relaxed);
        self.moving.total.store(1, Relaxed);
        let chosen = storage::choose(folder, bring, &self.moving);
        self.moving.total.store(0, Relaxed);
        if let Some(dir) = open {
            let dir = match (&chosen, before) {
                (Ok(_), Some(old)) if bring => storage::moved(&dir, &old, &storage::projects()?),
                _ => dir,
            };
            self.open(&dir)?;
        }
        self.epoch.fetch_add(1, Relaxed);
        self.announce();
        chosen
    }

    pub fn close(&self) -> Result<()> {
        self.part(Session::close)
    }

    /// Gives the project to a window that wants to open it. Exports go on here.
    pub fn hand_over(&self) -> Result<()> {
        let s = self.current();
        self.part(Session::hand_over)?;
        self.handed_over.lock().unwrap().extend(s.filter(|s| !s.at_work().is_empty()));
        Ok(())
    }

    fn part(&self, how: fn(&Session) -> Result<()>) -> Result<()> {
        let Some(s) = self.current() else { return Ok(()) };
        how(&s)?;
        *self.session.write().unwrap() = None;
        let _ = beacon_file(s.dir()).map(std::fs::remove_file);
        self.epoch.fetch_add(1, Relaxed);
        self.announce();
        s.touch();
        Ok(())
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.leave();
    }
}
