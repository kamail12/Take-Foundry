// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Movement and looks: everything about a clip that can change over time.

use crate::model::{Clip, Crop, Transform, is_default};
use crate::time::Ticks;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How a value travels from one keyframe to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Curve {
    Linear,
    /// Stays, then jumps.
    Hold,
    /// Starts slowly.
    In,
    /// Arrives slowly.
    Out,
    #[default]
    InOut,
    /// Swings a little past the target and settles.
    Back,
    Elastic,
    Bounce,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Ease {
    Named(Curve),
    /// Control points x1, y1, x2, y2 of a cubic curve, as in CSS.
    Bezier([f64; 4]),
}

impl Default for Ease {
    fn default() -> Self {
        Self::Named(Curve::InOut)
    }
}

fn bezier([x1, y1, x2, y2]: [f64; 4], p: f64) -> f64 {
    let at = |a: f64, b: f64, t: f64| 3.0 * a * t * (1.0 - t) * (1.0 - t) + 3.0 * b * t * t * (1.0 - t) + t * t * t;
    // x grows with t, so halving always finds the spot.
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..40 {
        let t = (lo + hi) / 2.0;
        if at(x1, x2, t) < p { lo = t } else { hi = t }
    }
    at(y1, y2, (lo + hi) / 2.0)
}

impl Ease {
    /// Progress of the value for progress of time, both from 0 to 1.
    pub fn at(self, p: f64) -> f64 {
        let p = p.clamp(0.0, 1.0);
        let q = 1.0 - p;
        match self {
            Self::Bezier(b) => bezier(b, p),
            Self::Named(c) => match c {
                Curve::Linear => p,
                Curve::Hold => (p >= 1.0) as u8 as f64,
                Curve::In => p * p * p,
                Curve::Out => 1.0 - q * q * q,
                Curve::InOut if p < 0.5 => 4.0 * p * p * p,
                Curve::InOut => 1.0 - 4.0 * q * q * q,
                Curve::Back => 1.0 - q * q * (2.70158 * q - 1.70158),
                Curve::Elastic if p == 0.0 || p == 1.0 => p,
                Curve::Elastic => 1.0 + 2f64.powf(-9.0 * p) * ((p * 9.0 - 0.75) * std::f64::consts::TAU / 3.0).sin(),
                Curve::Bounce => {
                    let (n, d) = (7.5625, 2.75);
                    let drop = |p: f64, c: f64| n * p * p + c;
                    match p {
                        p if p < 1.0 / d => drop(p, 0.0),
                        p if p < 2.0 / d => drop(p - 1.5 / d, 0.75),
                        p if p < 2.5 / d => drop(p - 2.25 / d, 0.9375),
                        p => drop(p - 2.625 / d, 0.984375),
                    }
                }
            },
        }
    }
    pub fn is_valid(self) -> bool {
        !matches!(self, Self::Bezier([x1, y1, x2, y2]) if !(0.0..=1.0).contains(&x1) || !(0.0..=1.0).contains(&x2) || y1.abs() > 10.0 || y2.abs() > 10.0)
    }
}

/// Everything that can have keyframes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Property {
    X,
    Y,
    Scale,
    Rotation,
    TiltX,
    TiltY,
    Opacity,
    CropLeft,
    CropTop,
    CropRight,
    CropBottom,
    MaskX,
    MaskY,
    MaskW,
    MaskH,
    Exposure,
    Contrast,
    Highlights,
    Shadows,
    Temperature,
    Tint,
    Saturation,
    Hue,
    Blur,
    Sharpen,
    Glow,
    Vignette,
    Grain,
    Aberration,
    Pixelate,
    Radius,
    Shadow,
    /// Part of a title that is written already, 0 to 1.
    Reveal,
    /// Volume of a sound clip.
    GainDb,
    /// -1 left, 1 right.
    Pan,
}

impl Property {
    pub const ALL: [Property; 35] = {
        use Property::*;
        [
            X, Y, Scale, Rotation, TiltX, TiltY, Opacity, CropLeft, CropTop, CropRight, CropBottom, MaskX, MaskY, MaskW, MaskH, Exposure,
            Contrast, Highlights, Shadows, Temperature, Tint, Saturation, Hue, Blur, Sharpen, Glow, Vignette, Grain, Aberration, Pixelate,
            Radius, Shadow, Reveal, GainDb, Pan,
        ]
    };

