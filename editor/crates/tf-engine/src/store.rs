// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! A project folder on disk. Every write goes to a temporary file first and is then renamed, so a
//! crash or a full disk leaves the previous document intact.

use fs4::fs_std::FileExt;
use serde::{Serialize, de::DeserializeOwned};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tf_core::*;
pub use tf_media::probe::io;

pub const DOCUMENT: &str = "project.json";
const AUTOSAVE: &str = "autosave.json";
const HISTORY: &str = "history.jsonl";
const BACKUPS: usize = 10;

pub fn write_atomic(path: &Path, bytes: &[u8], private: bool) -> Result<()> {
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let write = || -> std::io::Result<()> {
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        if private {
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        }
        let _ = private;
        let mut f = options.open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        fs::rename(&tmp, path)
    };
    write().map_err(|e| {
        let _ = fs::remove_file(&tmp);
        io(&format!("Cannot write {}", path.display()))(e)
    })
}

pub fn write_json<T: Serialize>(path: &Path, value: &T, private: bool) -> Result<()> {
    let mut bytes = serde_json::to_vec_pretty(value).map_err(|e| CoreError::new("io_error", e.to_string()))?;
    bytes.push(b'\n');
    write_atomic(path, &bytes, private)
}

pub fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// RFC 3339 in UTC, whole seconds.
pub fn now() -> String {
    stamp(std::time::SystemTime::now())
}

pub fn stamp(at: std::time::SystemTime) -> String {
    let s = at.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64;
    let (days, rest) = (s.div_euclid(86400), s.rem_euclid(86400));
    // Civil date from day count, proleptic Gregorian.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest / 60 % 60, rest % 60)
}

pub fn random_hex(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    getrandom::fill(&mut b).expect("the system provides randomness");
    b.iter().map(|b| format!("{b:02x}")).collect()
}

pub struct Store {
    pub dir: PathBuf,
    lock: File,
    writing: Mutex<()>,
}

pub struct Opened {
    pub store: Store,
    pub project: Project,
    /// Revision of the last explicit save.
    pub saved: u64,
    /// The autosave was newer than the saved document and has been used.
    pub recovered: bool,
}

fn parse(path: &Path) -> Result<Project> {
    let bytes = fs::read(path).map_err(io(&format!("Cannot open {}", path.display())))?;
    let bad = |e: String| CoreError::new("bad_project", format!("{} is not a readable project: {e}", path.display()));
    let v: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| bad(e.to_string()))?;
    if v["schema"] != SCHEMA {
        return Err(bad("it has a different format".into()));
    }
    match v["schemaVersion"].as_u64() {
        Some(n) if n == SCHEMA_VERSION as u64 => {}
        Some(n) if n > SCHEMA_VERSION as u64 => {
            return Err(CoreError::new("newer_version", format!("This project was saved by a newer version (format {n}). Update the application")));
        }
        _ => return Err(bad("unknown format version".into())),
    }
    let p: Project = serde_json::from_value(v).map_err(|e| bad(e.to_string()))?;
    tf_core::validate::validate(&p).map_err(|e| bad(e.message))?;
    Ok(p)
}

/// Fails while a program has the project in `dir` open.
pub fn unused(dir: &Path) -> Result<()> {
    if dir.join(DOCUMENT).is_file() { Store::locked(dir).map(drop) } else { Ok(()) }
}

impl Store {
    fn locked(dir: &Path) -> Result<File> {
        let lock = File::options().create(true).append(true).open(dir.join(".lock")).map_err(io("Cannot open the project folder"))?;
        match lock.try_lock_exclusive() {
            Ok(false) => Err(CoreError::new("project_in_use", "This project is open in another TakeFoundry process")),
            // Some network disks cannot lock files. That is no reason to refuse the project.
            _ => Ok(lock),
        }
    }

    pub fn create(dir: &Path, project: &Project) -> Result<Store> {
        if dir.join(DOCUMENT).exists() {
            return Err(CoreError::new("file_exists", format!("{} already holds a project", dir.display())));
        }
        fs::create_dir_all(dir).map_err(io("Cannot create the project folder"))?;
        let dir = dir.canonicalize().map_err(io("Cannot open the project folder"))?;
        let lock = Self::locked(&dir)?;
        write_json(&dir.join(DOCUMENT), project, false)?;
        Ok(Store { dir, lock, writing: Mutex::default() })
    }

    pub fn open(dir: &Path) -> Result<Opened> {
        // The document itself may be given instead of its folder.
        let dir = if dir.is_file() { dir.parent().unwrap_or(dir) } else { dir };
        let dir = dir.canonicalize().map_err(io(&format!("Cannot open {}", dir.display())))?;
        if !dir.join(DOCUMENT).is_file() {
            return Err(CoreError::new("not_found", format!("{} is not a TakeFoundry project", dir.display())));
        }
        let store = Store { lock: Self::locked(&dir)?, dir, writing: Mutex::default() };
        let saved = parse(&store.dir.join(DOCUMENT));
        let auto = parse(&store.dir.join(AUTOSAVE)).ok();
        match (saved, auto) {
            (Ok(p), Some(a)) if a.id == p.id && a.revision > p.revision => Ok(Opened { store, saved: p.revision, project: a, recovered: true }),
            (Ok(p), _) => Ok(Opened { store, saved: p.revision, project: p, recovered: false }),
            // A damaged document must not hide a healthy autosave.
            (Err(_), Some(a)) => Ok(Opened { store, saved: 0, project: a, recovered: true }),
            (Err(e), None) => Err(e),
        }
    }

    pub fn save(&self, p: &Project) -> Result<()> {
        let _one = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let document = self.dir.join(DOCUMENT);
        if let Some(old) = read_json::<serde_json::Value>(&document).and_then(|v| v["revision"].as_u64()).filter(|r| *r != p.revision) {
            let folder = self.dir.join("backups");
            fs::create_dir_all(&folder).map_err(io("Cannot create the backup folder"))?;
            let _ = fs::copy(&document, folder.join(format!("project-{old:08}.json")));
            let mut kept: Vec<PathBuf> = fs::read_dir(&folder).into_iter().flatten().flatten().map(|e| e.path()).collect();
            kept.sort();
            for extra in kept.iter().rev().skip(BACKUPS) {
                let _ = fs::remove_file(extra);
            }
        }
        write_json(&document, p, false)?;
        let _ = fs::remove_file(self.dir.join(AUTOSAVE));
        Ok(())
    }

    pub fn autosave(&self, p: &Project) -> Result<()> {
        let _one = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        write_json(&self.dir.join(AUTOSAVE), p, false)
    }

    /// Appends one line per change. The log is for people and audits, the document never depends on it.
    pub fn log(&self, entry: &serde_json::Value) {
        if let Ok(mut f) = File::options().create(true).append(true).open(self.dir.join(HISTORY)) {
            let _ = writeln!(f, "{entry}");
        }
    }
}

impl Store {
    /// Lets another process open the project.
    pub fn release(&self) {
        let _one = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let _ = FileExt::unlock(&self.lock);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn clock_text_is_rfc3339() {
        let now = super::now();
        assert!(now.len() == 20 && now.starts_with("20") && now.ends_with('Z'), "{now}");
    }
}
