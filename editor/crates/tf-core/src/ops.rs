// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Every edit there is. The desktop UI, the CLI and MCP agents all send these operations.

use crate::annotate::{self, Mark};
use crate::captions::{group_words, words_on_timeline};
use crate::error::{CoreError, Result};
use crate::geometry::place;
use crate::model::*;
use crate::motion::*;
use crate::presets::{Plan, Preset, movement};
use crate::time::{Rate, TICKS_PER_SECOND, Ticks, TimeArg, seconds_label};
use crate::validate::{source_limit, validate};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Ripple {
    /// Leave a gap.
    #[default]
    None,
    /// Close the gap on the edited tracks only.
    Tracks,
    /// Close the gap everywhere: other tracks, captions and time-only notes move along.
    /// Time under an overlay or a sound effect stays while a picture below still plays there.
    All,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Placing {
    /// Refuse when the spot is taken.
    #[default]
    Place,
    /// Cut away whatever is underneath.
    Overwrite,
    /// Push everything after this point to the right.
    Insert,
}

fn capital(text: &str) -> String {
    let mut c = text.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// One edit. Times take "120f", "12.5s", "hh:mm:ss:ff" or ticks. Timeline times snap to frames.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all_fields = "camelCase", deny_unknown_fields)]
#[allow(clippy::large_enum_variant)]
pub enum Op {
    /// Put an asset on the timeline. Defaults: whole source, after the last clip of the track, with linked sound.
    #[serde(rename = "clip.insert")]
    ClipInsert {
        asset_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        track_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start: Option<TimeArg>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source_in: Option<TimeArg>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        duration: Option<TimeArg>,
        /// False leaves the sound of a video out.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        audio: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        audio_track_id: Option<String>,
        #[serde(default)]
        mode: Placing,
    },
    /// Add a title clip.
    #[serde(rename = "text.add")]
    TextAdd {
        text: String,
        start: TimeArg,
        duration: TimeArg,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        track_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<TextStyle>")]
        style: Option<Map<String, Value>>,
    },
    /// Cut a clip and its linked sound. The left part keeps its id, the new right part comes back first in `created`.
    #[serde(rename = "clip.split")]
    ClipSplit { clip_id: String, at: TimeArg },
    /// Set new timeline edges. Moving an edge outwards reveals more source.
    #[serde(rename = "clip.trim")]
    ClipTrim {
        clip_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start: Option<TimeArg>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        end: Option<TimeArg>,
        #[serde(default)]
        ripple: Ripple,
    },
    /// Move clips with their linked partners. `start` places the first one, `by` shifts all.
    #[serde(rename = "clip.move")]
    ClipMove {
        clip_ids: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start: Option<TimeArg>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<TimeArg>,
        /// Target track of the first clip. Its linked sound takes a free track when its own is occupied.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        track_id: Option<String>,
        #[serde(default)]
        overwrite: bool,
    },
    #[serde(rename = "clip.delete")]
    ClipDelete {
        clip_ids: Vec<String>,
        #[serde(default)]
        ripple: Ripple,
        /// Keep linked partners.
        #[serde(default)]
        unlinked: bool,
    },
    /// Change properties. Only the given fields change. `transform` and `style` merge.
    #[serde(rename = "clip.set")]
    ClipSet {
        clip_ids: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<Transform>")]
        transform: Option<Map<String, Value>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        crop: Option<Crop>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        opacity: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gain_db: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fade_in: Option<TimeArg>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fade_out: Option<TimeArg>,
        /// -1 left, 1 right.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pan: Option<f64>,
        /// Colour and lens effects.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<Look>")]
        look: Option<Map<String, Value>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<Mask>")]
        mask: Option<Map<String, Value>>,
        /// Green screen.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<ChromaKey>")]
        key: Option<Map<String, Value>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        blend: Option<Blend>,
        /// 0 to 1, 0.5 looks like film.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        motion_blur: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<TextStyle>")]
        style: Option<Map<String, Value>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<Solid>")]
        solid: Option<Map<String, Value>>,
    },
    /// Keyframes of one property. Times count from the start of the clip, negative ones from its end.
    /// They replace the keys between the first and the last given, `replace` drops all others too. No keys clears the property.
    #[serde(rename = "clip.keys")]
    ClipKeys {
        clip_id: String,
        property: Property,
        #[serde(default)]
        keys: Vec<KeyArg>,
        #[serde(default)]
        replace: bool,
    },
    /// Write the keyframes of a ready-made movement. Defaults: entrances at the start, exits at the end, camera moves over the whole clip.
    #[serde(rename = "clip.animate")]
    ClipAnimate {
        clip_ids: Vec<String>,
        preset: Preset,
        /// From the start of the clip, or from its end when negative.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start: Option<TimeArg>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        duration: Option<TimeArg>,
        /// Strength. 0.25 zooms by a quarter, `orbit` takes degrees.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        amount: Option<f64>,
        #[serde(default)]
        direction: Direction,
        /// Where `focus` goes, in fractions of the canvas.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        region: Option<Region>,
        /// `focus` returns after this long.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hold: Option<TimeArg>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ease: Option<Ease>,
    },
    /// Transition from the previous adjacent clip, centred on the cut. "0f" removes it. Linked sound fades across.
    #[serde(rename = "clip.transition")]
    ClipTransition {
        clip_id: String,
        duration: TimeArg,
        #[serde(default)]
        kind: TransitionKind,
        #[serde(default)]
        direction: Direction,
        /// For `dip`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ease: Option<Ease>,
    },
    /// Play faster, slower or backwards, with linked sound at its natural pitch. Give `speed` or the `duration` to fill.
    #[serde(rename = "clip.speed")]
    ClipSpeed {
        clip_id: String,
        /// 2 is twice as fast.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        speed: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        duration: Option<TimeArg>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reverse: Option<bool>,
        #[serde(default = "ripple_all")]
        ripple: Ripple,
    },
    /// Hold the frame at `at` for `duration`. What follows on the same track moves on.
    #[serde(rename = "clip.freeze")]
    ClipFreeze { clip_id: String, at: TimeArg, duration: TimeArg },
    /// Copy looks and movement from one clip to others.
    #[serde(rename = "clip.paste")]
    ClipPaste {
        from: String,
        clip_ids: Vec<String>,
        /// All of them when left out.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        what: Option<Vec<Trait>>,
    },
    /// Fill the canvas with a colour or gradient, for backgrounds and shapes.
    #[serde(rename = "solid.add")]
    SolidAdd {
        start: TimeArg,
        duration: TimeArg,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        track_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<Solid>")]
        solid: Option<Map<String, Value>>,
    },
    /// Add a camera: its transform, look and keyframes act on the whole picture below it.
    #[serde(rename = "camera.add")]
    CameraAdd {
        start: TimeArg,
        duration: TimeArg,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        track_id: Option<String>,
    },
    /// Tie clips together or free them.
    #[serde(rename = "clip.link")]
    ClipLink { clip_ids: Vec<String>, linked: bool },
    /// Show another take of the same shot. `wholeTake` adopts its full length and ripples.
    #[serde(rename = "clip.take")]
    ClipTake {
        clip_id: String,
        take: u32,
        #[serde(default)]
        whole_take: bool,
    },
    /// Remove a stretch of time. Default: every unlocked track, gap closed.
    /// Show another asset in the same place. Movement, look, transition and speed stay. Puts a
    /// finished picture where a rough version was. Linked sound follows if the new asset has sound.
    #[serde(rename = "clip.swap")]
    ClipSwap {
        clip_id: String,
        asset_id: String,
        /// First source moment, unchanged by default.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source_in: Option<TimeArg>,
        /// Use the whole new asset and move what follows. By default the length stays.
        #[serde(default)]
        whole: bool,
    },
    #[serde(rename = "range.delete")]
    RangeDelete {
        start: TimeArg,
        end: TimeArg,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        track_ids: Option<Vec<String>>,
        #[serde(default = "ripple_all")]
        ripple: Ripple,
    },
    /// Open empty time on every unlocked track.
    #[serde(rename = "gap.insert")]
    GapInsert { at: TimeArg, duration: TimeArg },
    #[serde(rename = "caption.add")]
    CaptionAdd { start: TimeArg, end: TimeArg, text: String },
    #[serde(rename = "caption.update")]
    CaptionUpdate {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start: Option<TimeArg>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        end: Option<TimeArg>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    #[serde(rename = "caption.delete")]
    CaptionDelete { ids: Vec<String> },
    /// Build captions from the transcript of the clips in range, replacing captions there.
    #[serde(rename = "caption.generate")]
    CaptionGenerate {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start: Option<TimeArg>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        end: Option<TimeArg>,
        /// Longest caption, 42 by default.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_chars: Option<usize>,
    },
    #[serde(rename = "caption.style")]
    CaptionStyle {
        #[schemars(with = "TextStyle")]
        style: Map<String, Value>,
    },
    #[serde(rename = "track.add")]
    TrackAdd {
        kind: TrackKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    #[serde(rename = "track.set")]
    TrackSet {
        track_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gain_db: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        muted: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        solo: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hidden: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        locked: Option<bool>,
    },
    /// Remove a track with everything on it.
    #[serde(rename = "track.delete")]
    TrackDelete { track_id: String },
    /// Lower a track while others are audible, typically music under narration. amountDb 0 removes it.
    #[serde(rename = "audio.duck")]
    AudioDuck {
        track_id: String,
        by: Vec<String>,
        /// Negative, for example -12.
        amount_db: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        threshold_db: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        attack: Option<TimeArg>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        release: Option<TimeArg>,
    },
    /// New sequence, empty or a copy in another format. `fill` makes full-frame clips cover the new canvas.
    #[serde(rename = "sequence.add")]
    SequenceAdd {
        name: String,
        width: u32,
        height: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rate: Option<Rate>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        copy_of: Option<String>,
        #[serde(default)]
        fill: bool,
    },
    #[serde(rename = "sequence.set")]
    SequenceSet {
        sequence_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        width: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        height: Option<u32>,
        /// Only while the sequence is empty.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rate: Option<Rate>,
    },
    #[serde(rename = "sequence.activate")]
    SequenceActivate { sequence_id: String },
    #[serde(rename = "sequence.delete")]
    SequenceDelete { sequence_id: String },
    #[serde(rename = "project.rename")]
    ProjectRename { title: String },
    /// Forget an unused asset. The file stays on disk.
    #[serde(rename = "asset.delete")]
    AssetDelete { asset_id: String },
    /// Pin a note to one frame (`at`) or a range (`start`, `end`), optionally to an area of the picture.
    #[serde(rename = "annotation.add")]
    AnnotationAdd {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<TimeArg>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start: Option<TimeArg>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        end: Option<TimeArg>,
        /// Canvas fractions: x, y, w, h from 0 to 1.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        region: Option<Region>,
        /// Defaults to the topmost picture under the mark.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        clip_id: Option<String>,
    },
    #[serde(rename = "annotation.update")]
    AnnotationUpdate { id: String, text: String },
    /// Close a note once its request is done. `note` says what was changed.
    #[serde(rename = "annotation.resolve")]
    AnnotationResolve {
        id: String,
        #[serde(default)]
        note: String,
    },
    #[serde(rename = "annotation.reopen")]
    AnnotationReopen { id: String },
    /// Pin an existing note to the material at a new place.
    #[serde(rename = "annotation.relink")]
    AnnotationRelink {
        id: String,
        at: TimeArg,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        clip_id: Option<String>,
    },
    #[serde(rename = "annotation.delete")]
    AnnotationDelete { id: String },
}

fn ripple_all() -> Ripple {
    Ripple::All
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeyArg {
    pub at: TimeArg,
    pub value: f64,
    /// Way to the next key, a name or [x1, y1, x2, y2].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ease: Option<Ease>,
}

/// What `clip.paste` copies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Trait {
    Transform,
    Crop,
    Look,
    Mask,
    Key,
    Blend,
    Opacity,
    Motion,
    MotionBlur,
    Fades,
    Sound,
    Style,
}

/// An operation with an optional name. Later steps refer to its first new id as "$name", or "$name.1" for the second.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub label: Option<String>,
    pub op: Op,
}

impl From<Op> for Step {
    fn from(op: Op) -> Self {
        Step { label: None, op }
    }
}

impl<'de> Deserialize<'de> for Step {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let mut map = Map::deserialize(d)?;
        let label = match map.remove("as") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) if !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') => Some(s),
            Some(_) => return Err(D::Error::custom("\"as\" must be a short name made of letters and digits")),
        };
        let kind = map.get("type").and_then(Value::as_str).unwrap_or("(no type)").to_string();
        let op = serde_json::from_value(Value::Object(map)).map_err(|e| D::Error::custom(format!("{kind}: {e}")))?;
        Ok(Step { label, op })
    }
}

