// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Invariants checked after every batch and whenever a file is opened.

use crate::error::{CoreError, Result};
use crate::model::*;
use std::collections::HashSet;

fn broken(message: String) -> CoreError {
    CoreError::new("invalid_project", message)
}

/// Longest source part a clip may use. None when the content has no length.
pub fn source_limit(p: &Project, clip: &Clip) -> Option<i64> {
    let asset = p.asset(clip.asset_id()?)?;
    (asset.kind != AssetKind::Image).then_some(asset.duration)
}

pub fn validate(p: &Project) -> Result<()> {
    if p.schema != SCHEMA {
        return Err(broken("Not a TakeFoundry project".into()));
    }
    if p.schema_version > SCHEMA_VERSION {
        return Err(CoreError::new("newer_version", format!("This project uses format {}. This build reads up to {SCHEMA_VERSION}.", p.schema_version)));
    }
    if p.sequence(&p.active_sequence).is_none() {
        return Err(broken("The active sequence is missing".into()));
    }
    let mut ids = HashSet::new();
    let mut unique = |id: &str| match ids.insert(id.to_string()) {
        true => Ok(()),
        false => Err(broken(format!("Duplicate id {id}"))),
    };
    for a in &p.assets {
        unique(&a.id)?;
    }
    for n in &p.annotations {
        unique(&n.id)?;
    }
    for seq in &p.sequences {
        unique(&seq.id)?;
        if !seq.rate.is_exact() {
            return Err(broken(format!("Unsupported frame rate {}/{}", seq.rate.num, seq.rate.den)));
        }
        if !(16..=8192).contains(&seq.width) || !(16..=8192).contains(&seq.height) || seq.width % 2 + seq.height % 2 != 0 {
            return Err(broken(format!("Canvas {}x{} must be even and between 16 and 8192", seq.width, seq.height)));
        }
        let frame = seq.rate.frame_ticks();
        for track in &seq.tracks {
            unique(&track.id)?;
            let mut cursor = 0;
            for c in &track.clips {
                unique(&c.id)?;
                if c.start < cursor {
                    return Err(broken(format!("Clip {} overlaps its neighbour or starts before zero", c.id)));
                }
                if c.duration < frame || c.start % frame != 0 || c.duration % frame != 0 {
                    return Err(broken(format!("Clip {} is off the frame grid", c.id)));
                }
                if let Some(id) = c.asset_id() {
                    let asset = p.asset(id).ok_or_else(|| broken(format!("Clip {} uses missing asset {id}", c.id)))?;
                    let fits = match track.kind {
                        TrackKind::Video => asset.video.is_some(),
                        TrackKind::Audio => asset.audio.is_some(),
                    };
                    if !fits {
                        return Err(broken(format!("Asset {id} cannot play on track {}", track.name)));
                    }
                } else if track.kind == TrackKind::Audio {
                    return Err(broken(format!("Clip {} has no sound and is on an audio track", c.id)));
                }
                if !(0.0..=100.0).contains(&c.speed) || c.speed > 0.0 && c.speed < 0.01 {
                    return Err(broken(format!("Clip {} has speed {}", c.id, c.speed)));
                }
                if c.motion.iter().any(|m| m.keys.is_empty() || m.keys.windows(2).any(|k| k[0].at >= k[1].at) || m.keys.iter().any(|k| !k.value.is_finite())) {
                    return Err(broken(format!("Clip {} has keyframes out of order", c.id)));
                }
                // Rounding a length to whole frames may reach up to half a frame past the end.
                if let Some(limit) = source_limit(p, c).filter(|l| c.source_in < 0 || c.source_out() > l + (frame as f64 * c.speed.max(1.0)) as i64 / 2) {
                    return Err(broken(format!("Clip {} reads past the end of its source ({limit} ticks)", c.id)));
                }
                cursor = c.end();
            }
        }
        for c in &seq.captions {
            unique(&c.id)?;
            if c.start < 0 || c.end <= c.start {
                return Err(broken(format!("Caption {} has no length", c.id)));
            }
        }
    }
    Ok(())
}
