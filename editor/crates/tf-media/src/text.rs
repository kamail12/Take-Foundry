// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Titles and captions. Shaped and rasterised here, so the preview shows exactly what is exported.

use crate::gpu::{Gpu, Tex};
use crate::os::Still;
use cosmic_text::{Align as Side, Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, Style, SwashCache, Weight, fontdb};
use std::collections::HashMap;
use std::sync::Arc;
use tf_core::ops::parse_color;
use tf_core::{Align, TextStyle};

const BUNDLED: [&[u8]; 4] = [
    include_bytes!("../fonts/IBMPlexSans-Regular.ttf"),
    include_bytes!("../fonts/IBMPlexSans-Bold.ttf"),
    include_bytes!("../fonts/IBMPlexSans-Italic.ttf"),
    include_bytes!("../fonts/IBMPlexSans-BoldItalic.ttf"),
];

/// Memory for finished text blocks.
const KEPT: usize = 64 << 20;
/// Marks letters that are not written yet. They take their place but leave no ink.
const HIDDEN: (u8, u8, u8) = (1, 2, 3);

pub struct Texts {
    fonts: FontSystem,
    glyphs: SwashCache,
    cache: HashMap<(String, u32, u32), (Arc<Tex>, u64)>,
    bytes: usize,
    clock: u64,
}

impl Default for Texts {
    fn default() -> Self {
        let mut db = fontdb::Database::new();
        for f in BUNDLED {
            db.load_font_data(f.to_vec());
        }
        db.load_system_fonts();
        Self { fonts: FontSystem::new_with_locale_and_db("en-US".into(), db), glyphs: SwashCache::new(), cache: HashMap::new(), bytes: 0, clock: 0 }
    }
}

impl Texts {
    pub fn families(&self) -> Vec<String> {
        let mut names: Vec<String> = self.fonts.db().faces().filter_map(|f| f.families.first().map(|n| n.0.clone())).collect();
        names.retain(|n| !n.starts_with('.'));
        names.sort();
        names.dedup();
        names
    }

    /// Text block as a tight picture for a canvas of this size. `reveal` is the part already written.
    #[allow(clippy::too_many_arguments)]
    pub fn sprite(&mut self, gpu: &Gpu, text: &str, style: &TextStyle, scale: f64, cw: u32, ch: u32, reveal: f64) -> Arc<Tex> {
        self.clock += 1;
        let written = (reveal * text.chars().count() as f64).ceil() as usize;
        let split = text.char_indices().nth(written).map_or(text.len(), |c| c.0);
        let key = (format!("{text}\u{0}{split}\u{0}{scale}\u{0}{}", serde_json::to_string(style).unwrap()), cw, ch);
        if let Some((s, used)) = self.cache.get_mut(&key) {
            *used = self.clock;
            return s.clone();
        }
        let p = self.render(text, split, style, scale, cw, ch);
        self.bytes += p.data.len();
        while self.bytes > KEPT && !self.cache.is_empty() {
            let oldest = self.cache.iter().min_by_key(|(_, v)| v.1).map(|(k, _)| k.clone()).unwrap();
            let gone = self.cache.remove(&oldest).unwrap().0;
            self.bytes -= gone.w * gone.h * 4;
        }
        let sprite = Arc::new(gpu.upload(p.w, p.h, &p.data));
        self.cache.insert(key, (sprite.clone(), self.clock));
        sprite
    }

    /// One line of white letters on nothing, `size` pixels high.
    pub fn line(&mut self, text: &str, size: f64) -> Still {
        let style = TextStyle { size: 1.0, max_width: 1.0, outline: String::new(), ..TextStyle::default() };
        self.render(text, text.len(), &style, 1.0, 8192, size as u32)
    }

    fn render(&mut self, text: &str, split: usize, style: &TextStyle, scale: f64, cw: u32, ch: u32) -> Still {
        let size = (style.size * scale * ch as f64).clamp(2.0, 2000.0) as f32;
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(size, size * 1.22));
        let wrap = (style.max_width * scale * cw as f64).max(size as f64) as f32;
        buffer.set_size(&mut self.fonts, Some(wrap), None);
        let attrs = Attrs::new()
            .family(Family::Name(&style.font))
            .weight(if style.bold { Weight::BOLD } else { Weight::NORMAL })
            .style(if style.italic { Style::Italic } else { Style::Normal });
        let side = match style.align {
            Align::Left => Side::Left,
            Align::Center => Side::Center,
            Align::Right => Side::Right,
        };
        let hidden = attrs.clone().color(Color::rgb(HIDDEN.0, HIDDEN.1, HIDDEN.2));
        let parts = [(&text[..split], attrs.clone()), (&text[split..], hidden)];
        buffer.set_rich_text(&mut self.fonts, parts.into_iter().filter(|p| !p.0.is_empty()), &attrs, Shaping::Advanced, Some(side));
        buffer.shape_until_scroll(&mut self.fonts, false);

