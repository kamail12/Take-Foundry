// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! A film from raw pictures: what a code scene draws or another program hands over. Pictures go
//! straight to the encoder one by one, nothing is collected in memory or on the disk.

use crate::os::{Encoder, Pixel, Spec, Stream, Surface};
use crate::probe::io;
use rayon::prelude::*;
use std::path::{Path, PathBuf};
use tf_core::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    #[default]
    Rgba,
    Bgra,
    /// Three bytes per point.
    Rgb,
}

/// How the bytes of a picture are laid out: sRGB, 8 bits, rows without padding.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    pub order: Order,
    /// The first row is the bottom one, the way graphics libraries keep it.
    pub upside_down: bool,
    /// Colours are not multiplied by alpha yet.
    pub straight: bool,
}

impl Layout {
    pub fn bytes(&self) -> usize {
        if self.order == Order::Rgb { 3 } else { 4 }
    }
}

pub struct Film {
    encoder: Encoder,
    spec: Spec,
    frames: i64,
    part: Part,
    out: PathBuf,
}

/// The unfinished file. Goes away unless it is renamed.
struct Part(PathBuf);
impl Drop for Part {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

impl Film {
    /// `out` appears when the film is complete and must not exist yet.
    pub fn create(out: &Path, spec: Spec) -> Result<Self> {
        if !spec.width.is_multiple_of(2) || !spec.height.is_multiple_of(2) || spec.width < 16 || spec.height < 16 {
            return Err(CoreError::invalid(format!("A film cannot be {}x{}. Width and height are even and at least 16", spec.width, spec.height)));
        }
        if out.exists() {
            return Err(CoreError::new("file_exists", format!("{} already exists", out.display())));
        }
        let dir = out.parent().ok_or_else(|| CoreError::invalid("The film needs a folder"))?;
        std::fs::create_dir_all(dir).map_err(io("Cannot create the folder"))?;
        let name = out.file_stem().unwrap_or_default().to_string_lossy();
        let part = Part(dir.join(format!(".{name}-{}.partial.{}", std::process::id(), spec.codec.extension())));
        let _ = std::fs::remove_file(&part.0);
        let spec = Spec { sound: false, ..spec };
        Ok(Self { encoder: Encoder::create(&part.0, spec)?, spec, frames: 0, part, out: out.into() })
    }

    pub fn frames(&self) -> i64 {
        self.frames
    }

    /// Bytes in one picture.
    pub fn size(&self, layout: Layout) -> usize {
        self.spec.width * self.spec.height * layout.bytes()
    }

    pub fn frame(&mut self, bytes: &[u8], layout: Layout) -> Result<()> {
        let want = self.size(layout);
        if bytes.len() != want {
            return Err(CoreError::invalid(format!("Picture {} has {} bytes instead of {want}", self.frames, bytes.len())));
        }
        let s = self.encoder.surface()?;
        fill(&s, bytes, layout);
        self.encoder.picture(&s, self.spec.rate.frame_start(self.frames))?;
        self.frames += 1;
        Ok(())
    }

