// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Integer time. One tick is 1/705 600 000 s, which divides evenly into every common frame
//! duration (24, 25, 30, 50, 60, 120 and the 1000/1001 rates) and into 48 kHz and 44.1 kHz samples.

use crate::error::{CoreError, Result};
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

pub type Ticks = i64;
pub const TICKS_PER_SECOND: i64 = 705_600_000;
pub const SAMPLE_RATE: i64 = 48_000;
pub const TICKS_PER_SAMPLE: i64 = TICKS_PER_SECOND / SAMPLE_RATE;

/// Frames per second as a fraction, for example 30000/1001.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Rate {
    pub num: u32,
    pub den: u32,
}

impl Rate {
    pub const fn new(num: u32, den: u32) -> Self {
        Self { num, den }
    }
    pub fn as_f64(self) -> f64 {
        self.num as f64 / self.den as f64
    }
    /// Whether one frame is a whole number of ticks.
    pub fn is_exact(self) -> bool {
        self.num > 0 && self.den > 0 && (TICKS_PER_SECOND as i128 * self.den as i128) % self.num as i128 == 0
    }
    pub fn frame_ticks(self) -> Ticks {
        (TICKS_PER_SECOND as i128 * self.den as i128 / self.num as i128) as i64
    }
    /// Frame shown at `t` (the last frame starting at or before it).
    pub fn frame_at(self, t: Ticks) -> i64 {
        t.div_euclid(self.frame_ticks())
    }
    pub fn frame_start(self, frame: i64) -> Ticks {
        frame * self.frame_ticks()
    }
    pub fn round(self, t: Ticks) -> Ticks {
        let f = self.frame_ticks();
        (t + f / 2).div_euclid(f) * f
    }
    pub fn floor(self, t: Ticks) -> Ticks {
        self.frame_start(self.frame_at(t))
    }
    pub fn is_aligned(self, t: Ticks) -> bool {
        t % self.frame_ticks() == 0
    }
    /// Closest standard rate for a measured one, so 29.97 becomes 30000/1001.
    pub fn snap_to_standard(self) -> Rate {
        const STANDARD: [Rate; 11] = [
            Rate::new(24000, 1001), Rate::new(24, 1), Rate::new(25, 1), Rate::new(30000, 1001), Rate::new(30, 1),
            Rate::new(48, 1), Rate::new(50, 1), Rate::new(60000, 1001), Rate::new(60, 1), Rate::new(120000, 1001), Rate::new(120, 1),
        ];
        let v = self.as_f64();
        *STANDARD.iter().min_by(|a, b| (a.as_f64() - v).abs().total_cmp(&(b.as_f64() - v).abs())).unwrap()
    }
    /// `hh:mm:ss:ff`, non-drop-frame.
    pub fn timecode(self, t: Ticks) -> String {
        let frame = self.frame_at(t);
        let per_second = (self.num as i64 + self.den as i64 - 1) / self.den as i64;
        let (sign, f) = if frame < 0 { ("-", -frame) } else { ("", frame) };
        let s = f / per_second;
        format!("{sign}{:02}:{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60, f % per_second)
    }
}

/// Decimal seconds, trimmed, for compact agent output.
pub fn seconds_label(t: Ticks) -> String {
    let ms = (t as i128 * 1000 + (TICKS_PER_SECOND / 2) as i128).div_euclid(TICKS_PER_SECOND as i128);
    let (sign, ms) = if ms < 0 { ("-", -ms) } else { ("", ms) };
    let text = format!("{sign}{}.{:03}", ms / 1000, ms % 1000);
    format!("{}s", text.trim_end_matches('0').trim_end_matches('.'))
}

pub fn to_seconds(t: Ticks) -> f64 {
    t as f64 / TICKS_PER_SECOND as f64
}

pub fn from_seconds(s: f64) -> Ticks {
    (s * TICKS_PER_SECOND as f64).round() as i64
}

/// A time supplied by a caller: "120f" (frames), "12.5s", "1:02.5", "00:01:02:12" or integer ticks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TimeArg {
    Ticks(i64),
    Text(String),
}

impl JsonSchema for TimeArg {
    fn schema_name() -> Cow<'static, str> {
        "Time".into()
    }
    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "type": ["string", "integer"], "description": "\"120f\" frames, \"12.5s\", \"1:02.5\", \"hh:mm:ss:ff\", or integer ticks (705600000/s)" })
    }
}

impl From<Ticks> for TimeArg {
    fn from(t: Ticks) -> Self {
        TimeArg::Ticks(t)
    }
}

impl TimeArg {
    pub fn resolve(&self, rate: Rate) -> Result<Ticks> {
        match self {
            TimeArg::Ticks(t) if *t != 0 && t.abs() < rate.frame_ticks() / 2 => Err(CoreError::invalid(format!(
                "{t} ticks is less than one frame. Integers are ticks (705600000 per second). Did you mean \"{t}s\" or \"{t}f\"?"
            ))),
            TimeArg::Ticks(t) => Ok(*t),
            TimeArg::Text(text) => parse_time(text, rate),
        }
    }
}

