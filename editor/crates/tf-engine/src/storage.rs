// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! The one folder that holds everything the program keeps: projects, settings and cache. The person
//! chooses it. The only thing outside is one line of text at a fixed place, which names the folder.

use crate::store::{io, write_atomic, write_json};
use serde::Serialize;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use tf_core::*;

const MARK: &str = ".takefoundry";
const PROJECTS: &str = "Projects";
const CACHE: &str = "Cache";
const SETTINGS: &str = "Settings";

/// Where things are kept, and whether that place can be reached.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Place {
    /// Nobody has chosen a folder yet.
    Unset { suggestion: PathBuf },
    /// The folder is gone, usually because its disk is not connected.
    Missing { path: PathBuf },
    Ready { path: PathBuf },
}

fn var(k: &str) -> Option<PathBuf> {
    std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn user_home() -> PathBuf {
    var("HOME").or_else(|| var("USERPROFILE")).unwrap_or_else(std::env::temp_dir)
}

/// File with the path of the folder.
fn pointer() -> PathBuf {
    if let Some(p) = var("TAKEFOUNDRY_POINTER") {
        return p;
    }
    let base = if cfg!(target_os = "macos") {
        user_home().join("Library/Application Support")
    } else if cfg!(windows) {
        var("APPDATA").unwrap_or_else(user_home)
    } else {
        var("XDG_CONFIG_HOME").unwrap_or_else(|| user_home().join(".config"))
    };
    base.join("TakeFoundry").join("location.txt")
}

pub fn place() -> Place {
    // Scripts and tests name the folder directly.
    if let Some(path) = var("TAKEFOUNDRY_HOME") {
        let _ = fs::create_dir_all(&path);
        return Place::Ready { path: path.canonicalize().unwrap_or(path) };
    }
    let Some(path) = fs::read_to_string(pointer()).ok().map(|t| PathBuf::from(t.trim_end_matches(['\n', '\r']))).filter(|p| p.is_absolute()) else {
        let movies = user_home().join(if cfg!(target_os = "macos") { "Movies" } else { "Videos" });
        return Place::Unset { suggestion: if movies.is_dir() { movies } else { user_home() }.join("TakeFoundry") };
    };
    if path.join(MARK).is_file() { Place::Ready { path } } else { Place::Missing { path } }
}

pub fn root() -> Result<PathBuf> {
    match place() {
        Place::Ready { path } => Ok(path),
        Place::Unset { .. } => Err(CoreError::new("no_storage", "Choose the folder for projects, settings and cache first: in the window, or with takefoundry storage FOLDER")),
        Place::Missing { path } => Err(CoreError::new("storage_missing", format!("The folder {} cannot be reached. Connect its disk or choose another folder", path.display()))),
    }
}

fn part(name: &str) -> Result<PathBuf> {
    let dir = root()?.join(name);
    fs::create_dir_all(&dir).map_err(io(&format!("Cannot create {}", dir.display())))?;
    Ok(dir)
}
pub fn projects() -> Result<PathBuf> {
    part(PROJECTS)
}
pub fn cache() -> Result<PathBuf> {
    part(CACHE)
}
pub fn settings() -> Result<PathBuf> {
    part(SETTINGS)
}

/// Space on disk of everything below `path`. Links are not followed.
pub fn size(path: &Path) -> u64 {
    let Ok(m) = fs::symlink_metadata(path) else { return 0 };
    if m.is_dir() {
        return fs::read_dir(path).into_iter().flatten().flatten().map(|e| size(&e.path())).sum();
    }
    #[cfg(unix)]
    return std::os::unix::fs::MetadataExt::blocks(&m) * 512;
    #[cfg(not(unix))]
    m.len()
}

/// What the folder holds, in bytes, largest projects first.
pub fn usage() -> Value {
    let place = place();
    let mut v = json!(place);
    if let Place::Ready { path } = &place {
        let entries = fs::read_dir(path.join(PROJECTS)).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir());
        let mut list: Vec<(u64, PathBuf)> = entries.map(|p| (size(&p), p)).collect();
        list.sort_by_key(|p| std::cmp::Reverse(p.0));
        v["projects"] = json!(list.iter().map(|p| p.0).sum::<u64>());
        v["cache"] = json!(size(&path.join(CACHE)));
        v["settings"] = json!(size(&path.join(SETTINGS)));
        v["free"] = json!(fs4::available_space(path).unwrap_or(0));
        v["largest"] = list.iter().take(20).map(|(bytes, p)| json!({ "path": p, "bytes": bytes })).collect();
    }
    v
}

/// Deletes everything that can be made again from the footage.
pub fn clear_cache() -> Result<u64> {
    let dir = cache()?;
    let before = size(&dir);
    for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
        let _ = if e.path().is_dir() { fs::remove_dir_all(e.path()) } else { fs::remove_file(e.path()) };
    }
    Ok(before.saturating_sub(size(&dir)))
}

/// The folder that is used when a person points at `folder`: itself if it is empty or already ours,
/// otherwise a new one inside, so nothing mixes with other files.
pub fn target(folder: &Path) -> Result<PathBuf> {
    if !folder.is_absolute() {
        return Err(CoreError::invalid("Give the whole path of the folder"));
    }
    if !folder.exists() {
        let parent = folder.parent().filter(|p| p.is_dir()).ok_or_else(|| CoreError::new("not_found", format!("{} does not exist", folder.display())))?;
        return Ok(parent.canonicalize().map_err(io("Cannot open the folder"))?.join(folder.file_name().unwrap_or_default()));
    }
    let real = folder.canonicalize().map_err(io("Cannot open the folder"))?;
    if !real.is_dir() {
        return Err(CoreError::invalid(format!("{} is not a folder", real.display())));
    }
    let empty = fs::read_dir(&real).map_err(io("Cannot open the folder"))?.flatten().all(|e| e.file_name() == ".DS_Store");
    Ok(if real.join(MARK).is_file() || (empty && real.parent().is_some_and(|p| p.parent().is_some())) { real } else { real.join("TakeFoundry") })
}

