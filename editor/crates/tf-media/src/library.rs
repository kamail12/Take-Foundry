// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Source files with everything derived from them. Only waveforms and thumbnails are kept on disk,
//! a few hundred kilobytes per film. Everything else is read from the source when it is needed.

use crate::audio::Sound;
use crate::os::{self, Stream};
use crate::probe::io;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use tf_core::*;

type Lazy<T> = Mutex<Option<T>>;

#[derive(Debug)]
pub struct Source {
    pub id: String,
    pub path: PathBuf,
    pub asset: Asset,
    cache: PathBuf,
    stream: Lazy<Arc<Stream>>,
    sound: Lazy<Arc<Sound>>,
    peaks: Lazy<Arc<Vec<u8>>>,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThumbSheet {
    pub count: u32,
    pub columns: u32,
    pub rows: u32,
    pub width: u32,
    pub height: u32,
    /// Ticks between neighbouring pictures.
    pub interval: Ticks,
}

#[derive(Debug)]
pub struct Library {
    cache: RwLock<PathBuf>,
    base: RwLock<PathBuf>,
    sources: Mutex<HashMap<String, Arc<Source>>>,
}

pub fn thumb_sheet(a: &Asset) -> Option<ThumbSheet> {
    let v = a.video.as_ref()?;
    let seconds = tf_core::time::to_seconds(a.duration);
    let count = if a.kind == AssetKind::Image { 1 } else { (seconds.ceil() as u32 * 2).clamp(1, 240) };
    let width = ((54.0 * v.width as f64 / v.height as f64 / 2.0).round() as u32 * 2).clamp(16, 240);
    let columns = count.min(20);
    Some(ThumbSheet { count, columns, rows: count.div_ceil(columns), width, height: 54, interval: a.duration / count as i64 })
}

impl Library {
    pub fn new(cache: PathBuf, base: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&cache).map_err(io("Cannot create the cache folder"))?;
        Ok(Self { cache: RwLock::new(cache), base: RwLock::new(base), sources: Mutex::default() })
    }
    pub fn set_base(&self, base: PathBuf) {
        *self.base.write().unwrap() = base;
        self.sources.lock().unwrap().clear();
    }
    /// Moves on to another cache folder.
    pub fn set_cache(&self, cache: PathBuf) -> Result<()> {
        std::fs::create_dir_all(&cache).map_err(io("Cannot create the cache folder"))?;
        *self.cache.write().unwrap() = cache;
        self.sources.lock().unwrap().clear();
        Ok(())
    }
    pub fn cache_dir(&self) -> PathBuf {
        self.cache.read().unwrap().clone()
    }
    pub fn resolve(&self, asset: &Asset) -> PathBuf {
        self.base.read().unwrap().join(&asset.path)
    }

    pub fn source(&self, asset: &Asset) -> Result<Arc<Source>> {
        let path = self.resolve(asset);
        if !path.is_file() {
            return Err(CoreError::new("media_offline", format!("{} is not at {}. Relink it", asset.name, path.display()))
                .with(serde_json::json!({ "assetId": asset.id })));
        }
        let mut map = self.sources.lock().unwrap();
        if let Some(s) = map.get(&asset.id).filter(|s| s.path == path && s.asset.fingerprint == asset.fingerprint) {
            return Ok(s.clone());
        }
        let source = Arc::new(Source {
            id: asset.id.clone(),
            path,
            asset: asset.clone(),
            cache: self.cache_dir(),
            stream: Mutex::default(),
            sound: Mutex::default(),
            peaks: Mutex::default(),
        });
        map.insert(asset.id.clone(), source.clone());
        Ok(source)
    }

    /// Sound of an asset, for the mixer.
    pub fn sound(&self, project: &Project, id: &str) -> Result<Arc<Sound>> {
        self.source(project.asset(id).ok_or_else(|| CoreError::not_found("Asset", id))?)?.sound()
    }

