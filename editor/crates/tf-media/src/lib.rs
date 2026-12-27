// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Media layer. One evaluator, one compositor and one mixer serve preview, stills and export.
//! Films are read and written by the codecs of the operating system.

pub mod audio;
pub mod export;
pub mod film;
pub mod frames;
pub mod gpu;
pub mod library;
pub mod made;
pub mod os;
pub mod pixels;
pub mod playback;
pub mod probe;
pub mod render;
#[doc(hidden)]
pub mod sample;
pub mod sound;
pub mod text;

pub use library::{Library, Source};
pub use render::Renderer;
