// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Reads technical metadata. Nothing in a file's metadata is ever treated as an instruction.

use crate::os;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use tf_core::*;

/// Files worth offering in a dialog.
pub const EXTENSIONS: [&str; 20] = [
    "mp4", "mov", "m4v", "wav", "mp3", "m4a", "aac", "flac", "aif", "aiff", "caf", "png", "jpg", "jpeg", "webp", "heic", "heif", "tif", "tiff", "avif",
];

pub struct Probed {
    pub kind: AssetKind,
    pub duration: Ticks,
    pub video: Option<VideoInfo>,
    pub audio: Option<AudioInfo>,
    pub fingerprint: Fingerprint,
}

/// Turns a failed file operation into an error that says what was attempted.
pub fn io(what: &str) -> impl Fn(std::io::Error) -> CoreError + use<> {
    let what = what.to_string();
    move |e| CoreError::new(if e.raw_os_error() == Some(28) { "disk_full" } else { "io_error" }, format!("{what}: {e}"))
}

/// Kind of a still picture by its content, never by its name.
pub fn still_format(path: &Path) -> Option<&'static str> {
    let mut head = [0u8; 12];
    File::open(path).ok()?.read_exact(&mut head).ok()?;
    match head {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("jpeg"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P'] => Some("webp"),
        [b'I', b'I', 42, 0, ..] | [b'M', b'M', 0, 42, ..] => Some("tiff"),
        [_, _, _, _, b'f', b't', b'y', b'p', brand @ ..] => match &brand {
            b"heic" | b"heix" | b"heim" | b"heis" | b"mif1" => Some("heic"),
            b"avif" => Some("avif"),
            _ => None,
        },
        _ => None,
    }
}

pub fn fingerprint(path: &Path) -> Result<Fingerprint> {
    const PART: u64 = 1 << 20;
    let mut f = File::open(path).map_err(io("Cannot open the file"))?;
    let size = f.metadata().map_err(io("Cannot read the file"))?.len();
    let mut hash = Sha256::new();
    hash.update(size.to_le_bytes());
    let mut read = |from: u64, len: u64| -> std::io::Result<()> {
        f.seek(SeekFrom::Start(from))?;
        let mut buf = vec![];
        (&mut f).take(len).read_to_end(&mut buf)?;
        hash.update(&buf);
        Ok(())
    };
    read(0, PART).and_then(|_| if size > PART { read(size.saturating_sub(PART).max(PART), PART) } else { Ok(()) }).map_err(io("Cannot read the file"))?;
    Ok(Fingerprint { size, sha256: hash.finalize().iter().map(|b| format!("{b:02x}")).collect() })
}

pub fn probe(path: &Path) -> Result<Probed> {
    if !path.is_file() {
        return Err(CoreError::new("media_offline", format!("There is no file at {}", path.display())));
    }
    let fingerprint = fingerprint(path)?;
    if let Some(format) = still_format(path) {
        let (width, height, alpha) = os::still_size(path)?;
        let video = VideoInfo { width, height, rate: Rate::new(1, 1), vfr: false, codec: format.into(), pix_fmt: String::new(), alpha, hdr: false };
        return Ok(Probed { kind: AssetKind::Image, duration: 0, video: Some(video), audio: None, fingerprint });
    }
    let os::Facts { kind, duration, video, audio } = os::probe(path)?;
    Ok(Probed { kind, duration, video, audio, fingerprint })
}