impl Serialize for Step {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut v = serde_json::to_value(&self.op).map_err(serde::ser::Error::custom)?;
        if let Some(l) = &self.label {
            v["as"] = json!(l);
        }
        v.serialize(s)
    }
}

/// Kept open on purpose: the full list would repeat in every tool that takes operations.
impl JsonSchema for Step {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Step".into()
    }
    fn inline_schema() -> bool {
        true
    }
    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({ "type": "object", "properties": { "type": { "type": "string" }, "as": { "type": "string" } }, "required": ["type"] })
    }
}

/// Names an enum can take. Those with a description of their own are listed apart from the others.
fn choices(d: &Value) -> Vec<String> {
    let list = |v: &Value| v["enum"].as_array().cloned().unwrap_or_else(|| vec![v["const"].clone()]);
    let all: Vec<Value> = d["oneOf"].as_array().map_or_else(|| list(d), |one| one.iter().flat_map(list).collect());
    all.iter().filter_map(|x| x.as_str().map(String::from)).collect()
}

/// "clipId, start?, ripple?:none|tracks|all"
fn fields(object: &Value, defs: &Value) -> String {
    let required: Vec<&str> = object["required"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let kind = |v: &Value| {
        let v = v["anyOf"].get(0).unwrap_or(v);
        let many = v["items"].is_object();
        let v = if many { &v["items"] } else { v };
        let Some(name) = v["$ref"].as_str().and_then(|r| r.rsplit('/').next()) else { return String::new() };
        let what = match choices(&defs[name]) {
            list if !list.is_empty() => list.join("|"),
            _ if name == "Time" => return String::new(),
            _ => name.to_string(),
        };
        if many { format!(":[{what}]") } else { format!(":{what}") }
    };
    let props = object["properties"].as_object().into_iter().flatten().filter(|(k, _)| *k != "type");
    props.map(|(k, v)| format!("{k}{}{}", if required.contains(&k.as_str()) { "" } else { "?" }, kind(v))).collect::<Vec<_>>().join(", ")
}

/// Name, signature such as `clip.split(clipId, at)` and description of every operation,
/// generated from the types.
pub fn signatures() -> Vec<(String, String, String)> {
    let schema = schemars::schema_for!(Op).to_value();
    let list = schema["oneOf"].as_array().into_iter().flatten();
    list.map(|op| {
        let name = op["properties"]["type"]["const"].as_str().unwrap_or_default().to_string();
        let line = format!("{name}({})", fields(op, &schema["$defs"]));
        (name, line, op["description"].as_str().unwrap_or_default().to_string())
    })
    .collect()
}

/// Fields of the objects that operations take.
pub fn shapes() -> std::collections::BTreeMap<String, String> {
    let schema = schemars::schema_for!(Op).to_value();
    let defs = &schema["$defs"];
    let mut all: std::collections::BTreeMap<_, _> =
        defs.as_object().into_iter().flatten().filter(|(_, d)| d["properties"].is_object()).map(|(k, d)| (k.clone(), fields(d, defs))).collect();
    all.insert("Ease".into(), format!("{} or [x1, y1, x2, y2]", choices(&defs["Curve"]).join("|")));
    all
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    /// New ids per operation, in the order the operations were given.
    pub created: Vec<Created>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct Created {
    pub op: usize,
    pub ids: Vec<String>,
}

/// Who is editing and when. The core has no clock of its own, so replays are deterministic.
#[derive(Clone, Debug)]
pub struct Stamp {
    pub author: Author,
    pub at: String,
}

struct Ctx<'a> {
    p: Project,
    stamp: &'a Stamp,
    labels: HashMap<String, Vec<String>>,
    created: Vec<String>,
    warnings: Vec<String>,
}

/// Applies all steps or none. The result carries the next revision number.
pub fn apply(project: &Project, steps: &[Step], stamp: &Stamp) -> Result<(Project, Outcome)> {
    if steps.is_empty() {
        return Err(CoreError::invalid("No operations given"));
    }
    if steps.len() > 1000 {
        return Err(CoreError::invalid("At most 1000 operations per batch"));
    }
    let mut ctx = Ctx { p: project.clone(), stamp, labels: HashMap::new(), created: vec![], warnings: vec![] };
    ctx.p.revision = project.revision + 1;
    let mut out = Outcome::default();
    for (i, step) in steps.iter().enumerate() {
        let at = |mut e: CoreError| {
            let mut d = e.details.take().unwrap_or_else(|| json!({}));
            d["op"] = json!(i);
            e.with(d)
        };
        ctx.run(&step.op).map_err(at)?;
        validate(&ctx.p).map_err(at)?;
        let revision = ctx.p.revision;
        annotate::refresh(&mut ctx.p, revision);
        let ids = std::mem::take(&mut ctx.created);
        if let Some(label) = &step.label {
            ctx.labels.insert(label.clone(), ids.clone());
        }
        if !ids.is_empty() {
            out.created.push(Created { op: i, ids });
        }
    }
    out.warnings = ctx.warnings;
    Ok((ctx.p, out))
}

fn merge<T: Serialize + for<'d> Deserialize<'d>>(base: &T, patch: &Map<String, Value>, what: &str) -> Result<T> {
    let mut v = serde_json::to_value(base).unwrap();
    for (k, x) in patch {
        v[k] = x.clone();
    }
    serde_json::from_value(v).map_err(|e| CoreError::invalid(format!("{what}: {e}")))
}

fn within(name: &str, v: f64, lo: f64, hi: f64) -> Result<f64> {
    if (lo..=hi).contains(&v) { Ok(v) } else { Err(CoreError::invalid(format!("{name} must be between {lo} and {hi}"))) }
}

fn check_property(p: Property, v: f64) -> Result<()> {
    let (lo, hi) = p.range();
    within(&p.name(), v, lo, hi).map(|_| ())
}

fn check_clip(c: &Clip) -> Result<()> {
    let mut state = c.base();
    for p in Property::ALL {
        check_property(p, *state.slot(p))?;
    }
    within("cropLeft + cropRight", c.crop.left + c.crop.right, 0.0, 0.98)?;
    within("cropTop + cropBottom", c.crop.top + c.crop.bottom, 0.0, 0.98)?;
    within("mask.feather", c.mask.feather, 0.0, 1.0)?;
    within("motionBlur", c.motion_blur, 0.0, 1.0)?;
    for (name, v) in [("key.tolerance", c.key.tolerance), ("key.softness", c.key.softness), ("key.spill", c.key.spill)] {
        within(name, v, 0.0, 1.0)?;
    }
    if !c.key.color.is_empty() && parse_color(&c.key.color).is_none() {
        return Err(CoreError::invalid("key.color must be #RRGGBB, or empty for none"));
    }
    if let Content::Solid(s) = &c.content {
        if parse_color(&s.color).is_none() || !s.to.is_empty() && parse_color(&s.to).is_none() {
            return Err(CoreError::invalid("solid.color and solid.to must be #RRGGBB or #RRGGBBAA"));
        }
        within("solid.aspect", s.aspect, 0.0, 100.0)?;
        within("solid.angle", s.angle, -3600.0, 3600.0)?;
    }
    Ok(())
}

/// Picture and sound have their own properties.
fn suits(p: Property, kind: TrackKind, c: &Clip) -> Result<()> {
    let fits = match p {
        Property::Reveal => matches!(c.content, Content::Text(_)),
        _ => p.is_sound() == (kind == TrackKind::Audio),
    };
    if fits {
        return Ok(());
    }
    Err(CoreError::invalid(match kind {
        TrackKind::Audio => format!("{} is sound and has no {}", c.id, p.name()),
        TrackKind::Video if p.is_sound() => format!("{} is a picture. Set {} on its linked sound clip", c.id, p.name()),
        TrackKind::Video => format!("{} is not a title", c.id),
    }))
}

pub fn parse_color(c: &str) -> Option<[u8; 4]> {
    let hex = c.strip_prefix('#').filter(|h| h.is_ascii() && (h.len() == 6 || h.len() == 8))?;
    let byte = |i: usize| hex.get(i..i + 2).map_or(Some(255), |s| u8::from_str_radix(s, 16).ok());
    Some([byte(0)?, byte(2)?, byte(4)?, byte(6)?])
}

fn check_style(s: &TextStyle) -> Result<()> {
    within("style.size", s.size, 0.005, 1.0)?;
    within("style.outlineWidth", s.outline_width, 0.0, 0.5)?;
    within("style.x", s.x, -1.0, 2.0)?;
    within("style.y", s.y, -1.0, 2.0)?;
    within("style.maxWidth", s.max_width, 0.05, 2.0)?;
    for (name, c) in [("color", &s.color), ("background", &s.background), ("outline", &s.outline)] {
        if parse_color(c).is_none() && !(c.is_empty() && name != "color") {
            return Err(CoreError::invalid(format!("style.{name} must be #RRGGBB or #RRGGBBAA")));
        }
    }
    Ok(())
}

fn check_text(text: &str, max: usize) -> Result<String> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > max {
        return Err(CoreError::invalid(format!("Text must have 1 to {max} characters")));
    }
    if text.chars().any(|c| c.is_control() && c != '\n') {
        return Err(CoreError::invalid("Text contains control characters"));
    }
    Ok(text.into())
}

