// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! The versioned project document. Everything a person or an agent can change lives here.

use crate::motion::{Blend, ChromaKey, Look, Mask, Motion, Transition};
use crate::time::{Rate, TICKS_PER_SECOND, Ticks};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;

pub const SCHEMA: &str = "takefoundry.project";
pub const SCHEMA_VERSION: u32 = 1;

pub(crate) fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}
fn one() -> f64 {
    1.0
}
fn is_one(v: &f64) -> bool {
    *v == 1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    /// Always "takefoundry.project".
    pub schema: String,
    pub schema_version: u32,
    pub id: String,
    pub title: String,
    /// Grows with every committed change, including undo and redo. Never reused.
    pub revision: u64,
    /// Counter behind the short stable ids.
    pub next_id: u64,
    pub active_sequence: String,
    pub assets: Vec<Asset>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<Scene>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shots: Vec<Shot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transcripts: Vec<Arc<Transcript>>,
    pub sequences: Vec<Sequence>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<Annotation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub imports: Vec<ImportRecord>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum AssetKind {
    Video,
    Audio,
    Image,
}

/// A reference to a source file. The file itself is never modified.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub id: String,
    pub kind: AssetKind,
    pub name: String,
    /// Relative to the project folder when inside it, otherwise absolute.
    pub path: String,
    pub fingerprint: Fingerprint,
    /// Zero for still images, which have no length of their own.
    pub duration: Ticks,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video: Option<VideoInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<AudioInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<AssetOrigin>,
}

/// Size plus a hash of the head and tail: enough to recognise a file after it moved.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Fingerprint {
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct VideoInfo {
    /// Display size, after rotation metadata.
    pub width: u32,
    pub height: u32,
    pub rate: Rate,
    /// True when the source has a variable frame rate.
    #[serde(default, skip_serializing_if = "is_default")]
    pub vfr: bool,
    pub codec: String,
    #[serde(default)]
    pub pix_fmt: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub alpha: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub hdr: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AudioInfo {
    pub sample_rate: u32,
    pub channels: u32,
    pub codec: String,
}

/// Where an imported asset came from, so provenance survives migration.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AssetOrigin {
    /// "takefoundry-legacy" for media imported from a first-generation project, "scene" for a film
    /// made from code.
    pub system: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shot_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub take: Option<u32>,
    /// picture, mix, music, effects, red, blue, narration or film.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<SceneFilm>,
}

/// What a film made from code came from, so it can be made again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SceneFilm {
    /// Folder of the scene inside `scenes`.
    pub name: String,
    /// Tells films of the same scene with other parameters apart.
    pub film: String,
    /// Hash of the code, the parameters and the format.
    pub sha256: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Scene {
    pub id: String,
    pub title: String,
}