    /// Smallest and largest value.
    pub fn range(self) -> (f64, f64) {
        use Property::*;
        match self {
            X | Y => (-10.0, 10.0),
            Scale => (0.01, 50.0),
            Rotation => (-3600.0, 3600.0),
            TiltX | TiltY => (-85.0, 85.0),
            CropLeft | CropTop | CropRight | CropBottom => (0.0, 0.98),
            MaskX | MaskY => (-1.0, 2.0),
            MaskW | MaskH => (0.0, 4.0),
            Exposure => (-5.0, 5.0),
            Contrast | Highlights | Shadows | Temperature | Tint | Saturation | Pan => (-1.0, 1.0),
            Hue => (-180.0, 180.0),
            Opacity | Reveal | Blur | Sharpen | Glow | Vignette | Grain | Aberration | Pixelate | Radius | Shadow => (0.0, 1.0),
            GainDb => (-96.0, 24.0),
        }
    }
    pub fn is_sound(self) -> bool {
        matches!(self, Self::GainDb | Self::Pan)
    }
    pub fn name(self) -> String {
        serde_json::to_value(self).unwrap().as_str().unwrap_or_default().to_string()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Key {
    /// Ticks from the start of the clip. Trimming the start keeps keys outside the clip.
    pub at: Ticks,
    pub value: f64,
    /// Way from here to the next key.
    #[serde(default, skip_serializing_if = "is_default")]
    pub ease: Ease,
}

/// Keyframes of one property, in order of time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Motion {
    pub property: Property,
    pub keys: Vec<Key>,
}

impl Motion {
    pub fn value(&self, at: Ticks) -> f64 {
        let i = self.keys.partition_point(|k| k.at <= at);
        let (Some(a), Some(b)) = (i.checked_sub(1).map(|i| &self.keys[i]), self.keys.get(i)) else {
            return if i == 0 { self.keys[0].value } else { self.keys[i - 1].value };
        };
        a.value + (b.value - a.value) * a.ease.at((at - a.at) as f64 / (b.at - a.at) as f64)
    }
    /// Puts keys in, taking the place of those between the first and the last of them.
    pub fn merge(&mut self, keys: &[Key]) {
        let (Some(first), Some(last)) = (keys.iter().map(|k| k.at).min(), keys.iter().map(|k| k.at).max()) else { return };
        self.keys.retain(|k| k.at < first || k.at > last);
        self.keys.extend(keys);
        self.keys.sort_by_key(|k| k.at);
    }
}

/// Colour and lens. Zero leaves the picture as it is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Look {
    /// Stops of light, -5 to 5.
    #[serde(skip_serializing_if = "is_default")]
    pub exposure: f64,
    /// -1 to 1, like the next six.
    #[serde(skip_serializing_if = "is_default")]
    pub contrast: f64,
    #[serde(skip_serializing_if = "is_default")]
    pub highlights: f64,
    #[serde(skip_serializing_if = "is_default")]
    pub shadows: f64,
    /// Cold to warm.
    #[serde(skip_serializing_if = "is_default")]
    pub temperature: f64,
    /// Green to magenta.
    #[serde(skip_serializing_if = "is_default")]
    pub tint: f64,
    /// -1 is black and white.
    #[serde(skip_serializing_if = "is_default")]
    pub saturation: f64,
    /// Degrees.
    #[serde(skip_serializing_if = "is_default")]
    pub hue: f64,
    /// 0 to 1, like everything below.
    #[serde(skip_serializing_if = "is_default")]
    pub blur: f64,
    #[serde(skip_serializing_if = "is_default")]
    pub sharpen: f64,
    #[serde(skip_serializing_if = "is_default")]
    pub glow: f64,
    #[serde(skip_serializing_if = "is_default")]
    pub vignette: f64,
    #[serde(skip_serializing_if = "is_default")]
    pub grain: f64,
    /// Colours drifting apart towards the edges.
    #[serde(skip_serializing_if = "is_default")]
    pub aberration: f64,
    #[serde(skip_serializing_if = "is_default")]
    pub pixelate: f64,
    /// Rounded corners. 1 turns a square into a circle.
    #[serde(skip_serializing_if = "is_default")]
    pub radius: f64,
    /// Soft shadow behind the clip.
    #[serde(skip_serializing_if = "is_default")]
    pub shadow: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Shape {
    #[default]
    None,
    Rectangle,
    Ellipse,
}

/// Shows only a part of the clip. The mask moves with the picture, its numbers are fractions of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Mask {
    /// "none" removes the mask.
    pub shape: Shape,
    /// Centre.
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Soft edge, 0 to 1.
    pub feather: f64,
    /// Show what is outside.
    pub invert: bool,
}

