// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Ready-made movements. Each one writes ordinary keyframes, which can be changed afterwards.

use crate::error::{CoreError, Result};
use crate::geometry::Placed;
use crate::model::Region;
use crate::motion::{Curve, Direction, Ease, Key, Property, State};
use crate::time::{Rate, TICKS_PER_SECOND, Ticks};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Preset {
    /// Slow push towards the picture.
    ZoomIn,
    ZoomOut,
    /// Camera travels in `direction`.
    Pan,
    /// Camera goes to `region` and stays, or returns after `hold`.
    Focus,
    /// Gentle zoom with a drift, for still pictures.
    KenBurns,
    /// Turns in space from one side to the other.
    Orbit,
    /// Hand-held camera or an impact.
    Shake,
    /// Grows for a moment twice a second.
    Pulse,
    PopIn,
    PopOut,
    /// Enters while moving in `direction`.
    SlideIn,
    SlideOut,
    SpinIn,
    BlurIn,
    BlurOut,
    /// Writes a title letter by letter.
    Typewriter,
}

pub struct Plan<'a> {
    pub preset: Preset,
    /// Values of the clip where the movement begins and where it ends.
    pub from: &'a State,
    pub to: &'a State,
    /// Where the picture is at the beginning, and the canvas.
    pub placed: Placed,
    pub canvas: (f64, f64),
    /// From the start of the clip.
    pub start: Ticks,
    pub length: Ticks,
    pub amount: Option<f64>,
    pub direction: Direction,
    pub region: Option<Region>,
    pub hold: Option<Ticks>,
    pub ease: Option<Ease>,
    pub rate: Rate,
}

pub struct Movement {
    pub keys: Vec<(Property, Vec<Key>)>,
    /// Larger picture that hides the edges while it moves.
    pub scale: Option<f64>,
}

impl Preset {
    /// Usual length, the whole clip when `None`.
    pub fn usual(self, letters: usize) -> Option<Ticks> {
        use Preset::*;
        match self {
            ZoomIn | ZoomOut | Pan | KenBurns | Orbit | Shake | Pulse => None,
            Focus => Some(TICKS_PER_SECOND * 8 / 10),
            PopIn | PopOut | SlideIn | SlideOut | SpinIn | BlurIn | BlurOut => Some(TICKS_PER_SECOND / 2),
            Typewriter => Some(TICKS_PER_SECOND / 20 * letters.max(1) as i64),
        }
    }
    /// Belongs to the end of a clip.
    pub fn leaves(self) -> bool {
        matches!(self, Self::PopOut | Self::SlideOut | Self::BlurOut)
    }
    fn amount(self) -> (f64, f64, f64) {
        use Preset::*;
        match self {
            ZoomIn | ZoomOut => (0.25, 0.01, 20.0),
            Pan | KenBurns => (0.12, 0.01, 2.0),
            Focus => (1.0, 0.1, 4.0),
            Orbit => (14.0, 1.0, 60.0),
            Shake => (0.015, 0.001, 0.3),
            Pulse => (0.08, 0.01, 2.0),
            PopIn | PopOut | SpinIn | SlideIn | SlideOut | Typewriter => (1.0, 0.0, 4.0),
            BlurIn | BlurOut => (0.4, 0.01, 1.0),
        }
    }
}

/// Repeatable noise from -1 to 1.
fn noise(n: u64) -> f64 {
    let mut x = n.wrapping_add(0x9E37_79B9_7F4A_7C15).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((x ^ (x >> 31)) >> 11) as f64 / (1u64 << 52) as f64 - 1.0
}