/// A caption cut down to a sliver would only flash on the screen, so it goes with the rest.
fn legible(was: Ticks, left: Ticks, rate: Rate) -> bool {
    left == was || left >= (TICKS_PER_SECOND / 4).max(rate.frame_ticks())
}

fn clamp_fades(c: &mut Clip) {
    c.fade_in = c.fade_in.min(c.duration);
    c.fade_out = c.fade_out.min(c.duration - c.fade_in);
}

/// Sorted spans without overlaps. Touching ones become one.
fn merged(mut spans: Vec<(Ticks, Ticks)>) -> Vec<(Ticks, Ticks)> {
    spans.sort_unstable();
    let mut out: Vec<(Ticks, Ticks)> = vec![];
    for (a, b) in spans {
        match out.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// New position of an instant once `[a, b)` is gone.
fn closed(t: Ticks, a: Ticks, b: Ticks) -> Ticks {
    if t < a { t } else { a.max(t - (b - a)) }
}

fn alloc(next: &mut u64, prefix: &str) -> String {
    let id = format!("{prefix}{next}");
    *next += 1;
    id
}

/// Cuts clip `i` at `t` and returns the new right part's index.
fn cut(track: &mut Track, i: usize, t: Ticks, next: &mut u64) -> usize {
    let mut right = track.clips[i].clone();
    let left = &mut track.clips[i];
    right.id = alloc(next, "c");
    right.trim_head(t - left.start);
    left.trim_tail(left.end() - t);
    (right.fade_in, right.crossfade, right.transition) = (0, 0, Transition::default());
    left.fade_out = 0;
    clamp_fades(left);
    clamp_fades(&mut right);
    track.clips.insert(i + 1, right);
    i + 1
}

impl Ctx<'_> {
    fn id(&self, given: &str) -> Result<String> {
        let Some(name) = given.strip_prefix('$') else { return Ok(given.into()) };
        let (label, n) = name.split_once('.').map_or((name, 0), |(l, n)| (l, n.parse().unwrap_or(usize::MAX)));
        let ids = self.labels.get(label).ok_or_else(|| CoreError::invalid(format!("No earlier operation is named '{label}'")))?;
        ids.get(n).cloned().ok_or_else(|| CoreError::invalid(format!("'{given}' has no such new id. It created {}", ids.len())))
    }
    fn ids(&self, given: &[String]) -> Result<Vec<String>> {
        if given.is_empty() {
            return Err(CoreError::invalid("Give at least one id"));
        }
        let mut out: Vec<String> = vec![];
        for id in given {
            let id = self.id(id)?;
            if !out.contains(&id) {
                out.push(id);
            }
        }
        Ok(out)
    }
    fn active(&self) -> usize {
        self.p.sequences.iter().position(|s| s.id == self.p.active_sequence).unwrap_or(0)
    }
    fn find(&self, clip_id: &str) -> Result<(usize, usize, usize)> {
        let (s, t, c) = self.p.locate(clip_id).ok_or_else(|| CoreError::not_found("Clip", clip_id))?;
        self.unlocked(s, t)?;
        Ok((s, t, c))
    }
    fn unlocked(&self, s: usize, t: usize) -> Result<()> {
        let track = &self.p.sequences[s].tracks[t];
        if track.locked { Err(CoreError::new("track_locked", format!("Track {} is locked", track.name))) } else { Ok(()) }
    }
    fn track(&self, s: usize, id: &str) -> Result<usize> {
        let i = self.p.sequences[s].tracks.iter().position(|t| t.id == id).ok_or_else(|| CoreError::not_found("Track", id))?;
        self.unlocked(s, i)?;
        Ok(i)
    }
    fn frame(&self, s: usize, t: &TimeArg) -> Result<Ticks> {
        let rate = self.p.sequences[s].rate;
        let v = rate.round(t.resolve(rate)?);
        if v < 0 { Err(CoreError::invalid("Time is before the start of the sequence")) } else { Ok(v) }
    }
    fn span(&self, s: usize, start: &TimeArg, end: &TimeArg) -> Result<(Ticks, Ticks)> {
        let (a, b) = (self.frame(s, start)?, self.frame(s, end)?);
        if b <= a { Err(CoreError::invalid("The end must be after the start")) } else { Ok((a, b)) }
    }
    fn overlap(&self, s: usize, hit: &Clip, track: &Track) -> CoreError {
        let r = self.p.sequences[s].rate;
        let (a, b) = (r.frame_at(hit.start), r.frame_at(hit.end()));
        CoreError::new("overlap", format!("{} already occupies {a}f–{b}f on {}", hit.id, track.name))
            .with(json!({ "clipId": hit.id, "start": format!("{a}f"), "end": format!("{b}f"), "track": track.id }))
    }

    /// Empties `[a, b)` on one track, for clips accepted by `which`.
    fn clear(&mut self, s: usize, t: usize, a: Ticks, b: Ticks, which: impl Fn(&Clip) -> bool) {
        let next = &mut self.p.next_id;
        let track = &mut self.p.sequences[s].tracks[t];
        let mut i = 0;
        while i < track.clips.len() {
            if track.clips[i].end() <= a || track.clips[i].start >= b || !which(&track.clips[i]) {
                i += 1;
                continue;
            }
            if track.clips[i].start < a {
                i = cut(track, i, a, next);
            }
            if track.clips[i].end() > b {
                // Keep the id when nothing is left of the clip on the other side.
                let c = &mut track.clips[i];
                c.trim_head(b - c.start);
                (c.fade_in, c.crossfade, c.transition) = (0, 0, Transition::default());
                clamp_fades(c);
                i += 1;
            } else {
                track.clips.remove(i);
            }
        }
    }

    /// After cuts at `at`, linked clips on the right side form their own groups.
    fn relink(&mut self, s: usize, at: Ticks) {
        let seq = &mut self.p.sequences[s];
        let left: HashSet<String> = seq.clips().filter(|c| c.start < at).filter_map(|c| c.link.clone()).collect();
        let mut fresh: HashMap<String, String> = HashMap::new();
        for c in seq.tracks.iter_mut().flat_map(|t| &mut t.clips).filter(|c| c.start >= at) {
            if let Some(link) = c.link.as_mut().filter(|l| left.contains(*l)) {
                *link = fresh.entry(link.clone()).or_insert_with(|| alloc(&mut self.p.next_id, "l")).clone();
            }
        }
    }

    /// Unlocked tracks that must shift together with `tracks` from `at` on, so linked clips stay in step.
    fn in_step(&self, s: usize, tracks: &[usize], at: Ticks) -> Vec<usize> {
        let seq = &self.p.sequences[s];
        let mut set = tracks.to_vec();
        loop {
            let links: HashSet<&String> =
                set.iter().flat_map(|&t| &seq.tracks[t].clips).filter(|c| c.end() > at).filter_map(|c| c.link.as_ref()).collect();
            let more = (0..seq.tracks.len()).find(|t| {
                !set.contains(t) && !seq.tracks[*t].locked && seq.tracks[*t].clips.iter().any(|c| c.link.as_ref().is_some_and(|l| links.contains(l)))
            });
            match more {
                Some(t) => set.push(t),
                None => return set,
            }
        }
    }

    /// Linked groups whose members would shift by different amounts.
    fn torn(&self, s: usize, tracks: &[usize], shift: impl Fn(Ticks) -> Ticks) -> HashSet<String> {
        let mut seen: HashMap<&String, Ticks> = HashMap::new();
        let clips = tracks.iter().flat_map(|&t| &self.p.sequences[s].tracks[t].clips);
        clips
            .filter_map(|c| c.link.as_ref().map(|l| (l, shift(c.start))))
            .filter(|(l, d)| seen.insert(l, *d).is_some_and(|old| old != *d))
            .map(|(l, _)| l.clone())
            .collect()
    }

    /// Parts of the removed time that may be closed on every track: where no picture below the removed clips
    /// plays. Taking away a title, an overlay or a sound effect must not cut the film under it.
    fn closable(&self, s: usize, gone: &[(usize, Ticks, Ticks)]) -> Vec<(Ticks, Ticks)> {
        let tracks = &self.p.sequences[s].tracks;
        let picture = |t: usize| tracks[t].kind == TrackKind::Video;
        let lead: Vec<(Ticks, Ticks)> = gone.iter().filter(|g| picture(g.0)).map(|g| (g.1, g.2)).collect();
        let mut out = vec![];
        for &(t, a, b) in gone {
            let playing = (0..tracks.len()).filter(|&o| picture(o) && (!picture(t) || o < t)).flat_map(|o| &tracks[o].clips);
            let mut busy: Vec<(Ticks, Ticks)> = playing.map(|c| (c.start, c.end())).collect();
            if !picture(t) {
                // The picture it belonged to has decided already.
                busy.extend(&lead);
            }
            busy.sort_unstable();
            let mut from = a;
            for (x, y) in busy {
                if x > from && from < b {
                    out.push((from, x.min(b)));
                }
                from = from.max(y);
            }
            if from < b {
                out.push((from, b));
            }
        }
        merged(out)
    }

    /// Closes the time `[a, b)` on the given tracks, and on captions and notes when `rest`.
    /// Material already removed from it leaves no trace. Unlinked clips that start inside slide to `a`.
    fn close(&mut self, s: usize, a: Ticks, b: Ticks, tracks: &[usize], rest: bool) {
        let rate = self.p.sequences[s].rate;
        let tracks = self.in_step(s, tracks, a);
        let torn = self.torn(s, &tracks, |t| t - closed(t, a, b));
        if !torn.is_empty() {
            for &t in &tracks {
                self.clear(s, t, a, b, |c| c.link.as_ref().is_some_and(|l| torn.contains(l)));
            }
            self.relink(s, a);
        }
        for &t in &tracks {
            let track = &mut self.p.sequences[s].tracks[t];
            for c in &mut track.clips {
                c.start = closed(c.start, a, b);
            }
            let mut i = 0;
            while i + 1 < track.clips.len() {
                let limit = track.clips[i + 1].start;
                let (name, c) = (track.name.clone(), &mut track.clips[i]);
                if c.end() > limit {
                    let lost = rate.frame_at(c.end() - limit);
                    c.trim_tail(c.end() - limit);
                    if c.duration <= 0 {
                        self.warnings.push(format!("{} on {name} had no room left and was removed", c.id));
                        track.clips.remove(i);
                        continue;
                    }
                    self.warnings.push(format!("{} on {name} lost its last {lost} frames to close the gap", c.id));
                    clamp_fades(c);
                }
                i += 1;
            }
        }
        if rest {
            let seq = &mut self.p.sequences[s];
            seq.captions.retain_mut(|c| {
                let was = c.end - c.start;
                (c.start, c.end) = (closed(c.start, a, b), closed(c.end, a, b));
                legible(was, c.end - c.start, rate)
            });
            let id = seq.id.clone();
            annotate::shift(&mut self.p, &id, |t| closed(t, a, b));
        }
    }

    /// Opens `by` ticks at `at`. Clips playing across `at` are cut when `split`, or when their linked
    /// partners would otherwise move away from them.
    fn open(&mut self, s: usize, at: Ticks, by: Ticks, tracks: &[usize], split: bool, rest: bool) {
        let tracks = self.in_step(s, tracks, at);
        let torn = self.torn(s, &tracks, |t| if t >= at { by } else { 0 });
        for &t in &tracks {
            let track = &mut self.p.sequences[s].tracks[t];
            let across = |c: &Clip| c.start < at && c.end() > at && (split || c.link.as_ref().is_some_and(|l| torn.contains(l)));
            if let Some(i) = track.clips.iter().position(across) {
                cut(track, i, at, &mut self.p.next_id);
            }
        }
        self.relink(s, at);
        let seq = &mut self.p.sequences[s];
        for &t in &tracks {
            seq.tracks[t].clips.iter_mut().filter(|c| c.start >= at).for_each(|c| c.start += by);
        }
        if rest {
            for c in seq.captions.iter_mut().filter(|c| c.start >= at) {
                c.start += by;
                c.end += by;
            }
            let id = seq.id.clone();
            annotate::shift(&mut self.p, &id, |t| if t >= at { t + by } else { t });
        }
    }

    fn unlocked_tracks(&self, s: usize) -> Vec<usize> {
        let tracks = &self.p.sequences[s].tracks;
        (0..tracks.len()).filter(|&t| !tracks[t].locked).collect()
    }

    /// Track for a new clip: the given one, or the first of that kind with room.
    fn room(&self, s: usize, kind: TrackKind, given: &Option<String>, span: Option<(Ticks, Ticks)>) -> Result<usize> {
        let tracks = &self.p.sequences[s].tracks;
        if let Some(id) = given {
            let t = self.track(s, &self.id(id)?)?;
            if tracks[t].kind != kind {
                return Err(CoreError::invalid(format!("Track {} does not take this content", tracks[t].name)));
            }
            return Ok(t);
        }
        let open = |t: &&Track| t.kind == kind && !t.locked;
        let free = |t: &Track| span.is_none_or(|(a, b)| t.collision(a, b, &[]).is_none());
        tracks
            .iter()
            .position(|t| open(&t) && free(t))
            .ok_or_else(|| CoreError::new("no_free_track", "No unlocked track has room there. Add a track or give trackId with mode \"overwrite\""))
    }

    fn new_clip(&mut self, content: Content, start: Ticks, duration: Ticks, source_in: Ticks) -> Clip {
        Clip::new(self.p.alloc("c"), content, start, duration, source_in)
    }

    /// Adds content that has no file of its own above everything that plays at the time.
    fn overlay(&mut self, s: usize, content: Content, start: &TimeArg, duration: &TimeArg, track_id: &Option<String>) -> Result<()> {
        let (at, length) = (self.frame(s, start)?, self.frame(s, duration)?);
        if length == 0 {
            return Err(CoreError::invalid("It needs at least one frame"));
        }
        let track = match track_id {
            Some(_) => self.room(s, TrackKind::Video, track_id, Some((at, at + length)))?,
            None => {
                let tracks = &self.p.sequences[s].tracks;
                let videos = tracks.iter().filter(|t| t.kind == TrackKind::Video).count();
                let above = tracks[..videos].iter().rposition(|t| t.locked || t.collision(at, at + length, &[]).is_some()).map_or(0, |i| i + 1);
                if above == videos {
                    self.run(&Op::TrackAdd { kind: TrackKind::Video, name: None })?;
                    self.created.pop();
                }
                if above == videos { videos } else { videos - 1 }
            }
        };
        let clip = self.new_clip(content, at, length, 0);
        check_clip(&clip)?;
        self.created.push(clip.id.clone());
        self.put(s, track, clip, false)
    }

    /// Time inside a clip. Negative counts from its end.
    fn inside(&self, s: usize, c: &Clip, t: &TimeArg) -> Result<Ticks> {
        let rate = self.p.sequences[s].rate;
        let v = rate.round(t.resolve(rate)?);
        let v = if v < 0 { c.duration + v } else { v };
        if (0..=c.duration).contains(&v) { Ok(v) } else { Err(CoreError::invalid(format!("{} is only {} long", c.id, seconds_label(c.duration)))) }
    }

    fn put(&mut self, s: usize, t: usize, clip: Clip, overwrite: bool) -> Result<()> {
        let track = &self.p.sequences[s].tracks[t];
        if let Some(hit) = track.collision(clip.start, clip.end(), &[]) {
            if !overwrite {
                return Err(self.overlap(s, hit, track));
            }
            self.clear(s, t, clip.start, clip.end(), |_| true);
            self.relink(s, clip.start);
        }
        self.p.sequences[s].tracks[t].insert(clip);
        Ok(())
    }

    fn run(&mut self, op: &Op) -> Result<()> {
        let s = self.active();
        match op {
            Op::ClipInsert { asset_id, track_id, start, source_in, duration, audio, audio_track_id, mode } => {
                let asset_id = self.id(asset_id)?;
                let asset = self.p.asset(&asset_id).cloned().ok_or_else(|| CoreError::not_found("Asset", &asset_id))?;
                let rate = self.p.sequences[s].rate;
                let frame = rate.frame_ticks();
                let from = source_in.as_ref().map_or(Ok(0), |t| t.resolve(rate))?;
                let still = asset.kind == AssetKind::Image;
                let available = if still { i64::MAX } else { rate.floor(asset.duration - from) };
                if from < 0 || available < frame {
                    return Err(CoreError::new("source_limit", format!("{asset_id} is {} long", seconds_label(asset.duration))));
                }
                let length = match duration {
                    Some(d) => rate.round(d.resolve(rate)?),
                    None if still => rate.round(5 * crate::time::TICKS_PER_SECOND),
                    None => available,
                };
                if length < frame || length > available {
                    return Err(CoreError::new("source_limit", format!("Duration must be 1 frame to {}", seconds_label(available)))
                        .with(json!({ "available": format!("{}f", rate.frame_at(available)) })));
                }
                let kind = if asset.kind == AssetKind::Audio { TrackKind::Audio } else { TrackKind::Video };
                let sound = kind == TrackKind::Video && asset.audio.is_some() && audio.unwrap_or(true);
                let mut at = start.as_ref().map(|t| self.frame(s, t)).transpose()?;
                let span = at.filter(|_| *mode == Placing::Place).map(|a| (a, a + length));
                let track = self.room(s, kind, track_id, span)?;
                if at.is_none() {
                    at = Some(self.p.sequences[s].tracks[track].clips.last().map_or(0, Clip::end));
                }
                let at = at.unwrap();
                if *mode == Placing::Insert {
                    let all = self.unlocked_tracks(s);
                    self.open(s, at, length, &all, true, true);
                }
                let content = Content::Media { asset_id };
                let mut clip = self.new_clip(content.clone(), at, length, if still { 0 } else { from });
                self.created.push(clip.id.clone());
                if sound {
                    let audio_track = self.room(s, TrackKind::Audio, audio_track_id, (*mode == Placing::Place).then_some((at, at + length)))?;
                    let link = self.p.alloc("l");
                    let mut partner = self.new_clip(content, at, length, from);
                    (clip.link, partner.link) = (Some(link.clone()), Some(link));
                    self.created.push(partner.id.clone());
                    self.put(s, audio_track, partner, *mode == Placing::Overwrite)?;
                }
                self.put(s, track, clip, *mode == Placing::Overwrite)
            }
            Op::TextAdd { text, start, duration, track_id, style } => {
                let text = check_text(text, 2000)?;
                let base = TextStyle { y: 0.5, size: 0.08, ..TextStyle::default() };
                let style = style.as_ref().map_or(Ok(base.clone()), |m| merge(&base, m, "style"))?;
                check_style(&style)?;
                self.overlay(s, Content::Text(TextContent { text, style }), start, duration, track_id)
            }
            Op::SolidAdd { start, duration, track_id, solid } => {
                let solid = solid.as_ref().map_or(Ok(Solid::default()), |m| merge(&Solid::default(), m, "solid"))?;
                self.overlay(s, Content::Solid(solid), start, duration, track_id)
            }
            Op::CameraAdd { start, duration, track_id } => self.overlay(s, Content::Adjust, start, duration, track_id),
            Op::ClipSplit { clip_id, at } => {
                let id = self.id(clip_id)?;
                let (s, ..) = self.find(&id)?;
                let at = self.frame(s, at)?;
                let clip = self.p.clip(&id).unwrap();
                if at <= clip.start || at >= clip.end() {
                    let r = self.p.sequences[s].rate;
                    return Err(CoreError::invalid(format!(
                        "{id} spans {}f–{}f. Split strictly inside it", r.frame_at(clip.start), r.frame_at(clip.end())
                    )));
                }
                for m in self.p.sequences[s].linked(&id) {
                    let (_, t, c) = self.find(&m)?;
                    let track = &mut self.p.sequences[s].tracks[t];
                    if track.clips[c].start < at && at < track.clips[c].end() {
                        let r = cut(track, c, at, &mut self.p.next_id);
                        self.created.push(track.clips[r].id.clone());
                    }
                }
                self.relink(s, at);
                Ok(())
            }
            Op::ClipTrim { clip_id, start, end, ripple } => {
                let id = self.id(clip_id)?;
                let (s, ..) = self.find(&id)?;
                if start.is_none() && end.is_none() {
                    return Err(CoreError::invalid("Give a new start, a new end, or both"));
                }
                // End first: with ripple, trimming the start moves the clip's own end.
                if let Some(e) = end {
                    let to = self.frame(s, e)?;
                    self.trim_edge(s, &id, false, to, *ripple)?;
                }
                if let Some(b) = start {
                    let to = self.frame(s, b)?;
                    self.trim_edge(s, &id, true, to, *ripple)?;
                }
                Ok(())
            }
            Op::ClipMove { clip_ids, start, by, track_id, overwrite } => {
                let ids = self.ids(clip_ids)?;
                let (s, _, _) = self.find(&ids[0])?;
                let rate = self.p.sequences[s].rate;
                let first = self.p.clip(&ids[0]).unwrap();
                let delta = match (start, by) {
                    (Some(at), None) => self.frame(s, at)? - first.start,
                    (None, Some(d)) => rate.round(d.resolve(rate)?),
                    (None, None) if track_id.is_some() => 0,
                    _ => return Err(CoreError::invalid("Give either start or by")),
                };
                let mut moving: Vec<String> = vec![];
                for id in &ids {
                    for m in self.p.sequences[s].linked(id) {
                        if !moving.contains(&m) {
                            moving.push(m);
                        }
                    }
                }
                let target = track_id.as_ref().map(|t| self.track(s, &self.id(t)?)).transpose()?;
                let mut lifted = vec![];
                for id in &moving {
                    let (cs, t, c) = self.find(id)?;
                    if cs != s {
                        return Err(CoreError::invalid("Clips are in different sequences"));
                    }
                    lifted.push((t, self.p.sequences[s].tracks[t].clips[c].clone()));
                }
                if lifted.iter().any(|(_, c)| c.start + delta < 0) {
                    return Err(CoreError::invalid("That would move a clip before the start of the sequence"));
                }
                if let Some(t) = target {
                    if self.p.sequences[s].tracks[t].kind != self.p.sequences[s].tracks[lifted[0].0].kind {
                        return Err(CoreError::invalid("Picture and sound cannot swap tracks"));
                    }
                    lifted[0].0 = t;
                }
                for track in &mut self.p.sequences[s].tracks {
                    track.clips.retain(|c| !moving.contains(&c.id));
                }
                for (i, (mut t, mut c)) in lifted.into_iter().enumerate() {
                    c.start += delta;
                    // Sound that follows its picture to another track makes way for the sound already there.
                    if i > 0 && target.is_some() && !overwrite && self.p.sequences[s].tracks[t].collision(c.start, c.end(), &[]).is_some() {
                        t = self.room(s, self.p.sequences[s].tracks[t].kind, &None, Some((c.start, c.end()))).unwrap_or(t);
                    }
                    self.put(s, t, c, *overwrite)?;
                }
                Ok(())
            }
            Op::ClipDelete { clip_ids, ripple, unlinked } => {
                let ids = self.ids(clip_ids)?;
                let (s, _, _) = self.find(&ids[0])?;
                let mut members: Vec<String> = vec![];
                for id in &ids {
                    if self.find(id)?.0 != s {
                        return Err(CoreError::invalid("Clips are in different sequences"));
                    }
                    let linked = if *unlinked { vec![id.clone()] } else { self.p.sequences[s].linked(id) };
                    members.extend(linked);
                }
                members.sort();
                members.dedup();
                let mut gone: Vec<(usize, Ticks, Ticks)> = vec![];
                for m in members {
                    let (_, t, c) = self.find(&m)?;
                    let clip = self.p.sequences[s].tracks[t].clips.remove(c);
                    gone.push((t, clip.start, clip.end()));
                }
                if *ripple == Ripple::None {
                    return Ok(());
                }
                let spans = if *ripple == Ripple::All { self.closable(s, &gone) } else { merged(gone.iter().map(|g| (g.1, g.2)).collect()) };
                let tracks = if *ripple == Ripple::All {
                    self.unlocked_tracks(s)
                } else {
                    let mut t: Vec<usize> = gone.iter().map(|g| g.0).collect();
                    t.sort_unstable();
                    t.dedup();
                    t
                };
                for (a, b) in spans.into_iter().rev() {
                    self.close(s, a, b, &tracks, *ripple == Ripple::All);
                }
                Ok(())
            }
            Op::ClipSet { clip_ids, transform, crop, opacity, gain_db, fade_in, fade_out, pan, look, mask, key, blend, motion_blur, text, style, solid } => {
                for id in self.ids(clip_ids)? {
                    let (s, t, c) = self.find(&id)?;
                    let rate = self.p.sequences[s].rate;
                    let kind = self.p.sequences[s].tracks[t].kind;
                    let mut clip = self.p.sequences[s].tracks[t].clips[c].clone();
                    let mut before = clip.base();
                    if let Some(m) = transform {
                        clip.transform = merge(&clip.transform, m, "transform")?;
                    }
                    if let Some(c) = crop {
                        clip.crop = c.clone();
                    }
                    if let Some(m) = look {
                        clip.look = merge(&clip.look, m, "look")?;
                    }
                    if let Some(m) = mask {
                        clip.mask = merge(&clip.mask, m, "mask")?;
                    }
                    if let Some(m) = key {
                        clip.key = merge(&clip.key, m, "key")?;
                    }
                    if let (Some(m), Content::Solid(old)) = (solid, &clip.content) {
                        clip.content = Content::Solid(merge(old, m, "solid")?);
                    } else if solid.is_some() {
                        return Err(CoreError::invalid(format!("{id} is not a solid")));
                    }
                    clip.opacity = opacity.unwrap_or(clip.opacity);
                    clip.gain_db = gain_db.unwrap_or(clip.gain_db);
                    clip.pan = pan.unwrap_or(clip.pan);
                    clip.blend = blend.unwrap_or(clip.blend);
                    clip.motion_blur = motion_blur.unwrap_or(clip.motion_blur);
                    check_clip(&clip)?;
                    let mut after = clip.base();
                    for p in Property::ALL {
                        if *before.slot(p) != *after.slot(p) {
                            suits(p, kind, &clip)?;
                            if clip.motion(p).is_some() {
                                return Err(CoreError::new("animated", format!("{} of {id} has keyframes. Change them with clip.keys, or clear them first", p.name()))
                                    .with(json!({ "clipId": id, "property": p.name() })));
                            }
                        }
                    }
                    for (arg, field) in [(fade_in, &mut clip.fade_in), (fade_out, &mut clip.fade_out)] {
                        if let Some(f) = arg {
                            *field = rate.round(f.resolve(rate)?).max(0);
                        }
                    }
                    if clip.fade_in + clip.fade_out > clip.duration {
                        return Err(CoreError::invalid(format!("Fades are longer than {id}")));
                    }
                    if text.is_some() || style.is_some() {
                        let Content::Text(content) = &mut clip.content else {
                            return Err(CoreError::invalid(format!("{id} is not a title")));
                        };
                        if let Some(t) = text {
                            content.text = check_text(t, 2000)?;
                        }
                        if let Some(m) = style {
                            content.style = merge(&content.style, m, "style")?;
                            check_style(&content.style)?;
                        }
                    }
                    self.p.sequences[s].tracks[t].clips[c] = clip;
                }
                Ok(())
            }
            Op::ClipTransition { clip_id, duration, kind, direction, color, ease } => {
                let id = self.id(clip_id)?;
                let (s, ..) = self.find(&id)?;
                let half = {
                    let r = self.p.sequences[s].rate;
                    r.round(duration.resolve(r)? / 2)
                };
                let look = Transition { kind: *kind, direction: *direction, color: color.clone().unwrap_or_else(|| "#000000".into()), ease: ease.unwrap_or_default() };
                if parse_color(&look.color).is_none() || !look.ease.is_valid() {
                    return Err(CoreError::invalid("color must be #RRGGBB and ease a name or [x1, y1, x2, y2] with x between 0 and 1"));
                }
                for (n, m) in self.p.sequences[s].linked(&id).iter().enumerate() {
                    let (_, t, c) = self.find(m)?;
                    let sound = self.p.sequences[s].tracks[t].kind == TrackKind::Audio;
                    let clips = &mut self.p.sequences[s].tracks[t].clips;
                    let touches = c > 0 && clips[c - 1].end() == clips[c].start;
                    if half > 0 && !touches {
                        if n == 0 {
                            return Err(CoreError::new("not_adjacent", format!("No clip ends exactly where {id} starts")));
                        }
                        continue;
                    }
                    if half < 0 || half > 0 && half * 2 > clips[c].duration.min(clips[c - 1].duration) {
                        return Err(CoreError::invalid("The transition is longer than one of the clips"));
                    }
                    clips[c].crossfade = half * 2;
                    clips[c].transition = if half > 0 && !sound { look.clone() } else { Transition::default() };
                }
                Ok(())
            }
            Op::ClipKeys { clip_id, property, keys, replace } => {
                let id = self.id(clip_id)?;
                let (s, t, c) = self.find(&id)?;
                let kind = self.p.sequences[s].tracks[t].kind;
                let clip = &self.p.sequences[s].tracks[t].clips[c];
                suits(*property, kind, clip)?;
                if keys.len() > 2000 {
                    return Err(CoreError::invalid("At most 2000 keys at once"));
                }
                let mut made = vec![];
                for k in keys {
                    check_property(*property, k.value)?;
                    let ease = k.ease.unwrap_or_default();
                    if !ease.is_valid() {
                        return Err(CoreError::invalid("ease must be a name or [x1, y1, x2, y2] with x between 0 and 1"));
                    }
                    made.push(Key { at: self.inside(s, clip, &k.at)?, value: k.value, ease });
                }
                made.sort_by_key(|k| k.at);
                if made.windows(2).any(|k| k[0].at == k[1].at) {
                    return Err(CoreError::invalid("Two keys fall on the same frame"));
                }
                let clip = &mut self.p.sequences[s].tracks[t].clips[c];
                if made.is_empty() || *replace {
                    clip.motion.retain(|m| m.property != *property);
                }
                if !made.is_empty() {
                    clip.motion_mut(*property).merge(&made);
                }
                Ok(())
            }
            Op::ClipAnimate { clip_ids, preset, start, duration, amount, direction, region, hold, ease } => {
                for id in self.ids(clip_ids)? {
                    let (s, t, c) = self.find(&id)?;
                    let (seq, clip) = (&self.p.sequences[s], &self.p.sequences[s].tracks[t].clips[c]);
                    let rate = seq.rate;
                    if ease.is_some_and(|e| !e.is_valid()) {
                        return Err(CoreError::invalid("ease must be a name or [x1, y1, x2, y2] with x between 0 and 1"));
                    }
                    let letters = if let Content::Text(t) = &clip.content { t.text.chars().count() } else { 0 };
                    let begin = start.as_ref().map(|a| self.inside(s, clip, a)).transpose()?;
                    let room = clip.duration - begin.unwrap_or(0);
                    let length = match duration {
                        Some(d) => rate.round(d.resolve(rate)?),
                        None => rate.round(preset.usual(letters).unwrap_or(room).min(room)),
                    };
                    let begin = begin.unwrap_or(if preset.leaves() { clip.duration - length } else { 0 });
                    if length < rate.frame_ticks() || begin < 0 || begin + length > clip.duration {
                        return Err(CoreError::invalid(format!("{id} is {} long, the movement does not fit", seconds_label(clip.duration))));
                    }
                    let hold = hold.as_ref().map(|h| h.resolve(rate).map(|h| rate.round(h))).transpose()?;
                    let (from, to) = (clip.state_at(clip.start + begin), clip.state_at(clip.start + begin + length));
                    let canvas = (seq.width as f64, seq.height as f64);
                    let size = clip.asset_id().and_then(|a| self.p.asset(a)?.video.as_ref()).map_or(canvas, |v| (v.width as f64, v.height as f64));
                    let placed = place(canvas.0, canvas.1, size.0, size.1, &from.crop, &from.transform);
                    let plan = Plan { preset: *preset, from: &from, to: &to, placed, canvas, start: begin, length, amount: *amount, direction: *direction, region: *region, hold, ease: *ease, rate };
                    let m = movement(&plan)?;
                    let kind = seq.tracks[t].kind;
                    for (p, keys) in &m.keys {
                        suits(*p, kind, clip)?;
                        for k in keys {
                            check_property(*p, k.value)?;
                        }
                    }
                    let clip = &mut self.p.sequences[s].tracks[t].clips[c];
                    if let Some(k) = m.scale.filter(|_| clip.motion(Property::Scale).is_none()) {
                        clip.transform.scale = k;
                    }
                    for (p, keys) in m.keys {
                        let mut keys: Vec<Key> = keys.into_iter().map(|k| Key { at: rate.round(k.at), ..k }).collect();
                        keys.dedup_by_key(|k| k.at);
                        clip.motion_mut(p).merge(&keys);
                    }
                }
                Ok(())
            }
            Op::ClipSpeed { clip_id, speed, duration, reverse, ripple } => {
                let id = self.id(clip_id)?;
                let (s, t, c) = self.find(&id)?;
                let rate = self.p.sequences[s].rate;
                let main = self.p.sequences[s].tracks[t].clips[c].clone();
                if source_limit(&self.p, &main).is_none() {
                    return Err(CoreError::invalid(format!("{id} is not a film or a sound")));
                }
                if main.speed == 0.0 {
                    return Err(CoreError::invalid(format!("{id} holds one frame")));
                }
                let covered = main.reach(main.duration);
                let speed = match (speed, duration) {
                    (Some(v), None) => *v,
                    (None, Some(d)) => covered as f64 / rate.round(d.resolve(rate)?).max(1) as f64,
                    (None, None) if reverse.is_some() => main.speed,
                    _ => return Err(CoreError::invalid("Give either speed or duration")),
                };
                let speed = within("speed", speed, 0.05, 50.0)?;
                let length = (rate.round((covered as f64 / speed).round() as i64)).max(rate.frame_ticks());
                let mut members = self.p.sequences[s].linked(&id);
                members.retain(|m| self.p.clip(m).is_some_and(|c| (c.start, c.duration, c.source_in) == (main.start, main.duration, main.source_in)));
                let ratio = length as f64 / main.duration as f64;
                self.resize(s, &members, false, length - main.duration, *ripple, |c| {
                    c.speed = speed;
                    c.reverse = reverse.unwrap_or(c.reverse);
                    c.duration = length;
                    // Rounding to whole frames must not reach past the end of the source.
                    if c.source_out() > main.source_out() && length > rate.frame_ticks() {
                        c.speed = covered as f64 / length as f64;
                    }
                    for k in c.motion.iter_mut().flat_map(|m| &mut m.keys) {
                        k.at = (k.at as f64 * ratio).round() as i64;
                    }
                })
            }
            Op::ClipFreeze { clip_id, at, duration } => {
                let id = self.id(clip_id)?;
                let (s, t, c) = self.find(&id)?;
                let (at, by) = (self.floor_frame(s, at)?, self.frame(s, duration)?);
                let clip = self.p.sequences[s].tracks[t].clips[c].clone();
                if !clip.contains(at) || by == 0 {
                    return Err(CoreError::invalid(format!("{id} is not on screen at that time, or the length is zero")));
                }
                if self.p.sequences[s].tracks[t].kind != TrackKind::Video || source_limit(&self.p, &clip).is_none() {
                    return Err(CoreError::invalid(format!("{id} is not a film")));
                }
                let now = clip.state_at(at);
                self.open(s, at, by, &[t], true, false);
                let mut still = self.new_clip(clip.content.clone(), at, by, clip.source_at(at).max(0));
                (still.speed, still.lineage) = (0.0, clip.lineage.clone());
                (still.transform, still.crop, still.opacity, still.look, still.mask) = (now.transform, now.crop, now.opacity, now.look, now.mask);
                (still.key, still.blend) = (clip.key.clone(), clip.blend);
                self.created.push(still.id.clone());
                self.put(s, t, still, false)
            }
            Op::ClipPaste { from, clip_ids, what } => {
                let from = self.id(from)?;
                let source = self.p.clip(&from).cloned().ok_or_else(|| CoreError::not_found("Clip", &from))?;
                let wanted = |t: Trait| what.as_ref().is_none_or(|w| w.contains(&t));
                for id in self.ids(clip_ids)? {
                    let (s, t, c) = self.find(&id)?;
                    let sound = self.p.sequences[s].tracks[t].kind == TrackKind::Audio;
                    let clip = &mut self.p.sequences[s].tracks[t].clips[c];
                    let a = source.clone();
                    if wanted(Trait::Motion) {
                        let title = matches!(clip.content, Content::Text(_));
                        clip.motion = a.motion.into_iter().filter(|m| m.property.is_sound() == sound && (title || m.property != Property::Reveal)).collect();
                    }
                    if wanted(Trait::Fades) {
                        (clip.fade_in, clip.fade_out) = (a.fade_in, a.fade_out);
                        clamp_fades(clip);
                    }
                    if sound {
                        if wanted(Trait::Sound) {
                            (clip.gain_db, clip.pan) = (a.gain_db, a.pan);
                        }
                        continue;
                    }
                    if wanted(Trait::Transform) { clip.transform = a.transform }
                    if wanted(Trait::Crop) { clip.crop = a.crop }
                    if wanted(Trait::Look) { clip.look = a.look }
                    if wanted(Trait::Mask) { clip.mask = a.mask }
                    if wanted(Trait::Key) { clip.key = a.key }
                    if wanted(Trait::Blend) { clip.blend = a.blend }
                    if wanted(Trait::Opacity) { clip.opacity = a.opacity }
                    if wanted(Trait::MotionBlur) { clip.motion_blur = a.motion_blur }
                    if let (true, Content::Text(x), Content::Text(y)) = (wanted(Trait::Style), &source.content, &mut clip.content) {
                        y.style = x.style.clone();
                    }
                }
                Ok(())
            }
            Op::ClipLink { clip_ids, linked } => {
                let ids = self.ids(clip_ids)?;
                let link = linked.then(|| self.p.alloc("l"));
                for id in ids {
                    let (s, t, c) = self.find(&id)?;
                    self.p.sequences[s].tracks[t].clips[c].link = link.clone();
                }
                Ok(())
            }
            Op::ClipSwap { clip_id, asset_id, source_in, whole } => self.swap(&self.id(clip_id)?, &self.id(asset_id)?, source_in.as_ref(), *whole),
            Op::ClipTake { clip_id, take, whole_take } => self.take(&self.id(clip_id)?, *take, *whole_take),
            Op::RangeDelete { start, end, track_ids, ripple } => {
                let (a, b) = self.span(s, start, end)?;
                let tracks = match track_ids {
                    Some(ids) => self.ids(ids)?.iter().map(|id| self.track(s, id)).collect::<Result<Vec<_>>>()?,
                    None => self.unlocked_tracks(s),
                };
                for &t in &tracks {
                    self.clear(s, t, a, b, |_| true);
                }
                self.relink(s, a);
                if track_ids.is_none() && !matches!(ripple, Ripple::All) {
                    let seq = &mut self.p.sequences[s];
                    let rate = seq.rate;
                    seq.captions.retain_mut(|c| {
                        let was = c.end - c.start;
                        if c.start >= a && c.start < b {
                            c.start = b.min(c.end);
                        } else if c.end > a && c.end <= b {
                            c.end = a;
                        }
                        legible(was, c.end - c.start, rate)
                    });
                }
                match ripple {
                    Ripple::None => {}
                    Ripple::Tracks => self.close(s, a, b, &tracks, false),
                    Ripple::All => {
                        let all = self.unlocked_tracks(s);
                        self.close(s, a, b, &all, true);
                    }
                }
                Ok(())
            }
            Op::GapInsert { at, duration } => {
                let (at, by) = (self.frame(s, at)?, self.frame(s, duration)?);
                if by == 0 {
                    return Err(CoreError::invalid("The gap needs at least one frame"));
                }
                let all = self.unlocked_tracks(s);
                self.open(s, at, by, &all, true, true);
                Ok(())
            }
            Op::CaptionAdd { start, end, text } => {
                let (start, end) = self.span(s, start, end)?;
                let caption = Caption { id: self.p.alloc("x"), start, end, text: check_text(text, 500)? };
                self.created.push(caption.id.clone());
                self.caption_in(s, caption)
            }
            Op::CaptionUpdate { id, start, end, text } => {
                let id = self.id(id)?;
                let (s, i) = self.caption(&id)?;
                let mut c = self.p.sequences[s].captions.remove(i);
                if let Some(t) = start {
                    c.start = self.frame(s, t)?;
                }
                if let Some(t) = end {
                    c.end = self.frame(s, t)?;
                }
                if let Some(t) = text {
                    c.text = check_text(t, 500)?;
                }
                if c.end <= c.start {
                    return Err(CoreError::invalid("The end must be after the start"));
                }
                self.caption_in(s, c)
            }
            Op::CaptionDelete { ids } => {
                for id in self.ids(ids)? {
                    let (s, i) = self.caption(&id)?;
                    self.p.sequences[s].captions.remove(i);
                }
                Ok(())
            }
            Op::CaptionGenerate { start, end, max_chars } => {
                let seq = &self.p.sequences[s];
                let rate = seq.rate;
                let a = start.as_ref().map_or(Ok(0), |t| self.frame(s, t))?;
                let b = end.as_ref().map_or(Ok(seq.duration()), |t| self.frame(s, t))?;
                let words = words_on_timeline(&self.p, seq, a, b);
                if words.is_empty() {
                    return Err(CoreError::new("no_transcript", "No transcript words play in this range. Import a transcript for the clip first"));
                }
                let max = max_chars.unwrap_or(42).clamp(8, 200);
                let cues = group_words(&words, max, crate::time::TICKS_PER_SECOND * 7 / 10);
                let seq = &mut self.p.sequences[s];
                seq.captions.retain(|c| c.end <= a || c.start >= b);
                let frame = rate.frame_ticks();
                let mut made: Vec<Caption> = vec![];
                for (i, cue) in cues.iter().enumerate() {
                    let start = rate.round(cue.start).max(made.last().map_or(0, |c| c.end));
                    let limit = cues.get(i + 1).map_or(b, |n| rate.round(n.start).max(start + frame));
                    let end = rate.round(cue.end).clamp(start + frame, limit.max(start + frame));
                    let id = alloc(&mut self.p.next_id, "x");
                    self.created.push(id.clone());
                    made.push(Caption { id, start, end, text: cue.text.clone() });
                }
                seq.captions.extend(made);
                seq.captions.sort_by_key(|c| c.start);
                Ok(())
            }
            Op::CaptionStyle { style } => {
                let seq = &mut self.p.sequences[s];
                seq.caption_style = merge(&seq.caption_style, style, "style")?;
                check_style(&seq.caption_style)
            }
            Op::TrackAdd { kind, name } => {
                let tracks = &self.p.sequences[s].tracks;
                if tracks.len() >= 64 {
                    return Err(CoreError::invalid("A sequence can have up to 64 tracks"));
                }
                let letter = if *kind == TrackKind::Video { "V" } else { "A" };
                let n = tracks.iter().filter(|t| t.kind == *kind).count();
                let name = name.as_ref().map_or(Ok(format!("{letter}{}", n + 1)), |n| check_text(n, 60))?;
                let track = self.p.blank_track(&name, *kind);
                self.created.push(track.id.clone());
                let tracks = &mut self.p.sequences[s].tracks;
                let at = if *kind == TrackKind::Video { n } else { tracks.len() };
                tracks.insert(at, track);
                Ok(())
            }
            Op::TrackSet { track_id, name, gain_db, muted, solo, hidden, locked } => {
                let id = self.id(track_id)?;
                let track = self.p.sequences.iter_mut().flat_map(|s| &mut s.tracks).find(|t| t.id == id);
                let track = track.ok_or_else(|| CoreError::not_found("Track", &id))?;
                if let Some(n) = name {
                    track.name = check_text(n, 60)?;
                }
                if let Some(g) = gain_db {
                    track.gain_db = within("gainDb", *g, -96.0, 24.0)?;
                }
                for (arg, field) in [(muted, &mut track.muted), (solo, &mut track.solo), (hidden, &mut track.hidden), (locked, &mut track.locked)] {
                    if let Some(v) = arg {
                        *field = *v;
                    }
                }
                Ok(())
            }
            Op::TrackDelete { track_id } => {
                let t = self.track(s, &self.id(track_id)?)?;
                let tracks = &mut self.p.sequences[s].tracks;
                let kind = tracks[t].kind;
                if tracks.iter().filter(|t| t.kind == kind).count() == 1 {
                    return Err(CoreError::invalid("The last track of its kind stays"));
                }
                let gone = tracks.remove(t).id;
                for t in tracks {
                    if let Some(d) = &mut t.duck {
                        d.by.retain(|b| *b != gone);
                        if d.by.is_empty() {
                            t.duck = None;
                        }
                    }
                }
                Ok(())
            }
            Op::AudioDuck { track_id, by, amount_db, threshold_db, attack, release } => {
                let t = self.track(s, &self.id(track_id)?)?;
                let by = self.ids(by)?;
                let seq = &self.p.sequences[s];
                for id in &by {
                    match seq.track(id) {
                        Some(b) if b.kind == TrackKind::Audio && *id != seq.tracks[t].id => {}
                        _ => return Err(CoreError::invalid(format!("{id} is not another audio track"))),
                    }
                }
                if seq.tracks[t].kind != TrackKind::Audio {
                    return Err(CoreError::invalid("Only audio tracks can be ducked"));
                }
                let rate = seq.rate;
                let time = |arg: &Option<TimeArg>, ms: i64| {
                    let t = arg.as_ref().map_or(Ok(ms * crate::time::TICKS_PER_SECOND / 1000), |a| a.resolve(rate))?;
                    if (0..=5 * crate::time::TICKS_PER_SECOND).contains(&t) { Ok(t) } else { Err(CoreError::invalid("Attack and release go up to 5s")) }
                };
                let duck = Duck {
                    by,
                    amount_db: within("amountDb", *amount_db, -60.0, 0.0)?,
                    threshold_db: within("thresholdDb", threshold_db.unwrap_or(-40.0), -90.0, 0.0)?,
                    attack: time(attack, 120)?,
                    release: time(release, 400)?,
                };
                self.p.sequences[s].tracks[t].duck = (duck.amount_db < 0.0).then_some(duck);
                Ok(())
            }
            Op::SequenceAdd { name, width, height, rate, copy_of, fill } => {
                let name = check_text(name, 120)?;
                let seq = match copy_of {
                    None => self.p.blank_sequence(&name, *width, *height, rate.unwrap_or(self.p.sequences[s].rate)),
                    Some(id) => {
                        let id = self.id(id)?;
                        let src = self.p.sequence(&id).cloned().ok_or_else(|| CoreError::not_found("Sequence", &id))?;
                        if rate.is_some_and(|r| r != src.rate) {
                            return Err(CoreError::invalid("A copy keeps the frame rate of its source"));
                        }
                        self.copy_sequence(src, name, (*width, *height), *fill)
                    }
                };
                self.created.push(seq.id.clone());
                self.p.active_sequence = seq.id.clone();
                self.p.sequences.push(seq);
                Ok(())
            }
            Op::SequenceSet { sequence_id, name, width, height, rate } => {
                let i = self.sequence(sequence_id)?;
                let seq = &mut self.p.sequences[i];
                if let Some(n) = name {
                    seq.name = check_text(n, 120)?;
                }
                seq.width = width.unwrap_or(seq.width);
                seq.height = height.unwrap_or(seq.height);
                if let Some(r) = rate.filter(|r| *r != seq.rate) {
                    if seq.duration() > 0 {
                        return Err(CoreError::invalid("The frame rate is fixed once the sequence has content"));
                    }
                    seq.rate = r;
                }
                Ok(())
            }
            Op::SequenceActivate { sequence_id } => {
                let i = self.sequence(sequence_id)?;
                self.p.active_sequence = self.p.sequences[i].id.clone();
                Ok(())
            }
            Op::SequenceDelete { sequence_id } => {
                let i = self.sequence(sequence_id)?;
                if self.p.sequences.len() == 1 {
                    return Err(CoreError::invalid("A project needs at least one sequence"));
                }
                let gone = self.p.sequences.remove(i).id;
                if self.p.active_sequence == gone {
                    self.p.active_sequence = self.p.sequences[i.saturating_sub(1)].id.clone();
                }
                Ok(())
            }
            Op::ProjectRename { title } => {
                self.p.title = check_text(title, 200)?;
                Ok(())
            }
            Op::AssetDelete { asset_id } => {
                let id = self.id(asset_id)?;
                if self.p.asset(&id).is_none() {
                    return Err(CoreError::not_found("Asset", &id));
                }
                if let Some(c) = self.p.sequences.iter().flat_map(Sequence::clips).find(|c| c.asset_id() == Some(&id)) {
                    return Err(CoreError::new("in_use", format!("{id} is used by {}", c.id)));
                }
                if self.p.shots.iter().flat_map(|s| &s.takes).any(|t| [&t.picture_asset, &t.audio_asset].contains(&&Some(id.clone()))) {
                    return Err(CoreError::new("in_use", format!("{id} belongs to a take")));
                }
                self.p.assets.retain(|a| a.id != id);
                self.p.transcripts.retain(|t| t.asset_id != id);
                Ok(())
            }
            Op::AnnotationAdd { text, at, start, end, region, clip_id } => {
                let text = check_text(text, 4000)?;
                let frame = self.p.sequences[s].rate.frame_ticks();
                let (start, end, range) = match (at, start, end) {
                    (Some(t), None, None) => {
                        let t = self.floor_frame(s, t)?;
                        (t, t + frame, false)
                    }
                    (None, Some(a), Some(b)) => {
                        let (a, b) = self.span(s, a, b)?;
                        (a, b, true)
                    }
                    _ => return Err(CoreError::invalid("Give `at` for one frame, or `start` and `end` for a range")),
                };
                if let Some(r) = region {
                    let ok = r.x >= 0.0 && r.y >= 0.0 && r.w > 0.0 && r.h > 0.0 && r.x + r.w <= 1.0 + 1e-9 && r.y + r.h <= 1.0 + 1e-9;
                    if !ok {
                        return Err(CoreError::invalid("region must lie inside 0..1 and have a size"));
                    }
                }
                let clip = clip_id.as_ref().map(|c| self.id(c)).transpose()?;
                let anchor = self.anchor(s, start, end, range, *region, clip.as_deref())?;
                let placement = annotate::locate(&self.p, &anchor, None, self.p.revision);
                let id = self.p.alloc("n");
                self.created.push(id.clone());
                self.p.annotations.push(Annotation {
                    id,
                    text,
                    author: self.stamp.author,
                    created_at: self.stamp.at.clone(),
                    anchor,
                    placement,
                    resolution: None,
                    origin: None,
                });
                Ok(())
            }
            Op::AnnotationUpdate { id, text } => {
                let text = check_text(text, 4000)?;
                self.note(id)?.text = text;
                Ok(())
            }
            Op::AnnotationResolve { id, note } => {
                let note = if note.trim().is_empty() { String::new() } else { check_text(note, 2000)? };
                let resolution = Resolution { by: self.stamp.author, at: self.stamp.at.clone(), revision: self.p.revision, note };
                let n = self.note(id)?;
                if n.resolution.is_some() {
                    return Err(CoreError::new("already_resolved", format!("{} is already resolved", n.id)));
                }
                n.resolution = Some(resolution);
                Ok(())
            }
            Op::AnnotationReopen { id } => {
                self.note(id)?.resolution = None;
                Ok(())
            }
            Op::AnnotationRelink { id, at, clip_id } => {
                let old = self.note(id)?.anchor.clone();
                let s = self.p.sequences.iter().position(|q| q.id == old.sequence_id).unwrap_or(s);
                let start = self.floor_frame(s, at)?;
                let clip = clip_id.as_ref().map(|c| self.id(c)).transpose()?;
                let anchor = self.anchor(s, start, start + old.timeline_end - old.timeline_start, old.range, old.region, clip.as_deref())?;
                if anchor.pieces.is_empty() {
                    return Err(CoreError::invalid("There is no clip at that time to link to"));
                }
                let placement = annotate::locate(&self.p, &anchor, None, self.p.revision);
                let n = self.note(id)?;
                (n.anchor, n.placement) = (anchor, placement);
                Ok(())
            }
            Op::AnnotationDelete { id } => {
                let id = self.note(id)?.id.clone();
                self.p.annotations.retain(|n| n.id != id);
                Ok(())
            }
        }
    }

    fn floor_frame(&self, s: usize, t: &TimeArg) -> Result<Ticks> {
        let rate = self.p.sequences[s].rate;
        let v = rate.floor(t.resolve(rate)?);
        if v < 0 { Err(CoreError::invalid("Time is before the start of the sequence")) } else { Ok(v) }
    }

    fn anchor(&self, s: usize, start: Ticks, end: Ticks, range: bool, region: Option<Region>, clip: Option<&str>) -> Result<Anchor> {
        let sequence = &self.p.sequences[s];
        if let Some(id) = clip {
            let c = sequence.clip(id).ok_or_else(|| CoreError::not_found("Clip", id))?;
            if c.start >= end || c.end() <= start {
                return Err(CoreError::invalid(format!("{id} is not on screen at that time")));
            }
        }
        // The author saw the revision before this change.
        let mut anchor = annotate::anchor(&self.p, &Mark { sequence, start, end, range, region, clip_id: clip });
        anchor.revision = self.p.revision - 1;
        Ok(anchor)
    }

    fn note(&mut self, id: &str) -> Result<&mut Annotation> {
        let id = self.id(id)?;
        self.p.annotations.iter_mut().find(|n| n.id == id).ok_or_else(|| CoreError::not_found("Annotation", &id))
    }
    fn sequence(&self, id: &str) -> Result<usize> {
        let id = self.id(id)?;
        self.p.sequences.iter().position(|s| s.id == id).ok_or_else(|| CoreError::not_found("Sequence", &id))
    }
    fn caption(&self, id: &str) -> Result<(usize, usize)> {
        let all = self.p.sequences.iter().enumerate();
        all.filter_map(|(s, q)| q.captions.iter().position(|c| c.id == id).map(|i| (s, i)))
            .next()
            .ok_or_else(|| CoreError::not_found("Caption", id))
    }
    fn caption_in(&mut self, s: usize, c: Caption) -> Result<()> {
        let list = &mut self.p.sequences[s].captions;
        if let Some(hit) = list.iter().find(|x| x.start < c.end && x.end > c.start) {
            return Err(CoreError::new("overlap", format!("Caption {} is already there", hit.id)).with(json!({ "captionId": hit.id })));
        }
        list.push(c);
        list.sort_by_key(|c| c.start);
        Ok(())
    }

    fn trim_edge(&mut self, s: usize, id: &str, left: bool, to: Ticks, ripple: Ripple) -> Result<()> {
        let rate = self.p.sequences[s].rate;
        let frame = rate.frame_ticks();
        let main = self.p.clip(id).unwrap().clone();
        let edge = |c: &Clip| if left { c.start } else { c.end() };
        let delta = to - edge(&main);
        if delta == 0 {
            return Ok(());
        }
        let mut members = self.p.sequences[s].linked(id);
        members.retain(|m| edge(self.p.clip(m).unwrap()) == edge(&main));
        // Positive when the clip gets longer.
        let growth = if left { -delta } else { delta };
        for m in &members {
            let c = self.p.clip(m).unwrap();
            self.find(m)?;
            if c.duration + growth < frame {
                return Err(CoreError::invalid(format!("{m} would be shorter than one frame. Delete it instead")));
            }
            if let Some(limit) = source_limit(&self.p, c).filter(|_| growth > 0 && c.speed > 0.0) {
                let unused = if left != c.reverse { c.source_in } else { limit - c.source_out() };
                let spare = rate.floor(if c.speed == 1.0 { unused } else { (unused as f64 / c.speed) as i64 }).max(0);
                if growth > spare {
                    let frames = rate.frame_at(spare);
                    return Err(CoreError::new("source_limit", format!("{m} has only {frames} more frames of source on that side"))
                        .with(json!({ "clipId": m, "available": format!("{frames}f") })));
                }
            }
        }
        // Pictures and generated content have no place in a source to move along.
        let flat: HashSet<String> = members.iter().filter(|m| source_limit(&self.p, self.p.clip(m).unwrap()).is_none()).cloned().collect();
        self.resize(s, &members, left, growth, ripple, |c| {
            let source_in = c.source_in;
            if left { c.trim_head(-growth) } else { c.trim_tail(-growth) }
            if flat.contains(&c.id) {
                c.source_in = source_in;
            }
        })
    }

    /// Changes the length of clips that share an edge by `growth` and makes or closes room for it.
    fn resize(&mut self, s: usize, members: &[String], left: bool, growth: Ticks, ripple: Ripple, change: impl Fn(&mut Clip)) -> Result<()> {
        let main = self.p.clip(&members[0]).unwrap().clone();
        let edge = if left { main.start } else { main.end() };
        for m in members {
            self.find(m)?;
        }
        let own: Vec<usize> = members.iter().map(|m| self.p.sequences[s].locate(m).unwrap().0).collect();
        let (from, until) = if left { (edge, edge + growth.abs()) } else { (edge.min(edge + growth), edge.max(edge + growth)) };
        let changed: Vec<_> = own.iter().map(|&t| (t, from, until)).collect();
        // Trimming an overlay leaves the film below it alone.
        let ripple = if growth != 0 && ripple == Ripple::All && self.closable(s, &changed) != [(from, until)] { Ripple::None } else { ripple };
        let tracks = if ripple == Ripple::All { self.unlocked_tracks(s) } else { own };
        let rest = ripple == Ripple::All;
        if ripple != Ripple::None && growth > 0 {
            self.open(s, edge, growth, &tracks, false, rest);
        }
        for m in members {
            let (t, c) = self.p.sequences[s].locate(m).unwrap();
            let clip = &mut self.p.sequences[s].tracks[t].clips[c];
            change(clip);
            clamp_fades(clip);
            let (a, b) = (clip.start, clip.end());
            let track = &self.p.sequences[s].tracks[t];
            if let Some(hit) = track.collision(a, b, std::slice::from_ref(m)) {
                return Err(self.overlap(s, hit, track));
            }
        }
        if ripple != Ripple::None && growth < 0 {
            let (a, b) = if left { (main.start, main.start - growth) } else { (main.end() + growth, main.end()) };
            self.close(s, a, b, &tracks, rest);
        }
        Ok(())
    }

    fn take(&mut self, id: &str, number: u32, whole: bool) -> Result<()> {
        let (s, _, _) = self.find(id)?;
        let shot_of = |p: &Project, clip: &Clip| p.asset(clip.asset_id()?)?.origin.as_ref()?.shot_id.clone();
        let shot_id = shot_of(&self.p, self.p.clip(id).unwrap())
            .ok_or_else(|| CoreError::invalid(format!("{id} does not show a take of a shot")))?;
        let shot = self.p.shots.iter().find(|x| x.id == shot_id).ok_or_else(|| CoreError::not_found("Shot", &shot_id))?;
        let take = shot.takes.iter().find(|t| t.number == number).cloned().ok_or_else(|| {
            let have: Vec<u32> = shot.takes.iter().map(|t| t.number).collect();
            CoreError::not_found("Take", &number.to_string()).with(json!({ "takes": have }))
        })?;
        let other = |p: &Project, kind: TrackKind, c: &Clip| {
            if shot_of(p, c).as_ref() != Some(&shot_id) {
                return Ok(None);
            }
            let asset = if kind == TrackKind::Video { &take.picture_asset } else { &take.audio_asset };
            asset.clone().map(Some).ok_or_else(|| CoreError::new("not_rendered", format!("Take {number} has not been rendered")))
        };
        self.exchange(s, id, &format!("take {number}"), "Try wholeTake", if whole { Some(0) } else { None }, whole, &other)
    }

    /// Gives a clip and its linked partners other sources. `other` names the new asset of each, or
    /// leaves the clip as it is.
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn exchange(&mut self, s: usize, id: &str, what: &str, hint: &str, source_in: Option<Ticks>, whole: bool, other: &dyn Fn(&Project, TrackKind, &Clip) -> Result<Option<String>>) -> Result<()> {
        let rate = self.p.sequences[s].rate;
        let members = self.p.sequences[s].linked(id);
        let mut target = None;
        for m in &members {
            let (_, t, c) = self.find(m)?;
            let track = &self.p.sequences[s].tracks[t];
            let Some(asset) = other(&self.p, track.kind, &track.clips[c])? else { continue };
            let still = self.p.asset(&asset).is_some_and(|a| a.kind == AssetKind::Image);
            let length = if still { i64::MAX / 4 } else { self.p.asset(&asset).map_or(0, |a| a.duration) };
            let clip = &mut self.p.sequences[s].tracks[t].clips[c];
            clip.content = Content::Media { asset_id: asset };
            if let Some(from) = source_in {
                clip.source_in = from;
            }
            let lasts = |d: Ticks| rate.floor(if clip.speed > 0.0 { (d as f64 / clip.speed) as i64 } else { d.max(0) });
            if still {
                (clip.source_in, clip.speed, clip.reverse) = (0, 1.0, false);
            } else if whole {
                target = Some(clip.start + lasts(length - clip.source_in));
            } else if clip.source_out() > length + rate.frame_ticks() / 2 {
                let left = lasts(length - clip.source_in);
                if left < rate.frame_ticks() {
                    return Err(CoreError::new("source_limit", format!("{} ends before the part this clip uses. {hint}", capital(what))));
                }
                self.warnings.push(format!("{m} shortened to {}f, the end of {what}", rate.frame_at(left)));
                clip.duration = left;
                clamp_fades(clip);
            }
        }
        match target {
            Some(end) => self.trim_edge(s, id, false, end, Ripple::All),
            None => Ok(()),
        }
    }

    fn swap(&mut self, id: &str, asset_id: &str, source_in: Option<&TimeArg>, whole: bool) -> Result<()> {
        let (s, t, c) = self.find(id)?;
        let asset = self.p.asset(asset_id).cloned().ok_or_else(|| CoreError::not_found("Asset", asset_id))?;
        let kind = self.p.sequences[s].tracks[t].kind;
        let old = self.p.sequences[s].tracks[t].clips[c].asset_id().map(str::to_string);
        if if kind == TrackKind::Video { asset.video.is_none() } else { asset.audio.is_none() } {
            return Err(CoreError::invalid(format!("{asset_id} has no {}", if kind == TrackKind::Video { "picture" } else { "sound" })));
        }
        let from = source_in.map(|t| t.resolve(self.p.sequences[s].rate)).transpose()?;
        if from.is_some_and(|f| f < 0) {
            return Err(CoreError::invalid("Source times start at 0"));
        }
        let other = |_: &Project, kind: TrackKind, clip: &Clip| {
            // Sound that belongs to another file, or that the new one lacks, plays on.
            let same = clip.id == id || clip.asset_id() == old.as_deref() && old.is_some();
            let fits = if kind == TrackKind::Video { asset.video.is_some() } else { asset.audio.is_some() };
            Ok((same && fits).then(|| asset_id.to_string()))
        };
        self.exchange(s, id, asset_id, "Give sourceIn or whole", from.or(whole.then_some(0)), whole, &other)
    }

    fn copy_sequence(&mut self, mut seq: Sequence, name: String, (width, height): (u32, u32), fill: bool) -> Sequence {
        let mut names: HashMap<String, String> = HashMap::new();
        let next = &mut self.p.next_id;
        let mut fresh = |old: &str, prefix: &str| names.entry(old.into()).or_insert_with(|| alloc(next, prefix)).clone();
        seq.id = fresh(&seq.id, "s");
        for track in &mut seq.tracks {
            track.id = fresh(&track.id, "t");
            for c in &mut track.clips {
                c.id = fresh(&c.id, "c");
                c.lineage = fresh(&c.lineage, "c");
                c.link = c.link.as_ref().map(|l| fresh(l, "l"));
                if fill && track.kind == TrackKind::Video && c.transform == Transform::default() && c.asset_id().is_some() {
                    c.transform.fit = Fit::Cover;
                }
            }
        }
        for track in &mut seq.tracks {
            if let Some(d) = &mut track.duck {
                d.by.iter_mut().for_each(|b| *b = fresh(b, "t"));
            }
        }
        for c in &mut seq.captions {
            c.id = fresh(&c.id, "x");
        }
        (seq.name, seq.width, seq.height) = (name, width, height);
        seq
    }
}