fn parse_decimal_seconds(text: &str) -> Option<Ticks> {
    let (whole, frac) = text.split_once('.').unwrap_or((text, ""));
    if whole.is_empty() && frac.is_empty() || whole.len() > 9 {
        return None;
    }
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if !digits(whole) || !digits(frac) {
        return None;
    }
    // Sums of decimal numbers end like 28.999999999999993. That is far below one tick.
    let frac = &frac[..frac.len().min(18)];
    let whole: i128 = if whole.is_empty() { 0 } else { whole.parse().ok()? };
    let scale = 10i128.pow(frac.len() as u32);
    let frac: i128 = if frac.is_empty() { 0 } else { frac.parse().ok()? };
    Some(((whole * scale + frac) * TICKS_PER_SECOND as i128 + scale / 2).div_euclid(scale) as i64)
}

pub fn parse_time(text: &str, rate: Rate) -> Result<Ticks> {
    let bad = || CoreError::invalid(format!("Cannot read time '{text}'. Use \"120f\", \"12.5s\", \"1:02.5\" or \"hh:mm:ss:ff\""));
    let raw = text.trim();
    let (negative, body) = raw.strip_prefix('-').map_or((false, raw), |b| (true, b));
    let value = if let Some(frames) = body.strip_suffix('f') {
        let n: i64 = frames.parse().map_err(|_| bad())?;
        if !(0..=100_000_000).contains(&n) {
            return Err(bad());
        }
        rate.frame_start(n)
    } else if let Some(seconds) = body.strip_suffix('s') {
        parse_decimal_seconds(seconds).ok_or_else(bad)?
    } else if body.contains(':') {
        let parts: Vec<&str> = body.split(':').collect();
        let int = |s: &str| s.parse::<u32>().map(i64::from).map_err(|_| bad());
        match parts.as_slice() {
            [m, s] => int(m)? * 60 * TICKS_PER_SECOND + parse_decimal_seconds(s).ok_or_else(bad)?,
            [h, m, s] => (int(h)? * 3600 + int(m)? * 60) * TICKS_PER_SECOND + parse_decimal_seconds(s).ok_or_else(bad)?,
            [h, m, s, f] => {
                let per_second = (rate.num as i64 + rate.den as i64 - 1) / rate.den as i64;
                let (seconds, frames) = (int(h)? * 3600 + int(m)? * 60 + int(s)?, int(f)?);
                if frames >= per_second {
                    return Err(bad());
                }
                rate.frame_start(seconds * per_second + frames)
            }
            _ => return Err(bad()),
        }
    } else {
        return Err(bad());
    };
    Ok(if negative { -value } else { value })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_rates_are_exact() {
        for r in [(24, 1), (25, 1), (30, 1), (48, 1), (50, 1), (60, 1), (120, 1), (24000, 1001), (30000, 1001), (60000, 1001)] {
            assert!(Rate::new(r.0, r.1).is_exact(), "{r:?}");
        }
        assert_eq!(TICKS_PER_SECOND % SAMPLE_RATE, 0);
        assert_eq!(TICKS_PER_SECOND % 44_100, 0);
        assert!(!Rate::new(0, 1).is_exact());
    }

    #[test]
    fn parses_every_notation() {
        let r = Rate::new(24, 1);
        assert_eq!(parse_time("126f", r).unwrap(), r.frame_start(126));
        assert_eq!(parse_time("5.25s", r).unwrap(), r.frame_start(126));
        assert_eq!(parse_time("0:05.25", r).unwrap(), r.frame_start(126));
        assert_eq!(parse_time("00:00:05:06", r).unwrap(), r.frame_start(126));
        assert_eq!(parse_time("00:00:05.25", r).unwrap(), r.frame_start(126));
        assert_eq!(parse_time("-24f", r).unwrap(), -TICKS_PER_SECOND);
        assert_eq!(parse_time("28.999999999999993s", r).unwrap(), 29 * TICKS_PER_SECOND);
        assert_eq!(parse_time("999999999.9999999999999999999999s", r).unwrap(), 1_000_000_000 * TICKS_PER_SECOND);
        for bad in ["", "12", "5.2.1s", "f", "s", "1:2:3:4:5", "00:00:05:24", "1e9s", "--3f", "x:10"] {
            assert!(parse_time(bad, r).is_err(), "{bad}");
        }
    }

    #[test]
    fn bare_small_integers_are_refused_as_a_unit_mistake() {
        let e = TimeArg::Ticks(12).resolve(Rate::new(24, 1)).unwrap_err();
        assert!(e.message.contains("\"12s\""));
        assert_eq!(TimeArg::Ticks(0).resolve(Rate::new(24, 1)).unwrap(), 0);
    }

    #[test]
    fn timecode_and_labels() {
        assert_eq!(Rate::new(24, 1).timecode(from_seconds(5.25)), "00:00:05:06");
        assert_eq!(Rate::new(30000, 1001).timecode(Rate::new(30000, 1001).frame_start(1800)), "00:01:00:00");
        assert_eq!(seconds_label(from_seconds(12.5)), "12.5s");
        assert_eq!(seconds_label(from_seconds(10.0)), "10s");
        assert_eq!(seconds_label(0), "0s");
        assert_eq!(Rate::new(2997, 100).snap_to_standard(), Rate::new(30000, 1001));
    }
}
