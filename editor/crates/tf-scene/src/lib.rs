// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Scenes written as code. An agent writes a small web page or a module that draws one moment;
//! the web view of the operating system draws it frame by frame, without a window, a network or a
//! clock of its own, and every picture goes straight to the encoder.
//!
//! The work happens in a second process of the same program. A scene that hangs or crashes ends
//! there and never takes the editor along.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use tf_core::*;
use tf_media::os::{Codec, Quality};

#[cfg(target_os = "macos")]
mod footage;
#[cfg(target_os = "macos")]
mod mac;

/// Everything the second process needs, on one line of its standard input.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Order {
    /// Folder of the scene. Nothing outside of it can be read, except `footage`.
    pub folder: PathBuf,
    /// `index.html` for a page, any other name for a module that draws on a canvas.
    pub entry: String,
    pub width: usize,
    pub height: usize,
    pub rate: Rate,
    pub frames: i64,
    pub params: Value,
    /// Films and pictures of the project the scene may show, with full paths.
    pub footage: Vec<Asset>,
    pub make: Make,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Make {
    #[serde(rename_all = "camelCase")]
    Film { out: PathBuf, codec: Codec, quality: Quality, bitrate: Option<f64> },
    /// A few frames to look at, no wider or higher than `side`.
    Stills { at: Vec<i64>, side: usize },
}

/// What the second process says, one JSON object per line.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Said {
    /// Something the scene wrote to its console.
    Log(String),
    /// Frames finished so far.
    Done(i64),
    /// RGBA in base64.
    #[serde(rename_all = "camelCase")]
    Still { frame: i64, width: usize, height: usize, data: String },
    #[serde(rename_all = "camelCase")]
    Failed {
        code: String,
        message: String,
        /// File, line and column in the scene.
        #[serde(default)]
        place: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Finished {
        frames: i64,
        /// Position, direction and view angle for every frame, if the scene told them.
        #[serde(default)]
        camera: Vec<Value>,
    },
}

/// Files that come with the program: `/three/three.module.js` and the rest.
static VENDOR: &[(&str, &[u8])] = &include!(concat!(env!("OUT_DIR"), "/vendor.rs"));

/// Building blocks for rough films, imported as `previz`.
const PREVIZ: &str = include_str!("page/previz.js");

pub fn vendor(path: &str) -> Option<&'static [u8]> {
    if path == "/takefoundry/previz.js" {
        return Some(PREVIZ.as_bytes());
    }
    VENDOR.iter().find(|(name, _)| *name == path).map(|(_, bytes)| *bytes)
}

/// Names under `three/addons/` that a scene can import.
pub fn addons() -> impl Iterator<Item = &'static str> {
    VENDOR.iter().filter_map(|(name, _)| name.strip_prefix("/three/addons/"))
}

pub fn three_version() -> &'static str {
    vendor("/three/VERSION").and_then(|v| std::str::from_utf8(v).ok()).unwrap_or_default().trim()
}

pub fn base64(bytes: &[u8]) -> String {
    const SET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { SET[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

fn say(what: &Said) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{}", json!(what));
    let _ = out.flush();
}

/// Mime type by file name. Modules only run with the right one.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn mime(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase().as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "gltf" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "wasm" => "application/wasm",
        "txt" | "glsl" | "vert" | "frag" | "wgsl" | "csv" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// The second process: reads an order, draws, reports and ends.
pub fn work() -> ! {
    let mut line = String::new();
    let order = std::io::stdin().read_line(&mut line).map_err(|e| CoreError::invalid(e.to_string())).and_then(|_| serde_json::from_str::<Order>(&line).map_err(|e| CoreError::invalid(format!("Cannot read the order: {e}"))));
    match order {
        Ok(order) => run(order),
        Err(e) => {
            say(&Said::Failed { code: e.code.into(), message: e.message, place: None });
            std::process::exit(1)
        }
    }
}

#[cfg(target_os = "macos")]
fn run(order: Order) -> ! {
    mac::run(order)
}

#[cfg(not(target_os = "macos"))]
fn run(_: Order) -> ! {
    let message = "Scenes from code work on macOS for now";
    say(&Said::Failed { code: "unsupported_system".into(), message: message.into(), place: None });
    std::process::exit(1)
}
