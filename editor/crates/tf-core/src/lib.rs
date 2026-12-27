// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Pure editing core: the same functions run for the desktop UI, the CLI and MCP agents.

pub mod annotate;
pub mod captions;
pub mod diff;
pub mod error;
pub mod eval;
pub mod geometry;
pub mod model;
pub mod motion;
pub mod ops;
pub mod presets;
pub mod time;
pub mod validate;

pub use error::{CoreError, Result};
pub use model::*;
pub use motion::*;
pub use time::{Rate, TICKS_PER_SECOND, Ticks, TimeArg};