        // Tight horizontal bounds of the laid out lines.
        let (mut x0, mut x1, mut y1) = (f32::MAX, 0f32, 0f32);
        for run in buffer.layout_runs() {
            if let (Some(a), Some(b)) = (run.glyphs.first(), run.glyphs.last()) {
                x0 = x0.min(a.x.min(b.x));
                x1 = x1.max((b.x + b.w).max(a.x + a.w));
            }
            y1 = y1.max(run.line_top + run.line_height);
        }
        if x1 <= x0 {
            return Still { w: 1, h: 1, data: vec![0; 4] };
        }
        let outline = parse_color(&style.outline).filter(|c| c[3] > 0 && style.outline_width > 0.0);
        let radius = outline.map_or(0.0, |_| (style.outline_width as f32 * size).max(1.0));
        let back = parse_color(&style.background).filter(|c| c[3] > 0);
        let pad = back.map_or(0.0, |_| size * 0.28).max(radius).ceil() as i32 + 1;
        let (w, h) = ((x1 - x0).ceil() as i32 + 2 * pad, y1.ceil() as i32 + 2 * pad);
        let (w, h) = (w.min(16384) as usize, h.min(16384) as usize);
        let (ox, oy) = (pad - x0.floor() as i32, pad);

        // Coverage first, then colour, so outline and fill share one mask.
        let mut mask = vec![0u8; w * h];
        let mut colour: Vec<Option<[u8; 3]>> = vec![];
        buffer.draw(&mut self.fonts, &mut self.glyphs, Color::rgb(255, 255, 255), |x, y, gw, gh, c| {
            if (c.r(), c.g(), c.b()) == HIDDEN {
                return;
            }
            for py in y..y + gh as i32 {
                for px in x..x + gw as i32 {
                    let (px, py) = (px + ox, py + oy);
                    if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < h {
                        let i = py as usize * w + px as usize;
                        mask[i] = mask[i].max(c.a());
                        // Emoji bring their own colours.
                        if (c.r(), c.g(), c.b()) != (255, 255, 255) {
                            if colour.is_empty() {
                                colour = vec![None; w * h];
                            }
                            colour[i] = Some([c.r(), c.g(), c.b()]);
                        }
                    }
                }
            }
        });
        let grown = if radius > 0.0 { dilate(&mask, w, h, radius) } else { vec![] };
        let fill = parse_color(&style.color).unwrap_or([255; 4]);
        let mut data = vec![0u8; w * h * 4];
        for (i, px) in data.chunks_exact_mut(4).enumerate() {
            let mut out = [0f32; 4];
            let mut put = |c: [u8; 4], cover: f32| {
                let a = c[3] as f32 / 255.0 * cover;
                for k in 0..3 {
                    out[k] = c[k] as f32 * a + out[k] * (1.0 - a);
                }
                out[3] = 255.0 * a + out[3] * (1.0 - a);
            };
            if let Some(c) = back {
                put(c, 1.0);
            }
            if let Some(c) = outline {
                put(c, grown[i] as f32 / 255.0);
            }
            if mask[i] > 0 {
                let own = colour.get(i).copied().flatten().map_or(fill, |c| [c[0], c[1], c[2], fill[3]]);
                put(own, mask[i] as f32 / 255.0);
            }
            px.copy_from_slice(&out.map(|v| v.round() as u8));
        }
        Still { w, h, data }
    }
}

/// Grows a coverage mask by a round brush with a soft edge.
fn dilate(mask: &[u8], w: usize, h: usize, radius: f32) -> Vec<u8> {
    use rayon::prelude::*;
    let r = radius.ceil() as i32;
    let brush: Vec<(i32, i32, f32)> = (-r..=r)
        .flat_map(|y| (-r..=r).map(move |x| (x, y, (radius + 0.5 - ((x * x + y * y) as f32).sqrt()).clamp(0.0, 1.0))))
        .filter(|b| b.2 > 0.0)
        .collect();
    let mut out = vec![0u8; w * h];
    out.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (x, o) in row.iter_mut().enumerate() {
            let mut best = 0f32;
            for (dx, dy, k) in &brush {
                let (sx, sy) = (x as i32 + dx, y as i32 + dy);
                if sx >= 0 && sy >= 0 && (sx as usize) < w && (sy as usize) < h {
                    best = best.max(mask[sy as usize * w + sx as usize] as f32 * k);
                    if best >= 254.5 {
                        break;
                    }
                }
            }
            *o = best.round() as u8;
        }
    });
    out
}
