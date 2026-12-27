// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Memory for pictures, borrowed from the system for as long as a picture lives. The usual allocator
//! keeps large blocks after they are freed, on macOS for good: hundreds of megabytes after an export.

use memmap2::MmapMut;
use std::ops::{Deref, DerefMut};

#[derive(Debug)]
pub struct Pixels(MmapMut);

impl Pixels {
    /// All zero. Parts that are never written cost nothing.
    pub fn zeroed(len: usize) -> Self {
        Self(MmapMut::map_anon(len.max(1)).expect("memory for a picture"))
    }
}

impl Deref for Pixels {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.0
    }
}
impl DerefMut for Pixels {
    fn deref_mut(&mut self) -> &mut [u8] {
        &mut self.0
    }
}
impl Clone for Pixels {
    fn clone(&self) -> Self {
        Self::from(&self[..])
    }
}
impl From<&[u8]> for Pixels {
    fn from(bytes: &[u8]) -> Self {
        let mut p = Self::zeroed(bytes.len());
        p[..bytes.len()].copy_from_slice(bytes);
        p
    }
}
impl PartialEq for Pixels {
    fn eq(&self, other: &Self) -> bool {
        self[..] == other[..]
    }
}