/// Bytes copied so far, for a progress bar.
#[derive(Debug, Default)]
pub struct Moving {
    pub done: AtomicU64,
    pub total: AtomicU64,
}

fn copy_tree(from: &Path, to: &Path, moving: &Moving) -> std::io::Result<()> {
    let m = fs::symlink_metadata(from)?;
    if m.is_symlink() {
        #[cfg(unix)]
        std::os::unix::fs::symlink(fs::read_link(from)?, to)?;
        return Ok(());
    }
    if m.is_dir() {
        fs::create_dir_all(to)?;
        for e in fs::read_dir(from)? {
            let e = e?;
            copy_tree(&e.path(), &to.join(e.file_name()), moving)?;
        }
        return Ok(());
    }
    let n = fs::copy(from, to)?;
    if n != m.len() {
        return Err(std::io::Error::other(format!("{} was copied incompletely", from.display())));
    }
    fs::File::open(to)?.sync_all()?;
    moving.done.fetch_add(n, Relaxed);
    Ok(())
}

/// Moves one folder. Between disks the original goes only after the copy is complete.
fn relocate(from: &Path, to: &Path, moving: &Moving) -> Result<()> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    let part = to.with_file_name(format!(".{}.partial", to.file_name().unwrap_or_default().to_string_lossy()));
    let _ = fs::remove_dir_all(&part);
    let copied = copy_tree(from, &part, moving).and_then(|_| fs::rename(&part, to));
    if let Err(e) = copied {
        let _ = fs::remove_dir_all(&part);
        return Err(io(&format!("Cannot move {}", from.display()))(e));
    }
    fs::remove_dir_all(from).map_err(io(&format!("Everything was copied, but {} could not be removed", from.display())))
}

/// Path after a move of the folder it may lie in.
pub fn moved(path: &Path, from: &Path, to: &Path) -> PathBuf {
    path.strip_prefix(from).map_or(path.to_path_buf(), |rest| to.join(rest))
}

/// Uses `folder` from now on. Settings come along. With `bring` the projects of the old folder do too,
/// otherwise they stay where they are. The old cache is deleted.
pub fn choose(folder: &Path, bring: bool, moving: &Moving) -> Result<PathBuf> {
    if var("TAKEFOUNDRY_HOME").is_some() {
        return Err(CoreError::new("not_allowed", "The folder is set by TAKEFOUNDRY_HOME"));
    }
    let new = target(folder)?;
    let old = match place() {
        Place::Ready { path } if path == new => return Ok(new),
        Place::Ready { path } => Some(path),
        _ => None,
    };
    if let Some(o) = &old
        && [PROJECTS, CACHE, SETTINGS].iter().any(|n| new.starts_with(o.join(n)))
    {
        return Err(CoreError::invalid("The new folder lies inside the old one. Choose a folder outside"));
    }
    for name in [PROJECTS, CACHE, SETTINGS] {
        fs::create_dir_all(new.join(name)).map_err(io(&format!("Cannot create {}", new.join(name).display())))?;
    }
    write_atomic(&new.join(MARK), b"This folder belongs to TakeFoundry. Projects, settings and cache are all in here.\n", false)?;
    if let Some(old) = &old {
        let list: Vec<PathBuf> = if bring { fs::read_dir(old.join(PROJECTS)).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect() } else { vec![] };
        for p in &list {
            let to = new.join(PROJECTS).join(p.file_name().unwrap_or_default());
            if to.exists() {
                return Err(CoreError::new("file_exists", format!("{} already exists", to.display())));
            }
            crate::store::unused(p)?;
        }
        let total: u64 = list.iter().map(|p| size(p)).sum();
        moving.total.store(total, Relaxed);
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let disk = |p: &Path| fs::metadata(p).map_or(0, |m| m.dev());
            let free = fs4::available_space(&new).unwrap_or(u64::MAX);
            if disk(old) != disk(&new) && free < total + (64 << 20) {
                return Err(CoreError::new("disk_full", format!("The projects take {} MB, {} MB are free on the new disk", total >> 20, free >> 20)));
            }
        }
        let there = |p: &Path| new.join(PROJECTS).join(p.file_name().unwrap_or_default());
        for (i, p) in list.iter().enumerate() {
            if let Err(e) = relocate(p, &there(p), moving) {
                for back in list[..i].iter().rev() {
                    relocate(&there(back), back, moving)?;
                }
                return Err(e);
            }
        }
        let mut s = crate::access::load();
        if bring {
            s.moved(&old.join(PROJECTS), &new.join(PROJECTS));
        }
        write_json(&new.join(SETTINGS).join(crate::access::FILE), &s, true)?;
    }
    let at = pointer();
    fs::create_dir_all(at.parent().unwrap()).map_err(io("Cannot remember the folder"))?;
    write_atomic(&at, format!("{}\n", new.display()).as_bytes(), false)?;
    if let Some(old) = old {
        let _ = fs::remove_dir_all(old.join(CACHE));
        let _ = fs::remove_dir_all(old.join(SETTINGS));
        let _ = fs::remove_file(old.join(MARK));
        // These two only succeed when nothing is left inside.
        let _ = fs::remove_file(old.join(PROJECTS).join(".DS_Store"));
        let _ = fs::remove_dir(old.join(PROJECTS));
        let _ = fs::remove_file(old.join(".DS_Store"));
        let _ = fs::remove_dir(&old);
    }
    Ok(new)
}
