// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Settings: recent projects, limits, and what agents may read. They live outside the project, so a
//! project file cannot grant itself anything.

use crate::storage;
use crate::store::{read_json, write_json};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use tf_core::*;

pub const FILE: &str = "settings.json";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub recent: Vec<Recent>,
    /// By project folder.
    pub projects: BTreeMap<String, Grant>,
    /// Waveforms and thumbnails may take this many megabytes.
    pub cache_limit: u64,
    /// Copy imported files into the project instead of pointing at them.
    pub copy_media: bool,
    /// Language and layout of the window. Only the window reads it.
    pub ui: serde_json::Value,
}

impl Default for Settings {
    fn default() -> Self {
        Self { recent: vec![], projects: BTreeMap::new(), cache_limit: 1024, copy_media: false, ui: serde_json::json!({}) }
    }
}

impl Settings {
    /// Follows the projects to another folder.
    pub fn moved(&mut self, from: &Path, to: &Path) {
        let new = |p: &str| storage::moved(Path::new(p), from, to).to_string_lossy().into_owned();
        self.recent.iter_mut().for_each(|r| r.path = new(&r.path));
        self.projects = std::mem::take(&mut self.projects).into_iter().map(|(k, g)| (new(&k), g)).collect();
        self.projects.values_mut().flat_map(|g| &mut g.roots).for_each(|r| *r = storage::moved(r, from, to));
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Recent {
    pub path: String,
    pub title: String,
    pub at: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Grant {
    /// Folders agents may import media from.
    pub roots: Vec<PathBuf>,
    /// Agent edits wait for approval.
    pub review: bool,
}

static WRITING: Mutex<()> = Mutex::new(());
static CHANGES: AtomicU64 = AtomicU64::new(0);

pub fn load() -> Settings {
    storage::settings().ok().and_then(|d| read_json(&d.join(FILE))).unwrap_or_default()
}

/// How often the settings changed since the start.
pub fn changes() -> u64 {
    CHANGES.load(Relaxed)
}

pub fn change(f: impl FnOnce(&mut Settings)) -> Result<Settings> {
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = load();
    f(&mut s);
    write_json(&storage::settings()?.join(FILE), &s, true)?;
    CHANGES.fetch_add(1, Relaxed);
    Ok(s)
}

pub fn grant(dir: &Path) -> Grant {
    load().projects.remove(&*dir.to_string_lossy()).unwrap_or_default()
}

pub fn set_grant(dir: &Path, f: impl FnOnce(&mut Grant)) -> Result<Grant> {
    let key = dir.to_string_lossy().into_owned();
    let mut s = change(|s| f(s.projects.entry(key.clone()).or_default()))?;
    Ok(s.projects.remove(&key).unwrap_or_default())
}

pub fn remember(dir: &Path, title: &str) {
    let path = dir.to_string_lossy().into_owned();
    let _ = change(|s| {
        s.recent.retain(|r| r.path != path);
        s.recent.insert(0, Recent { path, title: title.into(), at: crate::store::now() });
        s.recent.truncate(12);
    });
}

/// Real location of a file an agent wants to read. Links are followed before the check.
pub fn check(project: &Path, path: &Path) -> Result<PathBuf> {
    let real = project.join(path).canonicalize().map_err(|_| CoreError::new("not_found", format!("{} does not exist", path.display())))?;
    let roots = grant(project).roots;
    let inside = real.starts_with(project) || roots.iter().filter_map(|r| r.canonicalize().ok()).any(|r| real.starts_with(r));
    if inside {
        return Ok(real);
    }
    Err(CoreError::new("not_allowed", format!("{} is outside the project and the folders the user has allowed. Ask the user to import it or to allow its folder", path.display())))
}
