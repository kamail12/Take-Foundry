// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Frames of the project's own films for a scene that shows them, exact to the frame and with the
//! same colours as on the timeline.

use std::sync::Arc;
use tf_core::*;
use tf_media::render::{Canvas, Options};
use tf_media::{Library, Renderer};

pub struct Footage {
    renderer: Renderer,
    /// One small project per film: the film alone on its timeline.
    films: Vec<Project>,
}

pub fn rate(a: &Asset) -> Rate {
    a.video.as_ref().filter(|_| a.kind == AssetKind::Video).map_or(Rate::new(1, 1), |v| v.rate)
}

pub fn frames(a: &Asset) -> i64 {
    if a.kind == AssetKind::Video { rate(a).frame_at(a.duration).max(1) } else { 1 }
}

impl Footage {
    pub fn open(assets: &[Asset]) -> Result<Self> {
        let films = assets
            .iter()
            .filter_map(|a| {
                let v = a.video.as_ref()?;
                let mut p = Project::new("p".into(), &a.id, v.width, v.height, rate(a));
                let clip = Clip::new("c1".into(), Content::Media { asset_id: a.id.clone() }, 0, rate(a).frame_start(frames(a)), 0);
                p.assets.push(a.clone());
                p.sequences[0].tracks[0].clips.push(clip);
                Some(p)
            })
            .collect();
        let nowhere = std::env::current_dir().unwrap_or_default();
        Ok(Self { renderer: Renderer::new(Arc::new(Library::new(nowhere.clone(), nowhere)?), 128, 0)?, films })
    }

    pub fn frame(&mut self, id: &str, n: i64, w: usize, h: usize) -> Result<Canvas> {
        let p = self.films.iter().find(|p| p.title == id).ok_or_else(|| CoreError::not_found("Asset", id))?;
        let seq = &p.sequences[0];
        self.renderer.frame(p, seq, seq.rate.frame_start(n), w, h, Options { strict: true })
    }
}