    /// Removes the oldest derived files once the cache grows past `max` bytes.
    pub fn prune(&self, max: u64) {
        let Ok(dir) = std::fs::read_dir(self.cache_dir()) else { return };
        let mut files: Vec<_> = dir
            .flatten()
            .filter_map(|e| e.metadata().ok().filter(|m| m.is_file()).map(|m| (m.modified().ok(), m.len(), e.path())))
            .collect();
        let mut total: u64 = files.iter().map(|f| f.1).sum();
        files.sort_by_key(|f| f.0);
        for (_, size, path) in files {
            if total <= max {
                break;
            }
            if std::fs::remove_file(path).is_ok() {
                total -= size;
            }
        }
    }
}

fn store(path: &Path, bytes: &[u8]) -> Result<()> {
    // Several processes may fill the same cache.
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = path.with_extension(format!("{}-{n}.partial", std::process::id()));
    std::fs::write(&tmp, bytes).and_then(|_| std::fs::rename(&tmp, path)).map_err(io("Cannot write to the cache"))
}

fn lazy<T: Clone>(slot: &Lazy<T>, make: impl FnOnce() -> Result<T>) -> Result<T> {
    let mut slot = slot.lock().unwrap();
    if let Some(v) = &*slot {
        return Ok(v.clone());
    }
    let v = make()?;
    *slot = Some(v.clone());
    Ok(v)
}

impl Source {
    /// Same for the same content, different after a relink.
    pub fn key(&self) -> String {
        format!("{}{}", self.id, self.asset.fingerprint.sha256)
    }

    fn cached(&self, ext: &str) -> PathBuf {
        let key = &self.asset.fingerprint.sha256;
        self.cache.join(format!("{}.{ext}", &key[..key.len().min(32)]))
    }

    pub fn stream(&self) -> Result<Arc<Stream>> {
        lazy(&self.stream, || {
            if self.asset.kind != AssetKind::Video {
                return Err(CoreError::invalid(format!("{} is not a film", self.asset.name)));
            }
            Stream::open(&self.path).map(Arc::new)
        })
    }

    pub fn sound(&self) -> Result<Arc<Sound>> {
        lazy(&self.sound, || {
            if self.asset.audio.is_none() {
                return Err(CoreError::invalid(format!("{} has no sound", self.asset.name)));
            }
            Sound::open(&self.path).map(Arc::new)
        })
    }

    pub fn peaks(&self) -> Result<Arc<Vec<u8>>> {
        lazy(&self.peaks, || {
            let file = self.cached("peaks");
            if let Ok(b) = std::fs::read(&file) {
                return Ok(Arc::new(b));
            }
            let peaks = self.sound()?.peaks(tf_core::time::to_seconds(self.asset.duration), &|| false)?;
            store(&file, &peaks)?;
            Ok(Arc::new(peaks))
        })
    }

    /// JPEG with all thumbnails of the asset.
    pub fn thumbs(&self) -> Result<Vec<u8>> {
        let sheet = thumb_sheet(&self.asset).ok_or_else(|| CoreError::invalid("No picture"))?;
        let file = self.cached("thumbs.jpg");
        if let Ok(b) = std::fs::read(&file) {
            return Ok(b);
        }
        let out = if self.asset.kind == AssetKind::Image {
            let p = os::still(&self.path, sheet.width.max(sheet.height) as usize)?;
            os::picture_file(p.w, p.h, &p.data, Some(0.7))?
        } else {
            os::contact_sheet(&self.path, &sheet)?
        };
        store(&file, &out)?;
        Ok(out)
    }

    /// Prepares what the time line shows. The caller runs it on a worker thread.
    pub fn prepare(&self) -> Result<()> {
        if self.asset.kind == AssetKind::Video {
            self.stream()?;
        }
        if self.asset.video.is_some() {
            self.thumbs()?;
        }
        if self.asset.audio.is_some() {
            self.peaks()?;
        }
        Ok(())
    }
}
