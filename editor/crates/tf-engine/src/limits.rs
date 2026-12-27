// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! How large a film may be where people send it. From the services' own pages, read in December 2026.
//! They change without notice, so a size given by whoever asks always wins.

use schemars::JsonSchema;
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Place {
    /// 14 MB. Mailboxes take messages of 20 MB, and a file grows by a third on its way.
    Mail,
    /// 24 MB, for a letter from one Gmail or Outlook mailbox to another.
    Gmail,
    /// 16 MB.
    Whatsapp,
    /// 20 MB, more with a subscription.
    Discord,
    /// 512 MB and 140 s, more with a subscription.
    X,
    /// 300 MB and 15 minutes.
    Instagram,
    /// 4000 MB and 10 minutes.
    Tiktok,
    /// 4000 MB.
    Facebook,
}

pub struct Rules {
    pub name: &'static str,
    /// Millions of bytes. Some services count in units that are 5 % larger, so this fits either way.
    pub mb: f64,
    pub seconds: Option<f64>,
    /// Megabits per second.
    pub mbit: Option<f64>,
    pub fps: Option<f64>,
}

impl Place {
    pub fn rules(self) -> Rules {
        let r = |name, mb, seconds, mbit, fps| Rules { name, mb, seconds, mbit, fps };
        match self {
            Self::Mail => r("mail", 14.0, None, None, None),
            Self::Gmail => r("gmail", 24.0, None, None, None),
            Self::Whatsapp => r("whatsapp", 16.0, None, None, None),
            Self::Discord => r("discord", 20.0, None, None, None),
            Self::X => r("x", 512.0, Some(140.0), None, Some(60.0)),
            Self::Instagram => r("instagram", 300.0, Some(900.0), Some(25.0), Some(60.0)),
            Self::Tiktok => r("tiktok", 4000.0, Some(600.0), None, Some(60.0)),
            Self::Facebook => r("facebook", 4000.0, Some(241.0 * 60.0), None, Some(60.0)),
        }
    }
}
