// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! The codecs that come with the operating system. Everything above this module is the same everywhere.

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::*;
#[cfg(not(target_os = "macos"))]
mod none;
#[cfg(not(target_os = "macos"))]
pub use none::*;

use serde::{Deserialize, Serialize};
use tf_core::{AssetKind, AudioInfo, CoreError, Rate, Ticks, VideoInfo};

/// What a file holds.
pub struct Facts {
    pub kind: AssetKind,
    pub duration: Ticks,
    pub video: Option<VideoInfo>,
    pub audio: Option<AudioInfo>,
}

/// Memory layout of a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pixel {
    /// 8 bits, luma and half-size colour, video range.
    Nv12,
    /// The same with 10 bits.
    P010,
    /// 8 bits with transparency.
    Bgra,
    /// Half floats with transparency.
    Half,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Matrix {
    Bt601,
    Bt709,
    Bt2020,
}

/// How numbers turn into light.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transfer {
    Sdr,
    Hlg,
    Pq,
}

/// A still picture, RGBA with premultiplied alpha.
pub struct Still {
    pub w: usize,
    pub h: usize,
    pub data: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Codec {
    /// Plays everywhere.
    #[default]
    H264,
    /// Half the size at the same quality.
    Hevc,
    /// HEVC with 10 bits per colour.
    Hevc10,
    /// HEVC with transparency. A fraction of the size of ProRes.
    HevcAlpha,
    /// For further editing. Large files.
    ProRes422,
    /// ProRes with transparency.
    ProRes4444,
}

impl Codec {
    pub fn extension(self) -> &'static str {
        if matches!(self, Self::HevcAlpha | Self::ProRes422 | Self::ProRes4444) { "mov" } else { "mp4" }
    }
    pub fn transparent(self) -> bool {
        matches!(self, Self::HevcAlpha | Self::ProRes4444)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::H264 => "H.264",
            Self::Hevc => "HEVC",
            Self::Hevc10 => "HEVC 10-bit",
            Self::HevcAlpha => "HEVC with transparency",
            Self::ProRes422 => "ProRes 422",
            Self::ProRes4444 => "ProRes 4444",
        }
    }
    /// Pictures the encoder takes.
    pub fn pixel(self) -> Pixel {
        match self {
            Self::H264 | Self::Hevc => Pixel::Nv12,
            Self::Hevc10 => Pixel::P010,
            Self::HevcAlpha => Pixel::Bgra,
            Self::ProRes422 | Self::ProRes4444 => Pixel::Half,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Quality {
    Draft,
    #[default]
    Standard,
    High,
}

/// A film to write.
#[derive(Clone, Copy, Debug)]
pub struct Spec {
    pub codec: Codec,
    pub width: usize,
    pub height: usize,
    pub rate: Rate,
    pub quality: Quality,
    /// Megabits per second instead of a constant quality.
    pub bitrate: Option<f64>,
    pub sound: bool,
    /// The file has a size to keep to. The encoder looks at the film more than once and gives the bits
    /// to the pictures that need them. Its table of contents goes to the front, as upload sites like it.
    pub careful: bool,
}

impl Spec {
    /// Bits per second for compressed sound. Next to a very small picture it takes less.
    pub fn sound_bits(&self) -> u32 {
        match self.bitrate.filter(|_| self.careful) {
            Some(b) if b < 0.25 => 64_000,
            Some(b) if b < 0.8 => 96_000,
            Some(b) if b < 2.0 => 128_000,
            Some(_) => 192_000,
            _ if self.quality == Quality::High => 256_000,
            _ => 192_000,
        }
    }
    /// Bits per second to expect at this quality.
    pub fn bits(&self) -> f64 {
        if let Some(b) = self.bitrate {
            return b * 1e6;
        }
        let fps = self.rate.as_f64();
        let pixels = (self.width * self.height) as f64;
        if self.codec.pixel() == Pixel::Half {
            return pixels * fps * if self.codec == Codec::ProRes422 { 2.4 } else { 5.5 };
        }
        // High frame rates need less than proportionally more.
        let effective = fps.min(30.0) + (fps - 30.0).max(0.0) * 0.5;
        let per_pixel = match self.quality {
            Quality::Draft => 0.08,
            Quality::Standard => 0.2,
            Quality::High => 0.35,
        };
        pixels
            * effective
            * per_pixel
            * match self.codec {
                Codec::H264 => 1.0,
                Codec::HevcAlpha => 0.9,
                _ => 0.6,
            }
    }
}

pub(crate) fn unreadable(name: &str) -> CoreError {
    CoreError::new("unreadable_media", format!("{name} cannot be read. MP4, MOV, M4V, WAV, MP3, M4A, FLAC, AIFF, PNG, JPEG, HEIC and WebP work"))
}
