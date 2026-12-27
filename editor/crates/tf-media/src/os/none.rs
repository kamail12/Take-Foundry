// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Systems whose own codecs are not connected yet. Editing works, opening and writing films does not.

use super::*;
use crate::frames::FrameIndex;
use std::path::Path;
use tf_core::Result;

fn missing<T>() -> Result<T> {
    Err(CoreError::new("unsupported_system", "TakeFoundry cannot read or write films on this system yet"))
}

pub fn probe(_: &Path) -> Result<Facts> {
    missing()
}
pub fn still(_: &Path, _: usize) -> Result<Still> {
    missing()
}
pub fn still_size(_: &Path) -> Result<(u32, u32, bool)> {
    missing()
}
pub fn contact_sheet(_: &Path, _: &crate::library::ThumbSheet) -> Result<Vec<u8>> {
    missing()
}
pub fn picture_file(_: usize, _: usize, _: &[u8], _: Option<f64>) -> Result<Vec<u8>> {
    missing()
}

/// Never exists here.
#[derive(Debug)]
enum Never {}

#[derive(Debug)]
pub struct Stream {
    never: Never,
    pub index: FrameIndex,
    pub pixel: Pixel,
    pub matrix: Matrix,
    pub transfer: Transfer,
    pub size: (usize, usize),
    pub orient: [f32; 4],
}
impl Stream {
    pub fn open(_: &Path) -> Result<Self> {
        missing()
    }
    pub fn read(&self, _: usize, _: Option<(usize, usize)>) -> Result<Reader> {
        match self.never {}
    }
}
pub struct Reader(Never);
impl Reader {
    #[allow(clippy::should_implement_trait)]
    pub fn read_next(&mut self) -> Result<Option<(Ticks, Surface)>> {
        match self.0 {}
    }
}
#[derive(Debug)]
pub struct Surface {
    never: Never,
    pub w: usize,
    pub h: usize,
    pub pixel: Pixel,
    pub premultiplied: bool,
}
impl Surface {
    pub fn new(_: Pixel, _: usize, _: usize) -> Result<Self> {
        missing()
    }
    pub fn bytes(&self) -> usize {
        match self.never {}
    }
    pub fn textures(&self, _: &wgpu::Device, _: bool) -> &[wgpu::Texture] {
        match self.never {}
    }
    pub fn with_bytes<T>(&self, _: impl FnOnce(&mut [(&mut [u8], usize)]) -> T) -> T {
        match self.never {}
    }
}
#[derive(Debug)]
pub struct SoundTrack(Never);
impl SoundTrack {
    pub fn open(_: &Path) -> Result<Self> {
        missing()
    }
    pub fn read(&self, _: i64) -> Result<SoundReader> {
        match self.0 {}
    }
}
#[derive(Debug)]
pub struct SoundReader(Never);
impl SoundReader {
    #[allow(clippy::should_implement_trait)]
    pub fn read_next(&mut self) -> Result<Option<(i64, Vec<f32>)>> {
        match self.0 {}
    }
}
pub struct Surfaces(Never);
impl Surfaces {
    #[allow(clippy::should_implement_trait)]
    pub fn next(&self) -> Result<Surface> {
        match self.0 {}
    }
}
pub fn hurry(_: bool) {}

pub struct Encoder(Never);
impl Encoder {
    pub fn create(_: &Path, _: Spec) -> Result<Self> {
        missing()
    }
    pub fn surface(&self) -> Result<Surface> {
        match self.0 {}
    }
    pub fn surfaces(&self) -> Surfaces {
        match self.0 {}
    }
    pub fn sound(&mut self, _: Vec<f32>) {
        match self.0 {}
    }
    pub fn sound_ends(&mut self) {
        match self.0 {}
    }
    pub fn picture(&mut self, _: &Surface, _: Ticks) -> Result<()> {
        match self.0 {}
    }
    pub fn looks_again(&self) -> bool {
        match self.0 {}
    }
    pub fn pass_ends(&mut self) -> Result<()> {
        match self.0 {}
    }
    pub fn asks(&mut self) -> Result<Option<Vec<(Ticks, Ticks)>>> {
        match self.0 {}
    }
    pub fn sound_waiting(&self) -> usize {
        match self.0 {}
    }
    pub fn finish(self, _: Ticks) -> Result<()> {
        match self.0 {}
    }
}