    /// Completes the file, reads it back and gives it its name.
    pub fn finish(self) -> Result<PathBuf> {
        let Self { encoder, spec, frames, part, out } = self;
        if frames == 0 {
            return Err(CoreError::new("empty_range", "There is not a single picture"));
        }
        encoder.finish(spec.rate.frame_start(frames))?;
        let found = Stream::open(&part.0)?.index.pts.len() as i64;
        if found != frames {
            return Err(CoreError::new("verification_failed", format!("The file has {found} frames instead of {frames}")));
        }
        std::fs::rename(&part.0, &out).map_err(io("Cannot finish the file"))?;
        Ok(out)
    }
}

/// Converts one picture into the memory of the encoder.
fn fill(s: &Surface, bytes: &[u8], layout: Layout) {
    let (w, h, n) = (s.w, s.h, layout.bytes());
    let row = |y: usize| {
        let y = if layout.upside_down { h - 1 - y } else { y };
        &bytes[y * w * n..][..w * n]
    };
    let (r, b) = if layout.order == Order::Bgra { (2, 0) } else { (0, 2) };
    let ready = move |p: &[u8]| {
        let alpha = if n == 4 { p[3] } else { 255 };
        let part = |v: u8| if layout.straight { ((v as u32 * alpha as u32 + 127) / 255) as u8 } else { v };
        [part(p[r]), part(p[1]), part(p[b]), alpha]
    };
    s.with_bytes(|planes| match s.pixel {
        Pixel::Bgra => {
            let (to, stride) = (&mut *planes[0].0, planes[0].1);
            to.par_chunks_mut(stride).take(h).enumerate().for_each(|(y, line)| {
                for (p, q) in row(y).chunks_exact(n).zip(line.chunks_exact_mut(4)) {
                    let c = ready(p);
                    q.copy_from_slice(&[c[2], c[1], c[0], c[3]]);
                }
            });
        }
        Pixel::Half => {
            let (to, stride) = (&mut *planes[0].0, planes[0].1);
            let half: Vec<[u8; 2]> = (0..=255u8).map(|v| small_float(v as f32 / 255.0).to_le_bytes()).collect();
            to.par_chunks_mut(stride).take(h).enumerate().for_each(|(y, line)| {
                for (p, q) in row(y).chunks_exact(n).zip(line.chunks_exact_mut(8)) {
                    for (v, out) in ready(p).into_iter().zip(q.chunks_exact_mut(2)) {
                        out.copy_from_slice(&half[v as usize]);
                    }
                }
            });
        }
        Pixel::Nv12 | Pixel::P010 => {
            let deep = s.pixel == Pixel::P010;
            let (first, second) = planes.split_at_mut(1);
            let ((luma, ls), (colour, cs)) = (&mut first[0], &mut second[0]);
            let (ls, cs) = (*ls, *cs);
            luma.par_chunks_mut(ls * 2).zip(colour.par_chunks_mut(cs)).take(h / 2).enumerate().for_each(|(pair, (lines, tint))| {
                let (upper, lower) = lines.split_at_mut(ls);
                let rows = [row(pair * 2), row(pair * 2 + 1)];
                for (from, to) in rows.into_iter().zip([upper, lower]) {
                    if deep {
                        for (p, q) in from.chunks_exact(n).zip(to.chunks_exact_mut(2)) {
                            let c = ready(p).map(i32::from);
                            // The ten bits are the upper ones.
                            let y = 64 + ((47864 * c[0] + 161017 * c[1] + 16255 * c[2] + 32768) >> 16);
                            q.copy_from_slice(&((y as u16) << 6).to_le_bytes());
                        }
                    } else {
                        for (p, q) in from.chunks_exact(n).zip(to.iter_mut()) {
                            let c = ready(p).map(i32::from);
                            *q = (16 + ((11966 * c[0] + 40254 * c[1] + 4064 * c[2] + 32768) >> 16)) as u8;
                        }
                    }
                }
                let step = if deep { 4 } else { 2 };
                for (x, q) in tint[..w * step / 2].chunks_exact_mut(step).enumerate() {
                    let at = x * 2 * n;
                    let sum = [&rows[0][at..], &rows[0][at + n..], &rows[1][at..], &rows[1][at + n..]].iter().fold([0i32; 3], |s, p| {
                        let c = ready(p);
                        [s[0] + c[0] as i32, s[1] + c[1] as i32, s[2] + c[2] as i32]
                    });
                    // BT.709 in 16.16, video range, over the sum of four points.
                    let cb = -6596 * sum[0] - 22189 * sum[1] + 28785 * sum[2];
                    let cr = 28785 * sum[0] - 26145 * sum[1] - 2640 * sum[2];
                    if deep {
                        for (v, out) in [cb, cr].into_iter().zip(q.chunks_exact_mut(2)) {
                            out.copy_from_slice(&(((((512 << 16) + v + 32768) >> 16) as u16) << 6).to_le_bytes());
                        }
                    } else {
                        q[0] = (((128 << 18) + cb + (1 << 17)) >> 18) as u8;
                        q[1] = (((128 << 18) + cr + (1 << 17)) >> 18) as u8;
                    }
                }
            });
        }
    });
}

/// Half float for a value between 0 and 1.
fn small_float(v: f32) -> u16 {
    let bits = v.to_bits();
    let exponent = (bits >> 23) as i32 - 112;
    if exponent <= 0 { 0 } else { ((exponent as u32) << 10 | (bits >> 13 & 0x3ff)) as u16 }
}