impl Default for Mask {
    fn default() -> Self {
        Self { shape: Shape::None, x: 0.5, y: 0.5, w: 0.5, h: 0.5, feather: 0.0, invert: false }
    }
}

/// Makes one colour transparent, typically a green screen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct ChromaKey {
    /// #RRGGBB. Empty switches it off.
    pub color: String,
    /// How far from the colour still counts, 0 to 1.
    pub tolerance: f64,
    pub softness: f64,
    /// Removes the colour cast from edges, 0 to 1.
    pub spill: f64,
}

impl Default for ChromaKey {
    fn default() -> Self {
        Self { color: String::new(), tolerance: 0.3, softness: 0.1, spill: 0.5 }
    }
}

/// How a clip mixes with the picture below it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Blend {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Add,
    Darken,
    Lighten,
    SoftLight,
    Difference,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum TransitionKind {
    #[default]
    Dissolve,
    /// Through a colour.
    Dip,
    /// An edge travels across.
    Wipe,
    /// The new picture slides over the old one.
    Slide,
    /// The new picture pushes the old one out.
    Push,
    /// Through a circle that opens.
    Iris,
    /// Rushes into the old picture and out into the new one.
    Zoom,
    /// Very fast pan with motion blur.
    Whip,
    Spin,
    /// Out of focus and back.
    Blur,
    /// Bright flash of light.
    Flash,
    /// Torn and shifted colours.
    Glitch,
    Pixelate,
}

/// Where the movement goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Direction {
    #[default]
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    /// Unit step on the canvas, down is positive.
    pub fn step(self) -> (f64, f64) {
        match self {
            Self::Left => (-1.0, 0.0),
            Self::Right => (1.0, 0.0),
            Self::Up => (0.0, -1.0),
            Self::Down => (0.0, 1.0),
        }
    }
}

/// Look of the change from the previous clip. Its length is the clip's `crossfade`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Transition {
    pub kind: TransitionKind,
    #[serde(skip_serializing_if = "is_default")]
    pub direction: Direction,
    /// For `dip`.
    pub color: String,
    #[serde(skip_serializing_if = "is_default")]
    pub ease: Ease,
}

impl Default for Transition {
    fn default() -> Self {
        Self { kind: TransitionKind::Dissolve, direction: Direction::Left, color: "#000000".into(), ease: Ease::default() }
    }
}

/// Values of a clip at one instant, keyframes included.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub transform: Transform,
    pub crop: Crop,
    pub opacity: f64,
    pub look: Look,
    pub mask: Mask,
    pub reveal: f64,
    pub gain_db: f64,
    pub pan: f64,
}

impl State {
    pub fn slot(&mut self, p: Property) -> &mut f64 {
        use Property::*;
        let (t, c, m, l) = (&mut self.transform, &mut self.crop, &mut self.mask, &mut self.look);
        match p {
            X => &mut t.x,
            Y => &mut t.y,
            Scale => &mut t.scale,
            Rotation => &mut t.rotation,
            TiltX => &mut t.tilt_x,
            TiltY => &mut t.tilt_y,
            Opacity => &mut self.opacity,
            CropLeft => &mut c.left,
            CropTop => &mut c.top,
            CropRight => &mut c.right,
            CropBottom => &mut c.bottom,
            MaskX => &mut m.x,
            MaskY => &mut m.y,
            MaskW => &mut m.w,
            MaskH => &mut m.h,
            Exposure => &mut l.exposure,
            Contrast => &mut l.contrast,
            Highlights => &mut l.highlights,
            Shadows => &mut l.shadows,
            Temperature => &mut l.temperature,
            Tint => &mut l.tint,
            Saturation => &mut l.saturation,
            Hue => &mut l.hue,
            Blur => &mut l.blur,
            Sharpen => &mut l.sharpen,
            Glow => &mut l.glow,
            Vignette => &mut l.vignette,
            Grain => &mut l.grain,
            Aberration => &mut l.aberration,
            Pixelate => &mut l.pixelate,
            Radius => &mut l.radius,
            Shadow => &mut l.shadow,
            Reveal => &mut self.reveal,
            GainDb => &mut self.gain_db,
            Pan => &mut self.pan,
        }
    }
}