pub fn movement(p: &Plan) -> Result<Movement> {
    use Property::{Blur, Opacity, Reveal, Rotation, Scale, TiltY, X, Y};
    let (usual, lo, hi) = p.preset.amount();
    let a = p.amount.unwrap_or(usual);
    if !(lo..=hi).contains(&a) {
        return Err(CoreError::invalid(format!("amount must be between {lo} and {hi} for this movement")));
    }
    let (begin, end) = (p.start, p.start + p.length);
    let named = |c: Curve| p.ease.unwrap_or(Ease::Named(c));
    let two = |v0: f64, v1: f64, ease: Ease| vec![Key { at: begin, value: v0, ease }, Key { at: end, value: v1, ease: Ease::default() }];
    let (s0, s1) = (p.from, p.to);
    let (t0, t1) = (&s0.transform, &s1.transform);
    let (dx, dy) = p.direction.step();
    // Room to move without showing what is behind the picture, when it fills the canvas.
    let (fw, fh) = (p.placed.w / p.canvas.0, p.placed.h / p.canvas.1);
    let fills = fw >= 0.999 && fh >= 0.999;
    let room = |need: f64| (fills && need > fw.min(fh)).then(|| t0.scale * need / fw.min(fh));
    let mut scale = None;
    let keys = match p.preset {
        Preset::ZoomIn => vec![(Scale, two(t0.scale, t0.scale * (1.0 + a), named(Curve::InOut)))],
        Preset::ZoomOut => vec![(Scale, two(t0.scale * (1.0 + a), t0.scale, named(Curve::InOut)))],
        Preset::Pan => {
            scale = room(1.0 + a);
            let along = |v: f64, d: f64| two(v + d * a / 2.0, v - d * a / 2.0, named(Curve::InOut));
            if dx != 0.0 { vec![(X, along(t0.x, dx))] } else { vec![(Y, along(t0.y, dy))] }
        }
        Preset::KenBurns => {
            let ease = named(Curve::Linear);
            let (px, py) = if dx != 0.0 { (dx, -0.4) } else { (0.4, dy) };
            vec![
                (X, two(t0.x, t0.x - px * a / 2.0, ease)),
                (Y, two(t0.y, t0.y - py * a / 2.0, ease)),
                (Scale, two(t0.scale, t0.scale * (1.0 + a), ease)),
            ]
        }
        Preset::Focus => {
            let r = p.region.ok_or_else(|| CoreError::invalid("focus needs a region: x, y, w, h as fractions of the canvas"))?;
            if r.w <= 0.0 || r.h <= 0.0 {
                return Err(CoreError::invalid("region needs a size"));
            }
            let k = ((1.0 / r.w).min(1.0 / r.h) * a).min(50.0 / t0.scale);
            let aim = |centre: f64, offset: f64, size: f64| {
                let v = -(centre - 0.5 - offset) * k;
                let limit = (size * k - 1.0) / 2.0;
                if fills { v.clamp(-limit.max(0.0), limit.max(0.0)) } else { v }
            };
            let (x, y) = (aim(r.x + r.w / 2.0, t0.x, fw), aim(r.y + r.h / 2.0, t0.y, fh));
            let ease = named(Curve::InOut);
            let path = |v0: f64, v1: f64| {
                let mut keys = two(v0, v1, ease);
                if let Some(h) = p.hold {
                    keys[1] = Key { at: end, value: v1, ease: Ease::Named(Curve::Hold) };
                    keys.push(Key { at: end + h.max(1), value: v1, ease });
                    keys.push(Key { at: end + h.max(1) + p.length, value: v0, ease: Ease::default() });
                }
                keys
            };
            vec![(X, path(t0.x, x)), (Y, path(t0.y, y)), (Scale, path(t0.scale, t0.scale * k))]
        }
        Preset::Orbit => {
            // Just large enough that the far side still reaches the edge.
            let (sin, cos) = a.to_radians().sin_cos();
            scale = room(1.0 / (cos - sin / 3.2).max(0.2));
            vec![(TiltY, two(t0.tilt_y - a, t0.tilt_y + a, named(Curve::InOut)))]
        }
        Preset::Shake => {
            scale = room(1.0 + 3.6 * a);
            let step = p.rate.round(TICKS_PER_SECOND / 15).max(p.rate.frame_ticks());
            let n = (p.length / step).clamp(2, 1000);
            let path = |v: f64, size: f64, seed: u64| {
                (0..=n)
                    .map(|i| {
                        // An impact dies away. A long shake is a hand holding the camera.
                        let fade = if p.length < 2 * TICKS_PER_SECOND { 1.0 - i as f64 / n as f64 } else { 1.0 };
                        let off = if i == 0 || i == n { 0.0 } else { noise(seed + i as u64) * size * fade };
                        Key { at: if i == n { end } else { begin + i * step }, value: v + off, ease: named(Curve::InOut) }
                    })
                    .collect::<Vec<_>>()
            };
            vec![(X, path(t0.x, a, 1)), (Y, path(t0.y, a, 7001)), (Rotation, path(t0.rotation, a * 40.0, 14_001))]
        }
        Preset::Pulse => {
            let beat = TICKS_PER_SECOND / 2;
            let n = (p.length / beat).clamp(1, 1000);
            let keys = (0..n).flat_map(|i| {
                let at = begin + i * beat;
                let key = |at, k: f64, c| Key { at: p.rate.round(at), value: t0.scale * k, ease: named(c) };
                [key(at, 1.0, Curve::Out), key(at + beat / 4, 1.0 + a, Curve::InOut), key(at + beat * 9 / 10, 1.0, Curve::Hold)]
            });
            vec![(Scale, keys.collect())]
        }
        Preset::PopIn => vec![
            (Scale, two((t1.scale * (1.0 - a)).max(0.01), t1.scale, named(Curve::Back))),
            (Opacity, two(0.0, s1.opacity, Ease::Named(Curve::Out))),
        ],
        Preset::PopOut => vec![
            (Scale, two(t0.scale, (t0.scale * (1.0 - a)).max(0.01), named(Curve::In))),
            (Opacity, two(s0.opacity, 0.0, Ease::Named(Curve::In))),
        ],
        Preset::SlideIn | Preset::SlideOut => {
            // Just far enough to be out of sight.
            let far = |size: f64, offset: f64, d: f64| (1.0 + size) / 2.0 * d + if d == 0.0 { offset } else { 0.0 };
            let (x, y) = (far(fw.min(3.0), t0.x, dx) * a, far(fh.min(3.0), t0.y, dy) * a);
            let (p0, p1) = if p.preset == Preset::SlideIn { ((-x, -y), (t1.x, t1.y)) } else { ((t0.x, t0.y), (x, y)) };
            let ease = named(if p.preset == Preset::SlideIn { Curve::Out } else { Curve::In });
            if dx != 0.0 { vec![(X, two(p0.0, p1.0, ease))] } else { vec![(Y, two(p0.1, p1.1, ease))] }
        }
        Preset::SpinIn => vec![
            (Rotation, two(t1.rotation - 180.0 * a, t1.rotation, named(Curve::Out))),
            (Scale, two(0.01, t1.scale, named(Curve::Out))),
        ],
        Preset::BlurIn => vec![(Blur, two(a, s1.look.blur, named(Curve::Out))), (Opacity, two(0.0, s1.opacity, named(Curve::Out)))],
        Preset::BlurOut => vec![(Blur, two(s0.look.blur, a, named(Curve::In))), (Opacity, two(s0.opacity, 0.0, named(Curve::In)))],
        Preset::Typewriter => vec![(Reveal, two(0.0, 1.0, named(Curve::Linear)))],
    };
    Ok(Movement { keys, scale })
}