/// A planned shot and every take rendered for it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Shot {
    pub id: String,
    pub scene_id: String,
    pub title: String,
    #[serde(default)]
    pub plan: String,
    pub takes: Vec<Take>,
    /// Take chosen by a person for the final cut. Agents cannot set it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Take {
    pub number: u32,
    #[serde(default)]
    pub reason: String,
    pub duration: Ticks,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture_asset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_asset: Option<String>,
    /// Renderer parameters exactly as the source system stored them.
    #[serde(default)]
    pub settings: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportRecord {
    pub system: String,
    pub source: String,
    pub sha256: String,
    /// Untouched copy of the imported document, relative to the project folder.
    pub archived: String,
    pub at: String,
    pub shots: usize,
    pub takes: usize,
    pub notes: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Transcript {
    pub asset_id: String,
    #[serde(default)]
    pub language: String,
    pub words: Vec<Word>,
}

/// One word with source-time boundaries.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Word {
    pub start: Ticks,
    pub end: Ticks,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Sequence {
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub rate: Rate,
    /// Video tracks from bottom to top, then audio tracks.
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub captions: Vec<Caption>,
    #[serde(default)]
    pub caption_style: TextStyle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum TrackKind {
    Video,
    Audio,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub kind: TrackKind,
    pub name: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub muted: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub solo: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub locked: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub gain_db: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duck: Option<Duck>,
    /// Sorted by start, never overlapping.
    pub clips: Vec<Clip>,
}

/// Lowers this track while any of the `by` tracks is audible.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Duck {
    pub by: Vec<String>,
    pub amount_db: f64,
    pub threshold_db: f64,
    pub attack: Ticks,
    pub release: Ticks,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub id: String,
    pub content: Content,
    /// Timeline position, on the sequence frame grid.
    pub start: Ticks,
    pub duration: Ticks,
    /// First source instant shown.
    #[serde(default)]
    pub source_in: Ticks,
    /// Source time per timeline time. 2 is twice as fast, 0 holds one frame.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub speed: f64,
    /// Plays the same part backwards.
    #[serde(default, skip_serializing_if = "is_default")]
    pub reverse: bool,
    /// Shared by every piece cut from the same original clip. Annotations follow it.
    pub lineage: String,
    /// Clips with the same link move and cut together (picture with its sound).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub transform: Transform,
    #[serde(default, skip_serializing_if = "is_default")]
    pub crop: Crop,
    #[serde(default = "one")]
    pub opacity: f64,
    #[serde(default, skip_serializing_if = "is_default")]
    pub gain_db: f64,
    /// -1 left, 1 right.
    #[serde(default, skip_serializing_if = "is_default")]
    pub pan: f64,
    #[serde(default, skip_serializing_if = "is_default")]
    pub look: Look,
    #[serde(default, skip_serializing_if = "is_default")]
    pub mask: Mask,
    #[serde(default, skip_serializing_if = "is_default")]
    pub key: ChromaKey,
    #[serde(default, skip_serializing_if = "is_default")]
    pub blend: Blend,
    /// Open part of the shutter, 0 to 1. 0.5 is the usual look of film.
    #[serde(default, skip_serializing_if = "is_default")]
    pub motion_blur: f64,
    /// Keyframes. A property listed here no longer uses its fixed value.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub motion: Vec<Motion>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub fade_in: Ticks,
    #[serde(default, skip_serializing_if = "is_default")]
    pub fade_out: Ticks,
    /// Length of the transition from the clip that ends exactly where this one starts, centred on the cut.
    #[serde(default, skip_serializing_if = "is_default")]
    pub crossfade: Ticks,
    #[serde(default, skip_serializing_if = "is_default")]
    pub transition: Transition,
}

impl Clip {
    /// Plain clip with nothing set. Its lineage starts here.
    pub fn new(id: String, content: Content, start: Ticks, duration: Ticks, source_in: Ticks) -> Self {
        Self {
            lineage: id.clone(),
            id,
            content,
            start,
            duration,
            source_in,
            speed: 1.0,
            reverse: false,
            link: None,
            transform: Transform::default(),
            crop: Crop::default(),
            opacity: 1.0,
            gain_db: 0.0,
            pan: 0.0,
            look: Look::default(),
            mask: Mask::default(),
            key: ChromaKey::default(),
            blend: Blend::default(),
            motion_blur: 0.0,
            motion: vec![],
            fade_in: 0,
            fade_out: 0,
            crossfade: 0,
            transition: Transition::default(),
        }
    }
    pub fn end(&self) -> Ticks {
        self.start + self.duration
    }
    /// Source time covered by a stretch of timeline.
    pub fn reach(&self, d: Ticks) -> Ticks {
        if self.speed == 1.0 { d } else { (d as f64 * self.speed).round() as i64 }
    }
    /// End of the source part in use, whichever way it plays. A held frame covers one tick.
    pub fn source_out(&self) -> Ticks {
        self.source_in + self.reach(self.duration).max(1)
    }
    /// Source instant on screen at `t`.
    pub fn source_at(&self, t: Ticks) -> Ticks {
        let d = self.reach(t - self.start);
        // Backwards, a frame is on screen until the moment it begins, so look a little before it.
        if self.reverse { self.source_out() - d - TICKS_PER_SECOND / 250 } else { self.source_in + d }
    }
    /// Timeline instants at which the source part `[from, to)` plays.
    pub fn plays(&self, from: Ticks, to: Ticks) -> (Ticks, Ticks) {
        if self.speed == 0.0 {
            return (self.start, self.end());
        }
        let back = |d: Ticks| if self.speed == 1.0 { d } else { (d as f64 / self.speed).round() as i64 };
        let (a, b) = if self.reverse { (self.source_out() - to, self.source_out() - from) } else { (from - self.source_in, to - self.source_in) };
        // Rounding must not carry material that is in the clip over its edge.
        let inside = |d: Ticks| if d <= self.source_out() - self.source_in { back(d).min(self.duration) } else { back(d) };
        (self.start + inside(a), self.start + inside(b))
    }
    /// Source part that plays between two timeline instants.
    pub fn uses(&self, from: Ticks, to: Ticks) -> (Ticks, Ticks) {
        let (a, b) = (self.reach(from - self.start), self.reach(to - self.start));
        let (a, b) = if self.reverse { (self.source_out() - b, self.source_out() - a) } else { (self.source_in + a, self.source_in + b) };
        (a, b.max(a + 1))
    }
    /// Takes `d` off the start. Negative brings it back.
    pub fn trim_head(&mut self, d: Ticks) {
        if !self.reverse {
            self.source_in += self.reach(d);
        }
        self.start += d;
        self.duration -= d;
        self.shift_keys(-d);
    }
    /// Takes `d` off the end. Negative brings it back.
    pub fn trim_tail(&mut self, d: Ticks) {
        if self.reverse {
            self.source_in += self.reach(d);
        }
        self.duration -= d;
    }
    pub fn contains(&self, t: Ticks) -> bool {
        self.start <= t && t < self.end()
    }
    pub fn asset_id(&self) -> Option<&str> {
        match &self.content {
            Content::Media { asset_id } => Some(asset_id),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Content {
    #[serde(rename_all = "camelCase")]
    Media { asset_id: String },
    Text(TextContent),
    /// A colour or a gradient that fills the canvas.
    Solid(Solid),
    /// Has no picture of its own. Its transform, look and keyframes act on everything below it,
    /// which makes it the camera of the film.
    Adjust,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Solid {
    pub color: String,
    /// Second colour of a gradient. Empty for one colour.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub to: String,
    /// Direction of the gradient in degrees. 0 goes down, 90 to the left.
    #[serde(skip_serializing_if = "is_default")]
    pub angle: f64,
    /// Width of the shape divided by its height. 0 takes the canvas.
    #[serde(skip_serializing_if = "is_default")]
    pub aspect: f64,
}

impl Default for Solid {
    fn default() -> Self {
        Self { color: "#000000".into(), to: String::new(), angle: 0.0, aspect: 0.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TextContent {
    pub text: String,
    #[serde(default)]
    pub style: TextStyle,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Fit {
    /// The whole picture is visible.
    #[default]
    Contain,
    /// The canvas is filled, edges may be cut.
    Cover,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Transform {
    pub fit: Fit,
    /// Offset of the centre as a fraction of canvas width (right is positive).
    pub x: f64,
    /// Offset of the centre as a fraction of canvas height (down is positive).
    pub y: f64,
    /// 1 is the fitted size.
    pub scale: f64,
    /// Clockwise degrees.
    pub rotation: f64,
    /// Degrees the top leans away from the viewer.
    #[serde(skip_serializing_if = "is_default")]
    pub tilt_x: f64,
    /// Degrees the right side turns away from the viewer.
    #[serde(skip_serializing_if = "is_default")]
    pub tilt_y: f64,
}

impl Default for Transform {
    fn default() -> Self {
        Self { fit: Fit::Contain, x: 0.0, y: 0.0, scale: 1.0, rotation: 0.0, tilt_x: 0.0, tilt_y: 0.0 }
    }
}

/// Fractions of the source removed from each edge.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Crop {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct TextStyle {
    pub font: String,
    /// Letter size as a fraction of canvas height.
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
    /// Hex colour, RRGGBB or RRGGBBAA after a #.
    pub color: String,
    /// Box behind the text. Empty for none.
    pub background: String,
    pub outline: String,
    /// Outline width as a fraction of the letter size.
    pub outline_width: f64,
    pub align: Align,
    /// Centre of the block on the canvas, 0 to 1.
    pub x: f64,
    pub y: f64,
    /// Widest line as a fraction of canvas width.
    pub max_width: f64,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            font: "IBM Plex Sans".into(),
            size: 0.05,
            bold: true,
            italic: false,
            color: "#FFFFFF".into(),
            background: String::new(),
            outline: "#000000".into(),
            outline_width: 0.08,
            align: Align::Center,
            x: 0.5,
            y: 0.88,
            max_width: 0.86,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Caption {
    pub id: String,
    pub start: Ticks,
    pub end: Ticks,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Author {
    User,
    Agent,
}

/// Rectangle in 0 to 1 coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Region {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// A note pinned to a frame or a range. `anchor` records what was marked and never changes on its
/// own. `placement` is recomputed after every edit and says where that material is now.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Annotation {
    pub id: String,
    pub text: String,
    pub author: Author,
    pub created_at: String,
    pub anchor: Anchor,
    pub placement: Placement,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<Resolution>,
    /// Identity in the system the note was imported from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<NoteOrigin>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Anchor {
    pub sequence_id: String,
    /// Project revision the author was looking at.
    pub revision: u64,
    pub timeline_start: Ticks,
    /// Exclusive. One frame after the start for a single-frame note.
    pub timeline_end: Ticks,
    /// True when the note marks a range instead of one frame.
    pub range: bool,
    /// Marked source material, one piece per clip under the mark. Empty when nothing was there.
    pub pieces: Vec<AnchorPiece>,
    /// Marked area of the picture, in canvas coordinates at the time of writing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<Region>,
    /// The same area in coordinates of the source picture of the first piece.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_region: Option<Region>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnchorPiece {
    pub clip_id: String,
    pub lineage: String,
    /// None for generated content such as titles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    pub source_start: Ticks,
    pub source_end: Ticks,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum LinkState {
    /// All marked material is on the timeline.
    Attached,
    /// Some of the marked range was cut away.
    Partial,
    /// The clip is there but now shows other material, for example a newer take.
    SourceReplaced,
    /// The marked material is no longer on the timeline.
    Detached,
    /// The note was made over an empty spot and marks time only.
    TimelineOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum DetachReason {
    ClipDeleted,
    TrimmedOut,
    SequenceDeleted,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Placement {
    pub link: LinkState,
    /// Current position. For a detached note, the last position it had.
    pub timeline_start: Ticks,
    pub timeline_end: Ticks,
    /// Where the marked material plays now.
    pub segments: Vec<Segment>,
    /// Marked area in current canvas coordinates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<Region>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detached: Option<Detached>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub clip_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    pub timeline_start: Ticks,
    pub timeline_end: Ticks,
    pub source_start: Ticks,
    pub source_end: Ticks,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Detached {
    pub reason: DetachReason,
    /// Revision that removed the material.
    pub revision: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Resolution {
    pub by: Author,
    pub at: String,
    /// Revision in which the note was closed.
    pub revision: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NoteOrigin {
    pub system: String,
    pub id: String,
    pub shot_id: String,
    pub take: u32,
    pub local_frame: i64,
    pub film_frame: i64,
}

impl Project {
    pub fn new(id: String, title: &str, width: u32, height: u32, rate: Rate) -> Self {
        let mut p = Self {
            schema: SCHEMA.into(),
            schema_version: SCHEMA_VERSION,
            id,
            title: title.into(),
            revision: 1,
            next_id: 1,
            active_sequence: String::new(),
            assets: vec![],
            scenes: vec![],
            shots: vec![],
            transcripts: vec![],
            sequences: vec![],
            annotations: vec![],
            imports: vec![],
        };
        let seq = p.blank_sequence("Main", width, height, rate);
        p.active_sequence = seq.id.clone();
        p.sequences.push(seq);
        p
    }
    pub fn alloc(&mut self, prefix: &str) -> String {
        let id = format!("{prefix}{}", self.next_id);
        self.next_id += 1;
        id
    }
    pub fn blank_sequence(&mut self, name: &str, width: u32, height: u32, rate: Rate) -> Sequence {
        let id = self.alloc("s");
        let tracks = [("V1", TrackKind::Video), ("V2", TrackKind::Video), ("A1", TrackKind::Audio), ("A2", TrackKind::Audio)]
            .map(|(name, kind)| self.blank_track(name, kind))
            .to_vec();
        Sequence { id, name: name.into(), width, height, rate, tracks, captions: vec![], caption_style: TextStyle::default() }
    }
    pub fn blank_track(&mut self, name: &str, kind: TrackKind) -> Track {
        Track {
            id: self.alloc("t"),
            kind,
            name: name.into(),
            hidden: false,
            muted: false,
            solo: false,
            locked: false,
            gain_db: 0.0,
            duck: None,
            clips: vec![],
        }
    }
    pub fn asset(&self, id: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.id == id)
    }
    pub fn sequence(&self, id: &str) -> Option<&Sequence> {
        self.sequences.iter().find(|s| s.id == id)
    }
    pub fn active(&self) -> &Sequence {
        self.sequence(&self.active_sequence).unwrap_or(&self.sequences[0])
    }
    /// Sequence and track indices of a clip.
    pub fn locate(&self, clip_id: &str) -> Option<(usize, usize, usize)> {
        self.sequences.iter().enumerate().find_map(|(s, seq)| seq.locate(clip_id).map(|(t, c)| (s, t, c)))
    }
    pub fn clip(&self, clip_id: &str) -> Option<&Clip> {
        self.locate(clip_id).map(|(s, t, c)| &self.sequences[s].tracks[t].clips[c])
    }
    pub fn transcript(&self, asset_id: &str) -> Option<&Transcript> {
        self.transcripts.iter().find(|t| t.asset_id == asset_id).map(|t| &**t)
    }
}

impl Sequence {
    pub fn duration(&self) -> Ticks {
        let clips = self.tracks.iter().filter_map(|t| t.clips.last()).map(Clip::end);
        clips.chain(self.captions.iter().map(|c| c.end)).max().unwrap_or(0)
    }
    pub fn locate(&self, clip_id: &str) -> Option<(usize, usize)> {
        self.tracks.iter().enumerate().find_map(|(t, track)| track.clips.iter().position(|c| c.id == clip_id).map(|c| (t, c)))
    }
    pub fn clip(&self, clip_id: &str) -> Option<&Clip> {
        self.locate(clip_id).map(|(t, c)| &self.tracks[t].clips[c])
    }
    pub fn track(&self, id: &str) -> Option<&Track> {
        self.tracks.iter().find(|t| t.id == id)
    }
    pub fn linked(&self, clip_id: &str) -> Vec<String> {
        let Some(link) = self.clip(clip_id).and_then(|c| c.link.clone()) else { return vec![clip_id.into()] };
        let mut ids = vec![clip_id.to_string()];
        ids.extend(self.clips().filter(|c| c.link.as_ref() == Some(&link) && c.id != clip_id).map(|c| c.id.clone()));
        ids
    }
    pub fn clips(&self) -> impl Iterator<Item = &Clip> {
        self.tracks.iter().flat_map(|t| &t.clips)
    }
}

impl Track {
    pub fn clip_at(&self, t: Ticks) -> Option<&Clip> {
        let i = self.clips.partition_point(|c| c.start <= t);
        i.checked_sub(1).map(|i| &self.clips[i]).filter(|c| c.contains(t))
    }
    /// First clip that overlaps the range and is not in `ignore`.
    pub fn collision(&self, start: Ticks, end: Ticks, ignore: &[String]) -> Option<&Clip> {
        self.clips.iter().find(|c| c.start < end && c.end() > start && !ignore.contains(&c.id))
    }
    pub fn insert(&mut self, clip: Clip) {
        let i = self.clips.partition_point(|c| c.start < clip.start);
        self.clips.insert(i, clip);
    }
}