impl Clip {
    /// Values as they were set, without keyframes.
    pub fn base(&self) -> State {
        State {
            transform: self.transform.clone(),
            crop: self.crop.clone(),
            opacity: self.opacity,
            look: self.look.clone(),
            mask: self.mask.clone(),
            reveal: 1.0,
            gain_db: self.gain_db,
            pan: self.pan,
        }
    }
    /// Values at a timeline instant. Curves that overshoot stay within what the property allows.
    pub fn state_at(&self, t: Ticks) -> State {
        let mut s = self.base();
        for m in self.motion.iter().filter(|m| !m.keys.is_empty()) {
            let (lo, hi) = m.property.range();
            *s.slot(m.property) = m.value(t - self.start).clamp(lo, hi);
        }
        // Edges that meet would leave nothing to show.
        let c = &mut s.crop;
        for (a, b) in [(&mut c.left, &mut c.right), (&mut c.top, &mut c.bottom)] {
            let sum = *a + *b;
            if sum > 0.98 {
                (*a, *b) = (*a * 0.98 / sum, *b * 0.98 / sum);
            }
        }
        s
    }
    pub fn motion(&self, p: Property) -> Option<&Motion> {
        self.motion.iter().find(|m| m.property == p)
    }
    pub fn motion_mut(&mut self, p: Property) -> &mut Motion {
        if self.motion(p).is_none() {
            self.motion.push(Motion { property: p, keys: vec![] });
            self.motion.sort_by_key(|m| m.property);
        }
        self.motion.iter_mut().find(|m| m.property == p).unwrap()
    }
    /// Moves keys against the start of the clip.
    pub fn shift_keys(&mut self, by: Ticks) {
        self.motion.iter_mut().flat_map(|m| &mut m.keys).for_each(|k| k.at += by);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ease_starts_at_zero_and_ends_at_one() {
        let named = [Curve::Linear, Curve::Hold, Curve::In, Curve::Out, Curve::InOut, Curve::Back, Curve::Elastic, Curve::Bounce];
        for e in named.map(Ease::Named).into_iter().chain([Ease::Bezier([0.25, 0.1, 0.25, 1.0])]) {
            assert!(e.at(0.0).abs() < 1e-6 && (e.at(1.0) - 1.0).abs() < 1e-6, "{e:?} {} {}", e.at(0.0), e.at(1.0));
            assert!((0..=100).all(|i| (-0.5..=1.5).contains(&e.at(i as f64 / 100.0))), "{e:?}");
        }
        assert!((Ease::Bezier([0.0, 0.0, 1.0, 1.0]).at(0.3) - 0.3).abs() < 1e-6);
        assert!(Ease::Named(Curve::Back).at(0.6) > 1.0);
        assert!(!Ease::Bezier([1.5, 0.0, 0.5, 1.0]).is_valid());
    }

    #[test]
    fn a_curve_holds_outside_its_keys_and_merging_replaces_the_middle() {
        let key = |at, value| Key { at, value, ease: Ease::Named(Curve::Linear) };
        let mut m = Motion { property: Property::Scale, keys: vec![key(10, 1.0), key(20, 2.0), key(30, 5.0)] };
        assert_eq!([0, 10, 15, 20, 25, 30, 99].map(|t| m.value(t)), [1.0, 1.0, 1.5, 2.0, 3.5, 5.0, 5.0]);
        m.merge(&[key(15, 7.0), key(25, 8.0)]);
        assert_eq!(m.keys.iter().map(|k| k.at).collect::<Vec<_>>(), [10, 15, 25, 30]);
    }

    #[test]
    fn eases_are_written_as_names_or_numbers() {
        let k: Key = serde_json::from_str(r#"{"at":5,"value":1.5,"ease":"back"}"#).unwrap();
        assert_eq!(k.ease, Ease::Named(Curve::Back));
        let k: Key = serde_json::from_str(r#"{"at":5,"value":1.5,"ease":[0.2,0,0,1]}"#).unwrap();
        assert_eq!(serde_json::to_value(k).unwrap()["ease"][1], 0.0);
        assert!(serde_json::to_value(Key { at: 0, value: 1.0, ease: Ease::default() }).unwrap().get("ease").is_none());
        assert!(Property::ALL.windows(2).all(|p| p[0] < p[1]), "the list follows the declaration, so none is missing twice");
    }
}
