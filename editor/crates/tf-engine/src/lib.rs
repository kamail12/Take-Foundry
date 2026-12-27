// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Everything between the editing core and its users: projects on disk, sessions, commands.

pub mod access;
pub mod client;
pub mod commands;
pub mod host;
mod http;
pub mod jobs;
pub mod legacy;
pub mod limits;
pub mod media;
pub mod picture;
pub mod previz;
pub mod scenes;
pub mod server;
pub mod session;
pub mod storage;
pub mod store;
pub mod view;

pub use commands::{Reply, dispatch};
pub use host::Host;
pub use session::{Caller, Session};
