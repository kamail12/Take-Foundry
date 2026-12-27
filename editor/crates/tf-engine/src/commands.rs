// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! The command registry. The desktop window, the browser, the command line and MCP agents all
//! end in [`dispatch`], so there is one implementation and one set of checks.

use crate::access;
use crate::host::Host;
use crate::jobs::free_name;
use crate::limits::Place;
use crate::media;
use crate::picture;
use crate::previz;
use crate::scenes;
use crate::session::{Caller, Committed, Selection, Session};
use crate::storage;
use crate::view;
use schemars::{JsonSchema, schema_for};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tf_core::diff::Diff;
use tf_core::ops::{Op, Placing, Ripple, Step};
use tf_core::*;
use tf_media::export::Request;
use tf_media::os::{Codec, Pixel, Quality};

#[derive(Debug)]
pub struct Reply {
    pub value: Value,
    /// JPEG.
    pub image: Option<Vec<u8>>,
}

impl From<Value> for Reply {
    fn from(value: Value) -> Self {
        Reply { value, image: None }
    }
}

type Run = Box<dyn Fn(&Arc<Host>, Caller, Value) -> Result<Reply> + Send + Sync>;

pub struct Command {
    pub name: &'static str,
    pub about: &'static str,
    /// Offered to agents. Everything else is for the person at the screen.
    pub tool: bool,
    pub reads_only: bool,
    pub schema: fn() -> Value,
    run: Run,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Nothing {}

/// A stretch of the timeline. Without times: the selected range, else everything.
#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Range {
    start: Option<TimeArg>,
    end: Option<TimeArg>,
    track_ids: Option<Vec<String>>,
    cursor: Option<usize>,
    /// Lines per page, 50 by default, at most 200.
    limit: Option<usize>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Speech {
    /// Words of this asset in its own time, also when it is not on the timeline.
    asset_id: Option<String>,
    start: Option<TimeArg>,
    end: Option<TimeArg>,
    /// One line per word instead of per sentence.
    #[serde(default)]
    words: bool,
    cursor: Option<usize>,
    limit: Option<usize>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Search {
    query: String,
    cursor: Option<usize>,
    limit: Option<usize>,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
enum KindFilter {
    Video,
    Audio,
    Image,
    Offline,
    Unused,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct MediaSearch {
    /// Part of the name. Empty lists everything.
    #[serde(default)]
    query: String,
    kind: Option<KindFilter>,
    cursor: Option<usize>,
    limit: Option<usize>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Batch {
    ops: Vec<Step>,
    /// Revision you based the edit on.
    expected_revision: u64,
    /// Few words for the history.
    label: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ClipIds {
    clip_ids: Vec<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProposalId {
    proposal_id: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Revision {
    expected_revision: u64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Split {
    clip_id: String,
    at: TimeArg,
    expected_revision: u64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Trim {
    clip_id: String,
    start: Option<TimeArg>,
    end: Option<TimeArg>,
    #[serde(default)]
    ripple: Ripple,
    expected_revision: u64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Move {
    clip_ids: Vec<String>,
    start: Option<TimeArg>,
    by: Option<TimeArg>,
    track_id: Option<String>,
    #[serde(default)]
    overwrite: bool,
    expected_revision: u64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CaptionArgs {
    start: TimeArg,
    end: TimeArg,
    text: String,
    expected_revision: u64,
}

/// Give `clipIds` or `trackId`.
#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Gain {
    clip_ids: Option<Vec<String>>,
    track_id: Option<String>,
    gain_db: f64,
    expected_revision: u64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Duck {
    track_id: String,
    /// Tracks that push it down, usually narration.
    by: Vec<String>,
    /// Negative. 0 removes ducking.
    amount_db: f64,
    expected_revision: u64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SceneFiles {
    /// Folder name, for example "intro".
    scene: String,
    /// Text files by name. scene.js draws on a canvas, index.html is a whole page. Existing files are replaced.
    files: std::collections::BTreeMap<String, String>,
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SceneLook {
    scene: String,
    /// Moments in the scene. Six spread over it when left out.
    #[serde(default)]
    at: Vec<TimeArg>,
    /// Defaults to the size and speed of the sequence.
    width: Option<usize>,
    height: Option<usize>,
    fps: Option<f64>,
    /// 5 by default.
    seconds: Option<f64>,
    /// Handed to the scene as `params`.
    #[serde(default)]
    params: Value,
    /// Width of the sheet in pixels, 960 by default.
    size: Option<usize>,
}

/// Where the finished film goes on the timeline.
#[derive(Clone, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Placement {
    /// The playhead when left out.
    at: Option<TimeArg>,
    track_id: Option<String>,
    #[serde(default)]
    mode: Placing,
}

impl From<Placement> for scenes::Place {
    fn from(p: Placement) -> Self {
        Self { at: p.at, track_id: p.track_id, mode: p.mode }
    }
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SceneRender {
    scene: String,
    /// Length of the film, 5 by default.
    seconds: Option<f64>,
    /// Defaults to the size and speed of the sequence.
    width: Option<usize>,
    height: Option<usize>,
    fps: Option<f64>,
    #[serde(default)]
    params: Value,
    /// Name of the film, the scene's by default. Give another one to keep two films of one scene.
    film: Option<String>,
    /// Keep what the scene leaves empty see-through, to lay it over footage.
    #[serde(default)]
    transparent: bool,
    /// hevc by default, hevcAlpha with transparency.
    codec: Option<Codec>,
    place: Option<Placement>,
    /// Seconds to wait for the result, 25 by default, at most 50. Then ask scene_status.
    wait: Option<u64>,
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FramesImport {
    /// Folder with numbered pictures: PNG, JPEG, TIFF, EXR or WebP of one size.
    path: String,
    fps: Option<f64>,
    name: Option<String>,
    #[serde(default)]
    transparent: bool,
    place: Option<Placement>,
    wait: Option<u64>,
}

/// The shot: a clip, or a range. The selected range when both are left out.
#[derive(Default, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Previz {
    clip_id: Option<String>,
    start: Option<TimeArg>,
    end: Option<TimeArg>,
    /// What the finished shot should look like, in words.
    #[serde(default)]
    prompt: String,
    name: Option<String>,
    /// Shorter side of the reference clip, 720 by default.
    resolution: Option<usize>,
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SceneStatus {
    /// Left out: all scenes and the films in the making.
    id: Option<String>,
    /// Seconds to wait for the end, at most 50. Without an id for all films in the making.
    wait: Option<u64>,
}

#[derive(Clone, Copy, Default, Deserialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
enum NoteFilter {
    #[default]
    Open,
    Resolved,
    Detached,
    All,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct NoteList {
    #[serde(default)]
    status: NoteFilter,
    cursor: Option<usize>,
    limit: Option<usize>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct NoteId {
    id: String,
    /// Also return the marked frame with the marked area outlined.
    #[serde(default)]
    frame: bool,
}

/// Give `at` for one frame or `start` and `end` for a range.
#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NoteAdd {
    text: String,
    at: Option<TimeArg>,
    start: Option<TimeArg>,
    end: Option<TimeArg>,
    region: Option<Region>,
    clip_id: Option<String>,
    expected_revision: Option<u64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NoteDone {
    id: String,
    /// What was changed.
    note: String,
    expected_revision: Option<u64>,
}

/// One frame (`at`), a contact sheet (`start`, `end`, `count`) or the frame of a note.
#[derive(Default, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
struct FrameArgs {
    at: Option<TimeArg>,
    /// A sheet of the stretch from here to `end`. Without both: of the whole film.
    start: Option<TimeArg>,
    end: Option<TimeArg>,
    /// Time from one picture of the sheet to the next, such as "1s" or "6f". The answer says where to go on.
    every: Option<TimeArg>,
    /// Pictures on the sheet, 2 to 48. By default 12, with `every` up to 20.
    count: Option<usize>,
    /// Watch a finished film instead of the cut: a name in the exports folder, a path or an asset id.
    file: Option<String>,
    annotation_id: Option<String>,
    /// Look at a proposal instead of the current cut.
    proposal_id: Option<String>,
    /// Longer side in pixels, at most 2560. By default 640 for one frame and 1536 for a sheet.
    size: Option<usize>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RenderRange {
    start: TimeArg,
    end: TimeArg,
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
struct ExportArgs {
    /// File name without extension.
    name: Option<String>,
    start: Option<TimeArg>,
    end: Option<TimeArg>,
    sequence_id: Option<String>,
    /// Shorter side in pixels: 720, 1080, 1440, or 2160 for 4K. By default the size of the sequence.
    resolution: Option<u32>,
    /// Another shape than the sequence has, for example "9:16", "1:1" or "4:5". Whole-frame clips are refitted.
    shape: Option<String>,
    /// "cover" fills the other shape and cuts the sides, "contain" keeps the whole picture.
    fit: Option<Fit>,
    /// 24, 25, 29.97, 30, 50, 60 or 120. Movement is worked out anew for every frame. By default the rate of the sequence.
    fps: Option<f64>,
    /// h264 by default, for a finished film its own.
    codec: Option<Codec>,
    quality: Quality,
    /// Megabits per second instead of a quality.
    bitrate: Option<f64>,
    /// The file may take this many MB (millions of bytes) and gets the best picture that fits, instead of a quality.
    max_mb: Option<f64>,
    /// A place with a limit instead of maxMb, see film_compress.
    #[serde(rename = "for")]
    place: Option<Place>,
    /// A finished film instead of the timeline: a name in the exports folder, a path or an asset id.
    file: Option<String>,
    /// Exact target. People only.
    #[schemars(skip)]
    path: Option<PathBuf>,
    #[schemars(skip)]
    overwrite: bool,
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
struct Compress {
    /// The film: a name in the exports folder, a path or an asset id. Left out: the current cut, straight from its sources, which looks better than a copy of a finished export.
    file: Option<String>,
    /// The most MB (millions of bytes) the new file may take.
    max_mb: Option<f64>,
    /// Instead of maxMb, a place with its limit: mail 14 MB (any mailbox), gmail 24, whatsapp 16, discord 20, x 512 and 140 s, instagram 300 and 15 min, tiktok 4000 and 10 min, facebook 4000. As read in December 2026, maxMb wins when you know better.
    #[serde(rename = "for")]
    place: Option<Place>,
    /// Only if you want another one. hevc keeps more of the picture in the same size, h264 plays everywhere.
    codec: Option<Codec>,
    /// Shorter side in pixels. By default the size stays.
    resolution: Option<u32>,
    /// By default the rate stays.
    fps: Option<f64>,
    start: Option<TimeArg>,
    end: Option<TimeArg>,
    /// Name of the new file without extension.
    name: Option<String>,
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
struct FrameSave {
    at: Option<TimeArg>,
    /// File name without extension.
    name: Option<String>,
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
struct ExportStatus {
    /// Without an id: all recent exports, and those that ended before this session.
    id: Option<String>,
    /// Wait up to this many seconds (30 at most) for it to finish. Without an id for all of them.
    wait: Option<u64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct JobId {
    id: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Paths {
    /// Files or folders, absolute or relative to the project.
    paths: Vec<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TranscriptFile {
    asset_id: String,
    path: String,
    #[serde(default)]
    language: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Silence {
    asset_id: String,
    /// -40 by default.
    threshold_db: Option<f64>,
    /// 0.5 by default.
    min_seconds: Option<f64>,
    cursor: Option<usize>,
    limit: Option<usize>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Show {
    at: Option<TimeArg>,
    start: Option<TimeArg>,
    end: Option<TimeArg>,
    clip_ids: Option<Vec<String>>,
    annotation_id: Option<String>,
    /// Also start playing there.
    #[serde(default)]
    play: bool,
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
struct HelpArgs {
    /// For example ["clip.set", "caption.generate"].
    types: Vec<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CaptionFile {
    path: String,
    /// Timeline time of the first moment of the file.
    offset: Option<TimeArg>,
    expected_revision: u64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
enum SubtitleFormat {
    Srt,
    Vtt,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CaptionExport {
    format: SubtitleFormat,
    name: Option<String>,
    #[schemars(skip)]
    path: Option<PathBuf>,
}

// Commands of the window.

#[derive(Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
struct Watch {
    epoch: u64,
    tick: u64,
    revision: u64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct PathArg {
    path: PathBuf,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct NewProject {
    /// Without it the project gets a folder of its own among the others.
    path: Option<PathBuf>,
    title: String,
    width: u32,
    height: u32,
    rate: Rate,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Create {
    title: String,
    /// Size of the picture. 1920 x 1080 when left out, 1080 x 1920 for upright films.
    width: Option<u32>,
    height: Option<u32>,
    /// 30 when left out. 23.976, 29.97 and 59.94 are exact.
    fps: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Which {
    /// Name or path from project_list.
    project: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct LegacyImport {
    source: PathBuf,
    path: Option<PathBuf>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct StorageSet {
    path: PathBuf,
    /// Move the projects of the old folder along.
    #[serde(default)]
    bring: bool,
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
struct SettingsSet {
    /// Megabytes.
    cache_limit: Option<u64>,
    copy_media: Option<bool>,
    /// Merged into what the window has stored.
    ui: Option<serde_json::Map<String, Value>>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Relink {
    asset_id: String,
    path: String,
    #[serde(default)]
    replace: bool,
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
struct AccessArgs {
    allow: Option<PathBuf>,
    forbid: Option<PathBuf>,
    review: Option<bool>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Approve {
    shot_id: String,
    take: Option<u32>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Assemble {
    name: String,
    approved: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AssetId {
    asset_id: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Play {
    /// Sequence frame.
    from: i64,
    /// Longer side in pixels.
    size: usize,
}

fn span(p: &Project, sel: Option<[Ticks; 2]>, start: &Option<TimeArg>, end: &Option<TimeArg>) -> Result<(Ticks, Ticks)> {
    let seq = p.active();
    let whole = seq.duration();
    let fallback = if start.is_none() && end.is_none() { sel } else { None }.unwrap_or([0, whole]);
    let a = start.as_ref().map_or(Ok(fallback[0]), |t| t.resolve(seq.rate))?;
    let b = end.as_ref().map_or(Ok(fallback[1]), |t| t.resolve(seq.rate))?;
    if b < a || a < 0 {
        return Err(CoreError::invalid("The range ends before it starts"));
    }
    Ok((seq.rate.round(a), seq.rate.round(b)))
}

fn trimmed(d: &Diff) -> Value {
    let mut v = json!(d);
    for key in ["changes", "annotations"] {
        if let Some(list) = v[key].as_array_mut().filter(|l| l.len() > 40) {
            let more = list.len() - 40;
            list.truncate(40);
            list.push(json!(format!("… {more} more")));
        }
    }
    v
}

fn done(c: Committed) -> Value {
    let mut v = json!({ "revision": c.revision, "diff": trimmed(&c.diff) });
    if !c.outcome.created.is_empty() {
        v["created"] = json!(c.outcome.created);
    }
    if !c.outcome.warnings.is_empty() {
        v["warnings"] = json!(c.outcome.warnings);
    }
    v
}

fn notes_only(steps: &[Step]) -> bool {
    use Op::*;
    steps.iter().all(|s| matches!(s.op, AnnotationAdd { .. } | AnnotationUpdate { .. } | AnnotationResolve { .. } | AnnotationReopen { .. } | AnnotationRelink { .. } | AnnotationDelete { .. }))
}

/// Applies steps, or files them for approval when the person has asked to review agent edits.
pub fn perform(s: &Session, caller: Caller, label: &str, expected: Option<u64>, steps: Vec<Step>) -> Result<Reply> {
    guard(s, caller, &steps)?;
    if caller == Caller::Agent && s.state().review && !notes_only(&steps) {
        let id = s.propose(caller, label, expected, steps)?;
        let st = s.state();
        let d = trimmed(&st.proposals[&id].diff);
        return Ok(json!({ "status": "awaiting_approval", "proposalId": id, "diff": d, "message": "The user reviews agent edits. Nothing has changed yet" }).into());
    }
    Ok(done(s.edit(caller, label, expected, &steps)?).into())
}

/// Agents may answer notes written by people but not rewrite or remove them.
fn guard(s: &Session, caller: Caller, steps: &[Step]) -> Result<()> {
    if caller == Caller::User {
        return Ok(());
    }
    let p = s.project();
    for step in steps {
        if let Op::AnnotationUpdate { id, .. } | Op::AnnotationDelete { id } = &step.op
            && p.annotations.iter().any(|n| n.id == *id && n.author == Author::User)
        {
            return Err(CoreError::new("not_yours", format!("Note {id} was written by the user. Resolve it instead")));
        }
    }
    Ok(())
}

fn one(s: &Session, caller: Caller, label: &str, expected: Option<u64>, op: Op) -> Result<Reply> {
    perform(s, caller, label, expected, vec![op.into()])
}

fn paged(key: &str, lines: Vec<impl serde::Serialize>, cursor: Option<usize>, limit: Option<usize>, revision: u64) -> Value {
    let (lines, total, next) = view::page(lines, cursor, limit);
    let mut v = json!({ "revision": revision, "total": total });
    v[key] = json!(lines);
    if let Some(n) = next {
        v["nextCursor"] = json!(n);
    }
    v
}

fn find_note<'a>(p: &'a Project, id: &str) -> Result<&'a Annotation> {
    p.annotations.iter().find(|n| n.id == id).ok_or_else(|| CoreError::not_found("Annotation", id))
}

/// A finished film: something in the exports folder, an asset, or another file the caller may read.
fn finished(s: &Session, caller: Caller, name: &str) -> Result<PathBuf> {
    if let Some(a) = s.project().asset(name) {
        return Ok(s.lib.resolve(a));
    }
    let export = s.exports_dir().join(name);
    let place = if Path::new(name).components().count() == 1 && export.is_file() { export.to_string_lossy().into_owned() } else { name.into() };
    media::locate(s, caller, &place)
}

fn frame(s: &Arc<Session>, caller: Caller, a: FrameArgs) -> Result<Reply> {
    let mut p = match (&a.proposal_id, &a.file) {
        (Some(id), _) => s.state().proposals.get(id).map(|p| p.project.clone()).ok_or_else(|| CoreError::not_found("Proposal", id))?,
        (_, Some(file)) => Arc::new(tf_media::film::as_project(&finished(s, caller, file)?)?),
        _ => s.project(),
    };
    let (mut times, mut outline, mut next) = (vec![], None, None);
    if let Some(id) = &a.annotation_id {
        let n = find_note(&p, id)?.clone();
        if n.placement.link == LinkState::Detached {
            return Err(CoreError::new("detached", format!("The material of {id} is no longer on the timeline")));
        }
        if p.active_sequence != n.anchor.sequence_id {
            Arc::make_mut(&mut p).active_sequence = n.anchor.sequence_id.clone();
        }
        times.push(n.placement.timeline_start);
        outline = n.placement.region;
    } else if let Some(at) = &a.at {
        times.push(p.active().rate.floor(at.resolve(p.active().rate)?));
    } else if a.start.is_some() || a.end.is_some() || a.every.is_some() || a.count.is_some() || a.file.is_some() {
        let (from, to) = span(&p, None, &a.start, &a.end)?;
        let rate = p.active().rate;
        if let Some(every) = &a.every {
            let step = every.resolve(rate)?;
            if step < rate.frame_ticks() {
                return Err(CoreError::invalid("The step is at least one frame, 1f"));
            }
            let count = a.count.unwrap_or(20).clamp(2, MOST);
            let mut all = (0..).map(|i| rate.round(from + step * i)).take_while(|t| *t < to);
            times.extend(all.by_ref().take(count));
            next = all.next();
            if times.is_empty() {
                return Err(CoreError::new("empty_range", format!("The film ends at {}", view::f(rate, p.active().duration()))));
            }
        } else {
            let count = a.count.unwrap_or(12).clamp(2, MOST) as i64;
            times.extend((0..count).map(|i| rate.floor(from + (to - from - 1).max(0) * i / (count - 1))));
            times.dedup();
        }
    } else {
        times.push(p.active().rate.floor(s.state().selection.playhead));
    }
    let seq = p.active();
    if times.iter().any(|t| *t < 0) {
        return Err(CoreError::invalid("Times start at 0"));
    }
    let size = a.size.unwrap_or(if times.len() > 1 { 1536 } else { 640 }).clamp(64, 2560);
    let image = picture::jpeg(s, &p, &times, size, outline)?;
    let r = seq.rate;
    let labels: Vec<String> = times.iter().map(|t| view::f(r, *t)).collect();
    let mut v = json!({ "revision": p.revision, "frames": labels });
    if let Some(file) = &a.file {
        v = json!({ "file": file, "frames": labels, "of": r.frame_at(seq.duration()), "size": format!("{}x{}", seq.width, seq.height), "fps": r.as_f64() });
    }
    if let Some(t) = next {
        v["next"] = json!(view::f(r, t));
    }
    if let [t] = times.as_slice() {
        v["time"] = json!(tf_core::time::seconds_label(*t));
        v["layers"] = eval::layers_at(seq, *t).iter().map(|l| json!(view::clip_line(r, l.clip))).collect();
    }
    Ok(Reply { value: v, image: Some(image) })
}

/// Pictures on one sheet.
const MOST: usize = 48;

fn clean_name(name: &str) -> Result<String> {
    let ok: String = name.trim().trim_end_matches(".mp4").trim_end_matches(".mov").chars().map(|c| if c.is_alphanumeric() || " -_.()".contains(c) { c } else { '_' }).collect();
    let ok = ok.trim_matches(['.', ' ']).chars().take(80).collect::<String>();
    if ok.is_empty() { Err(CoreError::invalid("The file name is empty")) } else { Ok(ok) }
}

/// Folder for a new project with this title.
fn project_folder(title: &str) -> Result<PathBuf> {
    let (dir, name) = (storage::projects()?, clean_name(title)?);
    Ok((1..).map(|n| dir.join(if n == 1 { name.clone() } else { format!("{name} {n}") })).find(|p| !p.exists()).unwrap())
}

/// Projects in the folder for projects and those opened lately from elsewhere, newest first.
fn projects(h: &Host) -> Result<Value> {
    let home = storage::projects()?;
    let inside = std::fs::read_dir(&home).into_iter().flatten().flatten().map(|e| e.path());
    let elsewhere = access::load().recent.into_iter().map(|r| PathBuf::from(r.path)).filter(|p| !p.starts_with(&home));
    #[derive(Deserialize)]
    struct Title {
        title: String,
    }
    let mut list: Vec<(std::time::SystemTime, PathBuf)> = inside.chain(elsewhere).filter_map(|p| Some((std::fs::metadata(p.join(crate::store::DOCUMENT)).ok()?.modified().ok()?, p))).collect();
    list.sort_by(|a, b| b.cmp(a));
    let total = list.len();
    let open = h.current().map(|s| s.dir().to_path_buf());
    let all: Vec<Value> = list
        .into_iter()
        .take(100)
        .map(|(at, p)| {
            let title = crate::store::read_json::<Title>(&p.join(crate::store::DOCUMENT)).map(|t| t.title);
            let mut v = json!({ "project": p.strip_prefix(&home).unwrap_or(&p), "title": title, "changed": crate::store::stamp(at) });
            if open.as_ref() == Some(&p) {
                v["open"] = json!(true);
            }
            v
        })
        .collect();
    Ok(json!({ "folder": home, "total": total, "projects": all }))
}

/// Folder of a project by its name or path. Agents reach those the program knows, nothing else on the disk.
pub fn project_dir(name: &str) -> Result<PathBuf> {
    let home = storage::projects()?.canonicalize().map_err(crate::store::io("Cannot read the folder for projects"))?;
    let real = home.join(name).canonicalize().map_err(|_| CoreError::not_found("Project", name))?;
    let known = real.starts_with(&home) || access::load().recent.iter().any(|r| Path::new(&r.path) == real);
    if !known {
        return Err(CoreError::new("not_allowed", format!("{name} is outside the folder for projects. Ask the user to open it once")));
    }
    if !real.join(crate::store::DOCUMENT).is_file() {
        return Err(CoreError::not_found("Project", name));
    }
    Ok(real)
}

/// Work that would be lost if the project closed now.
fn idle(h: &Host) -> Result<()> {
    if h.current().is_some_and(|s| !s.at_work().is_empty()) { Err(CoreError::new("busy", "An export or a scene is still being made in the open project. Wait for it or cancel it first")) } else { Ok(()) }
}

fn create(h: &Host, path: Option<PathBuf>, title: &str, (width, height): (u32, u32), rate: Rate) -> Result<PathBuf> {
    if !(16..=8192).contains(&width) || !(16..=8192).contains(&height) || width % 2 + height % 2 != 0 || !rate.is_exact() {
        return Err(CoreError::invalid("Unsupported picture size or frame rate"));
    }
    let p = Project::new(crate::store::random_hex(8), title, width, height, rate);
    let dir = path.map_or_else(|| project_folder(title), Ok)?;
    h.adopt(Session::create(&dir, p, h.headless)?)?;
    Ok(h.session()?.dir().to_path_buf())
}

/// Frames per second as an exact fraction, so 29.97 means 30000/1001.
pub fn rate_from(fps: f64) -> Result<Rate> {
    if !(1.0..=240.0).contains(&fps) {
        return Err(CoreError::invalid("Frame rates go from 1 to 240"));
    }
    let r = if fps.fract() == 0.0 { Rate::new(fps as u32, 1) } else { Rate::new((fps * 1000.0).round() as u32, 1000).snap_to_standard() };
    if (r.as_f64() - fps).abs() > 0.02 || !r.is_exact() {
        return Err(CoreError::invalid(format!("Cannot use {fps} frames per second. Try 24, 25, 29.97, 30, 50, 60 or 120")));
    }
    Ok(r)
}

/// The same cut in another shape. The project itself stays as it is.
fn reshaped(p: &Arc<Project>, seq: &str, shape: &str, fit: Fit) -> Result<(Arc<Project>, String)> {
    let parts = shape.split_once([':', 'x', '/']).and_then(|(w, h)| Some((w.trim().parse::<f64>().ok()?, h.trim().parse::<f64>().ok()?)));
    let (w, h) = parts.filter(|(w, h)| *w > 0.0 && *h > 0.0 && (0.1..=10.0).contains(&(w / h))).ok_or_else(|| CoreError::invalid("A shape looks like 9:16"))?;
    let s = p.sequence(seq).unwrap();
    let ratio = w / h;
    if (ratio / (s.width as f64 / s.height as f64) - 1.0).abs() < 0.005 {
        return Ok((p.clone(), seq.into()));
    }
    let short = s.width.min(s.height) as f64;
    let even = |v: f64| (v / 2.0).round() as u32 * 2;
    let (w, h) = if ratio >= 1.0 { (even(short * ratio), even(short)) } else { (even(short), even(short / ratio)) };
    let copy = Op::SequenceAdd { name: s.name.clone(), width: w, height: h, rate: None, copy_of: Some(seq.into()), fill: fit == Fit::Cover };
    let next = ops::apply(p, &[copy.into()], &ops::Stamp { author: Author::User, at: String::new() })?.0;
    let id = next.active_sequence.clone();
    Ok((Arc::new(next), id))
}

/// Waits for a film in the making. One that failed is an error, with what the scene said.
fn patient(m: &scenes::Making, wait: u64) -> Result<Value> {
    m.wait(Duration::from_secs(wait.min(50)));
    m.outcome()
}

fn exports(s: &Session) -> Result<PathBuf> {
    let dir = s.exports_dir();
    std::fs::create_dir_all(&dir).map_err(crate::store::io("Cannot create the exports folder"))?;
    Ok(dir)
}

/// Checks the arguments of an export and works out what it would make.
fn plan_export(s: &Arc<Session>, caller: Caller, a: ExportArgs, draft: bool) -> Result<Plan> {
    if caller == Caller::Agent && (a.path.is_some() || a.overwrite) {
        return Err(CoreError::new("not_allowed", "Agents export into the project's exports folder and never overwrite files"));
    }
    let film = a.file.as_deref().map(|f| finished(s, caller, f)).transpose()?;
    let mut p = film.as_ref().map_or_else(|| Ok(s.project()), |f| tf_media::film::as_project(f).map(Arc::new))?;
    let codec = a.codec.unwrap_or_else(|| film.as_ref().map_or(Codec::H264, |_| codec_of(&p)));
    let rules = a.place.map(Place::rules);
    let mb = a.max_mb.or(rules.as_ref().map(|r| r.mb));
    if mb.is_some_and(|m| !(0.05..=1e6).contains(&m)) {
        return Err(CoreError::invalid("maxMb is the size of the file in millions of bytes, at least 0.05"));
    }
    if mb.is_some() && (a.bitrate.is_some() || codec.pixel() == Pixel::Half) {
        return Err(CoreError::invalid("A size limit works with h264 and the hevc codecs, and takes the place of a bitrate"));
    }
    let mut id = a.sequence_id.clone().unwrap_or(p.active_sequence.clone());
    if p.sequence(&id).is_none() {
        return Err(CoreError::not_found("Sequence", &id));
    }
    if let Some(shape) = &a.shape {
        (p, id) = reshaped(&p, &id, shape, a.fit.unwrap_or(Fit::Cover))?;
    }
    let seq = p.sequence(&id).unwrap();
    let r = seq.rate;
    let time = |t: &Option<TimeArg>, or: Ticks| t.as_ref().map_or(Ok(or), |t| t.resolve(r)).map(|t| r.round(t));
    let (start, end) = (time(&a.start, 0)?, time(&a.end, seq.duration())?.min(seq.duration()));
    if start < 0 || end <= start {
        return Err(CoreError::new("empty_range", "There is nothing to export in this range"));
    }
    let short = seq.width.min(seq.height);
    let wanted = a.resolution.unwrap_or(if draft { short.min(540) } else { short });
    if !(64..=4320).contains(&wanted) {
        return Err(CoreError::invalid("The resolution is the shorter side in pixels, from 64 to 4320"));
    }
    if a.bitrate.is_some_and(|b| !(0.1..=800.0).contains(&b)) {
        return Err(CoreError::invalid("The bitrate is in megabits per second, from 0.1 to 800"));
    }
    let rate = a.fps.map(rate_from).transpose()?;
    let even = |v: u32| ((v as f64 * wanted as f64 / short as f64 / 2.0).round() as usize * 2).max(16);
    let out = match a.path {
        Some(p) => p,
        None => {
            let title = film.as_ref().map_or_else(|| format!("{} {}", p.title, seq.name), |f| f.file_stem().unwrap_or_default().to_string_lossy().into_owned());
            let name = match (&a.name, draft) {
                (Some(n), _) => clean_name(n)?,
                (None, true) => format!("range {}-{}", r.frame_at(start), r.frame_at(end)),
                (None, false) => match (&rules, mb) {
                    (Some(r), _) if a.max_mb.is_none() => clean_name(&format!("{title} for {}", r.name))?,
                    (_, Some(mb)) => clean_name(&format!("{title} {mb} MB"))?,
                    _ => clean_name(&title)?,
                },
            };
            let busy: Vec<PathBuf> = s.state().jobs.iter().filter(|j| j.busy()).map(|j| j.request.out.clone()).collect();
            free_name(&exports(s)?, &name, codec.extension(), &busy)
        }
    };
    let protected = p.assets.iter().chain(&s.project().assets).any(|x| s.lib.resolve(x) == out);
    if protected {
        return Err(CoreError::new("not_allowed", "The export would replace a source file"));
    }
    let request = Request { sequence_id: id, start, end, out, width: even(seq.width), height: even(seq.height), rate, codec, quality: a.quality, bitrate: a.bitrate, limit: mb.map(|m| (m * 1e6) as u64), overwrite: a.overwrite };
    let warnings = warnings(&p, &request, rules, film.is_some());
    Ok(Plan { project: p, request, film, warnings })
}

struct Plan {
    project: Arc<Project>,
    request: Request,
    /// The finished film it is made from, instead of the timeline.
    film: Option<PathBuf>,
    warnings: Vec<String>,
}

/// The kind a finished film has, when it can be written again.
fn codec_of(film: &Project) -> Codec {
    match film.assets.first().and_then(|a| a.video.as_ref()) {
        Some(v) if v.codec != "hevc" => Codec::H264,
        Some(v) if v.alpha => Codec::HevcAlpha,
        Some(v) if v.pix_fmt.starts_with("10") => Codec::Hevc10,
        Some(_) => Codec::Hevc,
        None => Codec::H264,
    }
}

/// What the one who asks should know before the film is made.
fn warnings(p: &Project, r: &Request, rules: Option<crate::limits::Rules>, film: bool) -> Vec<String> {
    let seq = p.sequence(&r.sequence_id).unwrap();
    let (rate, seconds) = (r.rate.unwrap_or(seq.rate), tf_core::time::to_seconds(r.end - r.start));
    let mut all = vec![];
    if let Some(l) = rules {
        if let Some(most) = l.seconds.filter(|m| seconds > *m) {
            all.push(format!("{} takes films of up to {most} s, this one has {seconds:.0} s", l.name));
        }
        if let Some(most) = l.fps.filter(|m| rate.as_f64() > *m + 0.01) {
            all.push(format!("{} takes up to {most} frames per second", l.name));
        }
        if let (Some(most), Some(limit)) = (l.mbit, r.limit)
            && r.fitting(rate, limit, seconds).bits() > most * 1e6
        {
            all.push(format!("{} takes up to {most} megabits per second. Give bitrate instead of the limit", l.name));
        }
    }
    if let Some(limit) = r.limit {
        let spec = r.fitting(rate, limit, seconds);
        let each = spec.bits() / ((r.width * r.height) as f64 * rate.as_f64());
        let (low, other) = if r.codec == Codec::H264 { (0.045, "codec hevc, ") } else { (0.03, "") };
        if each < low {
            all.push(format!("Little room: {:.1} megabits per second for {}x{}. Losses will show. Better with {other}a lower resolution or a shorter range", spec.bits() / 1e6, r.width, r.height));
        }
    }
    if film && p.assets.iter().any(|a| a.video.as_ref().is_some_and(|v| v.hdr)) {
        all.push("The film has high dynamic range, the new one the standard range".into());
    }
    all
}

fn start_export(s: &Arc<Session>, caller: Caller, a: ExportArgs, draft: bool) -> Result<Reply> {
    begin_export(s, caller, plan_export(s, caller, a, draft)?)
}

fn begin_export(s: &Arc<Session>, caller: Caller, plan: Plan) -> Result<Reply> {
    let mut v = s.enqueue(caller.author(), plan.project, plan.request, plan.film).view();
    if !plan.warnings.is_empty() {
        v["warnings"] = json!(plan.warnings);
    }
    Ok(v.into())
}

fn compress(s: &Arc<Session>, caller: Caller, a: Compress) -> Result<Reply> {
    if a.max_mb.is_none() && a.place.is_none() {
        return Err(CoreError::invalid("Say how large the film may be with maxMb, or where it goes with for"));
    }
    let same = a.codec.is_none() && a.resolution.is_none() && a.fps.is_none() && a.start.is_none() && a.end.is_none();
    let args = ExportArgs { name: a.name, start: a.start, end: a.end, resolution: a.resolution, fps: a.fps, codec: a.codec, max_mb: a.max_mb, place: a.place, file: a.file, ..Default::default() };
    let plan = plan_export(s, caller, args, false)?;
    // A copy would only lose something.
    if let (Some(film), Some(limit), true) = (&plan.film, plan.request.limit, same)
        && let Some(bytes) = std::fs::metadata(film).ok().map(|m| m.len()).filter(|b| *b <= limit)
    {
        return Ok(json!({ "state": "fits", "file": film, "bytes": bytes, "limit": limit, "warnings": plan.warnings }).into());
    }
    begin_export(s, caller, plan)
}

/// Size of the finished file and the space there is for it.
fn export_outlook(plan: &Plan) -> Value {
    let (p, r) = (&plan.project, &plan.request);
    let rate = r.rate.unwrap_or(p.sequence(&r.sequence_id).unwrap().rate);
    let seconds = tf_core::time::to_seconds(r.end - r.start);
    let spec = r.limit.map_or_else(|| r.spec(rate), |l| r.fitting(rate, l, seconds));
    let free = r.out.parent().and_then(|d| fs4::available_space(d).ok());
    let mut v = json!({
        "file": r.out, "width": r.width, "height": r.height, "fps": rate.as_f64(), "codec": r.codec.label(), "seconds": seconds,
        "frames": rate.frame_at(r.end - r.start), "mbitPerSecond": (spec.bits() / 1e5).round() / 10.0, "bytes": (spec.bits() * seconds / 8.0) as u64, "needed": tf_media::export::bytes_needed(&spec, seconds), "free": free,
    });
    if let Some(l) = r.limit {
        v["limit"] = json!(l);
        v["bytes"] = json!(l.min((spec.bits() * seconds / 8.0) as u64));
    }
    if !plan.warnings.is_empty() {
        v["warnings"] = json!(plan.warnings);
    }
    v
}

fn watch(h: &Arc<Host>, a: Watch) -> Value {
    let patience = Duration::from_secs(20);
    let began = Instant::now();
    let epoch = || h.epoch.load(Relaxed);
    let lang = || access::load().ui["lang"].take();
    let Some(s) = h.current() else {
        let settings = access::changes();
        while epoch() == a.epoch && access::changes() == settings && began.elapsed() < patience {
            std::thread::sleep(Duration::from_millis(100));
        }
        return json!({ "epoch": epoch(), "open": false, "recent": access::load().recent, "storage": storage::place(), "lang": lang() });
    };
    let same = epoch() == a.epoch;
    if same {
        s.wait(a.tick, patience);
    }
    if h.current().is_none_or(|now| !Arc::ptr_eq(&now, &s)) {
        return json!({ "epoch": 0, "open": h.current().is_some() });
    }
    let st = s.state();
    let mut v = json!({
        "epoch": epoch(), "tick": st.tick, "open": true, "dir": s.dir(), "revision": st.project.revision, "saved": st.saved,
        "undo": st.undo.last().map(|e| &e.label), "redo": st.redo.last().map(|e| &e.label),
        "selection": st.selection, "shown": st.shown, "playing": st.playing, "review": st.review, "recovered": s.recovered, "saveError": st.save_error,
        "jobs": st.jobs.iter().map(|j| j.view()).collect::<Vec<_>>(),
        "proposals": st.proposals.values().map(|p| json!({ "id": p.id, "label": p.label, "by": p.author, "base": p.base, "stale": p.base != st.project.revision, "diff": trimmed(&p.diff), "warnings": p.outcome.warnings })).collect::<Vec<_>>(),
        "making": st.making.iter().map(|m| m.view()).collect::<Vec<_>>(),
        "media": st.prep, "lang": lang(),
    });
    if !same || a.revision != st.project.revision {
        v["project"] = document(&st.project);
    }
    v
}

/// Project for the interface. Words of transcripts are fetched separately, they can be many.
fn document(p: &Project) -> Value {
    let light = Project { transcripts: vec![], ..p.clone() };
    let mut v = json!(light);
    v["transcripts"] = p.transcripts.iter().map(|t| json!({ "assetId": t.asset_id, "language": t.language, "words": t.words.len() })).collect();
    v["sheets"] = p.assets.iter().filter_map(|a| Some((a.id.clone(), json!(tf_media::library::thumb_sheet(a)?)))).collect::<serde_json::Map<_, _>>().into();
    v
}

/// Smaller schemas with the same meaning: no number formats, no null alternatives, times as text.
pub fn compact(v: &mut Value, defs: &Value) {
    match v {
        Value::Object(o) => {
            if let Some(name) = o.get("$ref").and_then(Value::as_str).and_then(|r| r.strip_prefix("#/$defs/")) {
                let about = o.get("description").cloned();
                let mut target = if name == "Time" { json!({ "type": "string" }) } else { defs[name].clone() };
                if let Some(d) = about {
                    target["description"] = d;
                }
                *v = target;
                return compact(v, defs);
            }
            if let Some(Value::Array(any)) = o.get("anyOf")
                && any.len() == 2
                && any[1] == json!({ "type": "null" })
            {
                let mut kept = any[0].clone();
                if let Some(d) = o.get("description") {
                    kept["description"] = d.clone();
                }
                *v = kept;
                return compact(v, defs);
            }
            // Enums with documented members carry one schema per member.
            if let Some(Value::Array(one)) = o.get("oneOf")
                && one.iter().all(|x| x["const"].is_string() || x["enum"].is_array())
            {
                let names: Vec<Value> = one.iter().flat_map(|x| x["enum"].as_array().cloned().unwrap_or_else(|| vec![x["const"].clone()])).collect();
                o.remove("oneOf");
                o.insert("enum".into(), json!(names));
            }
            for k in ["format", "minimum", "$defs", "additionalProperties"] {
                o.remove(k);
            }
            if o.get("default").is_some_and(|d| d.is_null() || d == "" || *d == json!([])) {
                o.remove("default");
            }
            if let Some(Value::Array(t)) = o.get("type").cloned() {
                let kept: Vec<_> = t.into_iter().filter(|t| t != "null").collect();
                o.insert("type".into(), if kept.len() == 1 { kept[0].clone() } else { json!(kept) });
            }
            o.values_mut().for_each(|x| compact(x, defs));
        }
        Value::Array(a) => a.iter_mut().for_each(|x| compact(x, defs)),
        _ => {}
    }
}

pub const NOTATION: &str = "Times: \"120f\" (frames), \"12.5s\", \"1:02.5\", \"hh:mm:ss:ff\".";

fn on<A: DeserializeOwned + JsonSchema + 'static>(name: &'static str, about: &'static str, tool: bool, reads_only: bool, run: fn(&Arc<Host>, Caller, A) -> Result<Reply>) -> Command {
    Command {
        name,
        about,
        tool,
        reads_only,
        schema: || {
            let mut v = schema_for!(A).to_value();
            let o = v.as_object_mut().unwrap();
            o.remove("$schema");
            o.remove("title");
            o.entry("properties").or_insert_with(|| json!({}));
            v
        },
        run: Box::new(move |h, c, v| {
            let args = serde_json::from_value(v).map_err(|e| CoreError::invalid(e.to_string()))?;
            run(h, c, args)
        }),
    }
}

pub fn all() -> &'static [Command] {
    static ALL: OnceLock<Vec<Command>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut list = tools();
        list.extend(window());
        list
    })
}

fn tools() -> Vec<Command> {
    vec![
        on("project_summary", "Overview of the open project: revision, sequence, tracks, counts, selection. Start here.", true, true, |h, _, _: Nothing| Ok(view::summary(&*h.session()?).into())),
        on("selection_get", "What the user is looking at: playhead, marked range, selected clips and the selected annotation.", true, true, |h, _, _: Nothing| {
            let s = h.session()?;
            let (p, sel) = { let st = s.state(); (st.project.clone(), st.selection.clone()) };
            let mut v = view::selection(&s, &p, &sel);
            if let Some([a, b]) = sel.range {
                let lines = view::speech(&p, p.active(), a, b, false);
                if !lines.is_empty() {
                    v["speech"] = json!(view::page(lines, None, Some(30)).0);
                }
            }
            Ok(v.into())
        }),
        on("timeline_range", "Clips, captions and annotations in a stretch of the timeline, one line each: id, frames, source time, asset, changed properties.", true, true, |h, _, a: Range| {
            let s = h.session()?;
            let (p, sel) = { let st = s.state(); (st.project.clone(), st.selection.range) };
            let (from, to) = span(&p, sel, &a.start, &a.end)?;
            let (seq, r) = (p.active(), p.active().rate);
            let wanted = |id: &String| a.track_ids.as_ref().is_none_or(|t| t.contains(id));
            let mut lines = vec![];
            for t in seq.tracks.iter().filter(|t| wanted(&t.id)) {
                lines.extend(t.clips.iter().filter(|c| c.start < to && c.end() > from).map(|c| format!("{} {}", t.name, view::clip_line(r, c))));
            }
            if a.track_ids.is_none() {
                lines.extend(seq.captions.iter().filter(|c| c.start < to && c.end > from).map(|c| format!("caption {} {}–{} {:?}", c.id, view::f(r, c.start), view::f(r, c.end), c.text)));
                let here = p.annotations.iter().filter(|n| n.anchor.sequence_id == seq.id && n.resolution.is_none() && n.placement.timeline_start < to && n.placement.timeline_end > from);
                lines.extend(here.map(|n| format!("note {}", view::note_line(&p, n))));
            }
            let mut v = paged("lines", lines, a.cursor, a.limit, p.revision);
            v["range"] = json!([view::f(r, from), view::f(r, to)]);
            Ok(v.into())
        }),
        on("clip_get", "Everything about clips: transform, look, mask, key, blend, transition and every keyframe.", true, true, |h, _, a: ClipIds| {
            let p = h.session()?.project();
            let seq = p.active();
            let list = a.clip_ids.iter().map(|id| Ok(view::clip(seq, seq.clip(id).ok_or_else(|| CoreError::not_found("Clip", id))?))).collect::<Result<Vec<_>>>()?;
            Ok(json!({ "revision": p.revision, "clips": list }).into())
        }),
        on("transcript_range", "Speech heard in a stretch of the timeline, with frames, or the words of one asset in its own time.", true, true, |h, _, a: Speech| {
            let s = h.session()?;
            let (p, sel) = { let st = s.state(); (st.project.clone(), st.selection.range) };
            if let Some(id) = &a.asset_id {
                let t = p.transcript(id).ok_or_else(|| CoreError::not_found("Transcript of", id))?;
                let time = |t: &Option<TimeArg>| t.as_ref().map(|t| t.resolve(p.active().rate)).transpose();
                let lines = view::asset_speech(t, time(&a.start)?.unwrap_or(0), time(&a.end)?.unwrap_or(Ticks::MAX), a.words);
                return Ok(paged("speech", lines, a.cursor, a.limit, p.revision).into());
            }
            let (from, to) = span(&p, sel, &a.start, &a.end)?;
            Ok(paged("speech", view::speech(&p, p.active(), from, to, a.words), a.cursor, a.limit, p.revision).into())
        }),
        on("transcript_search", "Find words in the speech on the timeline.", true, true, |h, _, a: Search| {
            let p = h.session()?.project();
            let seq = p.active();
            let needle: Vec<String> = a.query.split_whitespace().map(plain).filter(|w| !w.is_empty()).collect();
            if needle.is_empty() {
                return Err(CoreError::invalid("The query has no words"));
            }
            let words = captions::words_on_timeline(&p, seq, 0, seq.duration());
            let text: Vec<String> = words.iter().map(|w| plain(w.text)).collect();
            let hits: Vec<Value> = (0..words.len().saturating_sub(needle.len() - 1))
                .filter(|i| needle.iter().enumerate().all(|(k, n)| if k + 1 == needle.len() { text[i + k].starts_with(n) } else { text[i + k] == *n }))
                .map(|i| {
                    let around: Vec<&str> = words[i.saturating_sub(6)..(i + needle.len() + 6).min(words.len())].iter().map(|w| w.text).collect();
                    json!(format!("{}–{} {} …{}…", view::f(seq.rate, words[i].start), view::f(seq.rate, words[i + needle.len() - 1].end), words[i].clip_id, around.join(" ")))
                })
                .collect();
            Ok(paged("hits", hits, a.cursor, a.limit, p.revision).into())
        }),
        on("media_search", "List assets by name or kind.", true, true, |h, _, a: MediaSearch| {
            let s = h.session()?;
            let p = s.project();
            let q = a.query.to_lowercase();
            let online = |x: &Asset| s.lib.resolve(x).is_file();
            let fits = |x: &&Asset| {
                x.name.to_lowercase().contains(&q)
                    && match a.kind {
                        None => true,
                        Some(KindFilter::Video) => x.kind == AssetKind::Video,
                        Some(KindFilter::Audio) => x.kind == AssetKind::Audio,
                        Some(KindFilter::Image) => x.kind == AssetKind::Image,
                        Some(KindFilter::Offline) => !online(x),
                        Some(KindFilter::Unused) => !p.sequences.iter().any(|q| q.clips().any(|c| c.asset_id() == Some(&x.id))),
                    }
            };
            let lines: Vec<String> = p.assets.iter().filter(fits).map(|x| view::asset_line(&p, x, online(x))).collect();
            Ok(paged("assets", lines, a.cursor, a.limit, p.revision).into())
        }),
        on("media_import", "Add files or folders to the project. Agents may read the project folder and folders the user has allowed.", true, false, |h, c, a: Paths| Ok(json!(media::import(&h.session()?, c, &a.paths)?).into())),
        on("media_silences", "Pauses in the sound of an asset, in source time. Useful before removing dead air.", true, true, |h, _, a: Silence| {
            let s = h.session()?;
            let p = s.project();
            let asset = p.asset(&a.asset_id).ok_or_else(|| CoreError::not_found("Asset", &a.asset_id))?;
            let peaks = s.lib.source(asset)?.peaks()?;
            let list = tf_media::audio::silences(&peaks, a.threshold_db.unwrap_or(-40.0), tf_core::time::from_seconds(a.min_seconds.unwrap_or(0.5).clamp(0.05, 3600.0)));
            let l = tf_core::time::seconds_label;
            Ok(paged("silences", list.iter().map(|(a, b)| format!("{}–{}", l(*a), l(*b))).collect(), a.cursor, a.limit, p.revision).into())
        }),
        on("storage_info", "Where everything is kept and how much space projects and cache take, in bytes.", true, true, |_, _, _: Nothing| Ok(storage::usage().into())),
        on("transcript_import", "Attach a transcript file to an asset: word-timed JSON, SRT or WebVTT in source time.", true, false, |h, c, a: TranscriptFile| {
            let (d, words) = media::transcript(&h.session()?, c, &a.asset_id, &a.path, &a.language)?;
            Ok(json!({ "revision": d.revision, "words": words }).into())
        }),
        on("shots_list", "Shots of the film plan with their takes, reasons and approvals.", true, true, |h, _, _: Nothing| {
            let p = h.session()?.project();
            let shown = |shot: &Shot| p.active().clips().find_map(|c| p.asset(c.asset_id()?)?.origin.as_ref().filter(|o| o.shot_id.as_deref() == Some(&shot.id)).and_then(|o| Some((c.id.clone(), o.take?))));
            let list: Vec<Value> = p.shots.iter().map(|x| {
                let mut v = json!({ "id": x.id, "title": x.title, "plan": x.plan, "takes": x.takes.iter().map(|t| format!("{} {} {:?}", t.number, tf_core::time::seconds_label(t.duration), t.reason)).collect::<Vec<_>>() });
                if let Some((clip, take)) = shown(x) { v["onTimeline"] = json!({ "clipId": clip, "take": take }); }
                if let Some(n) = x.approved { v["approved"] = json!(n); }
                v
            }).collect();
            Ok(json!({ "revision": p.revision, "shots": list }).into())
        }),
        on("edit_batch", "Apply edits as one undoable step, all or nothing. See edit_help for operations. Name a step with \"as\" and use its new id later as \"$name\".", true, false, |h, c, a: Batch| perform(&*h.session()?, c, a.label.as_deref().unwrap_or("Edit"), Some(a.expected_revision), a.ops)),
        on("edit_help", "Operations for edit_batch and edit_preview. Without types: one line each. With types: full descriptions.", true, true, |_, _, a: HelpArgs| {
            let list = ops::signatures();
            if a.types.is_empty() {
                return Ok(json!({ "ops": list.iter().map(|x| &x.1).collect::<Vec<_>>(), "types": ops::shapes(), "notation": NOTATION }).into());
            }
            let schema = schema_for!(Op).to_value();
            let mut out = serde_json::Map::new();
            for t in &a.types {
                let one = schema["oneOf"].as_array().into_iter().flatten().find(|o| o["properties"]["type"]["const"] == json!(t));
                let one = one.ok_or_else(|| CoreError::not_found("Operation", t))?;
                let mut one = one.clone();
                compact(&mut one, &schema["$defs"]);
                one["properties"].as_object_mut().unwrap().remove("type");
                out.insert(t.clone(), one);
            }
            Ok(json!({ "ops": out }).into())
        }),
        on("edit_preview", "Try edits without changing the project. Returns a proposal with its diff. Look at it with preview_frame, then edit_commit or edit_reject.", true, false, |h, c, a: Batch| {
            let s = h.session()?;
            guard(&s, c, &a.ops)?;
            let id = s.propose(c, a.label.as_deref().unwrap_or("Proposal"), Some(a.expected_revision), a.ops)?;
            let st = s.state();
            let p = &st.proposals[&id];
            let mut v = json!({ "proposalId": id, "baseRevision": p.base, "diff": trimmed(&p.diff) });
            if !p.outcome.created.is_empty() { v["created"] = json!(p.outcome.created); }
            if !p.outcome.warnings.is_empty() { v["warnings"] = json!(p.outcome.warnings); }
            Ok(v.into())
        }),
        on("edit_commit", "Apply a proposal.", true, false, |h, c, a: ProposalId| Ok(done(h.session()?.accept(c, &a.proposal_id)?).into())),
        on("edit_reject", "Drop a proposal.", true, false, |h, _, a: ProposalId| { h.session()?.reject(&a.proposal_id)?; Ok(json!({ "ok": true }).into()) }),
        on("undo", "Undo the last change. Agents can undo their own changes only.", true, false, |h, c, a: Revision| Ok(done(h.session()?.travel(c, true, Some(a.expected_revision))?).into())),
        on("redo", "Redo what was undone.", true, false, |h, c, a: Revision| Ok(done(h.session()?.travel(c, false, Some(a.expected_revision))?).into())),
        on("clip_split", "Cut a clip and its linked sound.", true, false, |h, c, a: Split| one(&*h.session()?, c, "Split", Some(a.expected_revision), Op::ClipSplit { clip_id: a.clip_id, at: a.at })),
        on("clip_trim", "Set the timeline start or end of a clip.", true, false, |h, c, a: Trim| one(&*h.session()?, c, "Trim", Some(a.expected_revision), Op::ClipTrim { clip_id: a.clip_id, start: a.start, end: a.end, ripple: a.ripple })),
        on("clip_move", "Move clips to a time, by an offset or to another track.", true, false, |h, c, a: Move| one(&*h.session()?, c, "Move", Some(a.expected_revision), Op::ClipMove { clip_ids: a.clip_ids, start: a.start, by: a.by, track_id: a.track_id, overwrite: a.overwrite })),
        on("caption_add", "Add one caption.", true, false, |h, c, a: CaptionArgs| one(&*h.session()?, c, "Add caption", Some(a.expected_revision), Op::CaptionAdd { start: a.start, end: a.end, text: a.text })),
        on("audio_gain", "Set the level of clips or of a track in dB.", true, false, |h, c, a: Gain| {
            let op = match (a.clip_ids, a.track_id) {
                (Some(clip_ids), None) => serde_json::from_value(json!({ "type": "clip.set", "clipIds": clip_ids, "gainDb": a.gain_db })).map_err(|e| CoreError::invalid(e.to_string()))?,
                (None, Some(track_id)) => Op::TrackSet { track_id, name: None, gain_db: Some(a.gain_db), muted: None, solo: None, hidden: None, locked: None },
                _ => return Err(CoreError::invalid("Give clipIds or trackId")),
            };
            one(&*h.session()?, c, "Level", Some(a.expected_revision), op)
        }),
        on("audio_duck", "Lower a track while other tracks are audible.", true, false, |h, c, a: Duck| one(&*h.session()?, c, "Ducking", Some(a.expected_revision), Op::AudioDuck { track_id: a.track_id, by: a.by, amount_db: a.amount_db, threshold_db: None, attack: None, release: None })),
        on("annotation_list", "Notes pinned to frames or ranges: exact timeline frame, clip, source asset and time, link state.", true, true, |h, _, a: NoteList| {
            let p = h.session()?.project();
            let fits = |n: &&Annotation| match a.status {
                NoteFilter::All => true,
                NoteFilter::Open => n.resolution.is_none(),
                NoteFilter::Resolved => n.resolution.is_some(),
                NoteFilter::Detached => n.placement.link == LinkState::Detached,
            };
            let mut notes: Vec<&Annotation> = p.annotations.iter().filter(fits).collect();
            notes.sort_by_key(|n| n.placement.timeline_start);
            Ok(paged("annotations", notes.into_iter().map(|n| view::note(&p, n)).collect(), a.cursor, Some(a.limit.unwrap_or(20)), p.revision).into())
        }),
        on("annotation_get", "One note with its exact place, optionally with the marked frame as a picture.", true, true, |h, c, a: NoteId| {
            let s = h.session()?;
            let p = s.project();
            let n = find_note(&p, &a.id)?;
            let mut v = json!({ "revision": p.revision, "annotation": view::note(&p, n) });
            if !a.frame || n.placement.link == LinkState::Detached {
                return Ok(v.into());
            }
            let picture = frame(&s, c, FrameArgs { annotation_id: Some(a.id), size: Some(960), ..Default::default() })?;
            v["layers"] = picture.value["layers"].clone();
            Ok(Reply { value: v, image: picture.image })
        }),
        on("annotation_add", "Pin a note to a frame or a range, optionally to an area of the picture (fractions 0 to 1).", true, false, |h, c, a: NoteAdd| {
            one(&*h.session()?, c, "Add note", a.expected_revision, Op::AnnotationAdd { text: a.text, at: a.at, start: a.start, end: a.end, region: a.region, clip_id: a.clip_id })
        }),
        on("annotation_resolve", "Mark a note as done and say what was changed.", true, false, |h, c, a: NoteDone| one(&*h.session()?, c, "Resolve note", a.expected_revision, Op::AnnotationResolve { id: a.id, note: a.note })),
        on("show", "Point the user's window at a time, range, clips or note.", true, false, |h, _, a: Show| {
            let s = h.session()?;
            let mut st = s.state();
            let p = st.project.clone();
            let r = p.active().rate;
            let time = |t: &Option<TimeArg>| t.as_ref().map(|t| t.resolve(r)).transpose();
            let mut sel = Selection { playhead: st.selection.playhead, ..Default::default() };
            let (start, end, at) = (time(&a.start)?, time(&a.end)?, time(&a.at)?);
            if start.or(at).is_none() && a.clip_ids.as_ref().is_none_or(Vec::is_empty) && a.annotation_id.is_none() {
                return Err(CoreError::invalid("Say what to show: at, start with end, clipIds or annotationId"));
            }
            match (start, end) {
                (Some(x), Some(y)) if y > x => {
                    sel.range = Some([r.round(x), r.round(y)]);
                    sel.playhead = r.round(x);
                }
                (_, Some(_)) => return Err(CoreError::invalid("A range needs a start before its end")),
                (Some(x), None) => sel.playhead = r.floor(x).max(0),
                _ => {}
            }
            if let Some(ids) = a.clip_ids {
                for id in &ids { sel.playhead = p.active().clip(id).ok_or_else(|| CoreError::not_found("Clip", id))?.start; }
                sel.clip_ids = ids;
            }
            if let Some(id) = a.annotation_id {
                sel.playhead = find_note(&p, &id)?.placement.timeline_start;
                sel.annotation_id = Some(id);
            }
            if let Some(t) = at { sel.playhead = r.floor(t).max(0); }
            st.selection = sel;
            st.looked += 1;
            st.shown += 1;
            st.playing = a.play;
            drop(st);
            s.touch();
            Ok(json!({ "ok": true }).into())
        }),
        on("preview_frame", "Watch the cut or a finished file: one frame with `at`, or a sheet of pictures with their times. {every: \"1s\"} walks through the whole film, go on from `next`. {file} looks at an export. Also shows a note's frame and a proposal before it is applied.", true, true, |h, c, a: FrameArgs| frame(&h.session()?, c, a)),
        on("render_range", "Render a stretch as a small draft video. Returns an export id for export_status.", true, false, |h, c, a: RenderRange| start_export(&h.session()?, c, ExportArgs { start: Some(a.start), end: Some(a.end), quality: Quality::Draft, ..Default::default() }, true)),
        on("export_start", "Export the sequence or a range into the project's exports folder: up to 4K and beyond, 24 to 120 fps, any shape, H.264, HEVC or ProRes. Several exports queue up. They are finished even if you leave, export_status with wait tells how they went.", true, false, |h, c, a: ExportArgs| start_export(&h.session()?, c, a, false)),
        on("export_plan", "What export_start would make with the same arguments: size, frames, expected bytes, free disk space and warnings. Starts nothing.", true, true, |h, c, a: ExportArgs| {
            let s = h.session()?;
            Ok(export_outlook(&plan_export(&s, c, a, false)?).into())
        }),
        on("film_compress", "Make a film fit a size limit, for mail or an upload: give maxMb or a place in `for`. Keeps resolution, frame rate and codec and spends every bit the limit allows, so it needs no guessing at bitrates. Takes a finished file of any size, or the current cut. Wait for it with export_status: `likeness` tells how much of the picture is left, and preview_frame with `file` shows it.", true, false, |h, c, a: Compress| compress(&h.session()?, c, a)),
        on("scene_help", "How to make pictures from code: Three.js, canvas, HTML and CSS, or frames piped from a program in any language. Read before writing the first scene.", true, true, |_, _, _: Nothing| Ok(json!({ "guide": scenes::guide() }).into())),
        on("scene_write", "Write the code of a scene into the project. Nothing is drawn yet.", true, false, |h, _, a: SceneFiles| Ok(scenes::write(&*h.session()?, &a.scene, &a.files)?.into())),
        on("scene_look", "Draw a few moments of a scene as one picture, with its console output and errors. Makes no film.", true, true, |h, _, a: SceneLook| {
            let shape = scenes::Shape { width: a.width, height: a.height, fps: a.fps, seconds: a.seconds };
            let (value, image) = scenes::look(&h.session()?, &a.scene, &a.at, &shape, a.params, a.size.unwrap_or(960))?;
            Ok(Reply { value, image: Some(image) })
        }),
        on("scene_render", "Make a film from a scene and add it to the project. Rendering again replaces the earlier film wherever it is on the timeline.", true, false, |h, c, a: SceneRender| {
            let shape = scenes::Shape { width: a.width, height: a.height, fps: a.fps, seconds: a.seconds };
            let film = a.film.unwrap_or_else(|| a.scene.clone());
            let m = scenes::render(&h.session()?, c, scenes::Wanted { scene: a.scene, film, shape, params: a.params, transparent: a.transparent, codec: a.codec, place: a.place.map(Into::into) })?;
            Ok(patient(&m, a.wait.unwrap_or(25))?.into())
        }),
        on("scene_status", "Scenes with their films, and progress of films in the making.", true, true, |h, _, a: SceneStatus| {
            let s = h.session()?;
            match a.id {
                None => {
                    let making = s.state().making.clone();
                    let until = Instant::now() + Duration::from_secs(a.wait.unwrap_or(0).min(50));
                    making.iter().for_each(|m| m.wait(until.saturating_duration_since(Instant::now())));
                    Ok(scenes::list(&s).into())
                }
                Some(id) => Ok(patient(&*scenes::making(&s, &id)?, a.wait.unwrap_or(0))?.into()),
            }
        }),
        on("scene_cancel", "Stop a film in the making. Nothing is left behind.", true, false, |h, _, a: JobId| { scenes::making(&*h.session()?, &a.id)?.cancel(); Ok(json!({ "ok": true }).into()) }),
        on("frames_import", "Make one film from a folder of numbered pictures, the way 3D programs write them.", true, false, |h, c, a: FramesImport| {
            let m = scenes::from_pictures(&h.session()?, c, &a.path, a.fps, a.name.as_deref(), a.transparent, a.place.map(Into::into))?;
            Ok(patient(&m, a.wait.unwrap_or(25))?.into())
        }),
        on("previz_export", "Package a rough shot for an AI video generator: reference clip, first and last frame, path of the camera, description. Writes a folder in exports and sends nothing.", true, false, |h, _, a: Previz| {
            let s = h.session()?;
            let (p, sel) = { let st = s.state(); (st.project.clone(), st.selection.range) };
            let (start, end) = match &a.clip_id {
                Some(id) => { let c = p.active().clip(id).ok_or_else(|| CoreError::not_found("Clip", id))?; (c.start, c.end()) }
                None => span(&p, sel, &a.start, &a.end)?,
            };
            let r = p.active().rate;
            let (start, end) = (r.round(start).max(0), r.round(end).min(p.active().duration()));
            if end <= start { return Err(CoreError::new("empty_range", "There is nothing in this range")); }
            let resolution = a.resolution.unwrap_or(720);
            if !(240..=2160).contains(&resolution) { return Err(CoreError::invalid("The resolution goes from 240 to 2160")); }
            let name = clean_name(&a.name.unwrap_or_else(|| format!("previz {}-{}", r.frame_at(start), r.frame_at(end))))?;
            Ok(previz::make(&s, previz::Wanted { start, end, name, prompt: a.prompt, resolution })?.into())
        }),
        on("frame_save", "Save one frame at full size as PNG in the exports folder, for example as a cover.", true, false, |h, _, a: FrameSave| {
            let s = h.session()?;
            let p = s.project();
            let seq = p.active();
            let t = seq.rate.floor(a.at.map_or(Ok(s.state().selection.playhead), |t| t.resolve(seq.rate))?);
            if t < 0 { return Err(CoreError::invalid("Times start at 0")); }
            let name = clean_name(&a.name.unwrap_or_else(|| format!("{} {}", p.title, seq.rate.frame_at(t))))?;
            let out = free_name(&exports(&s)?, &name, "png", &[]);
            crate::store::write_atomic(&out, &picture::png(&s, &p, t)?, false)?;
            Ok(json!({ "file": out, "frame": view::f(seq.rate, t), "size": format!("{}x{}", seq.width, seq.height) }).into())
        }),
        on("export_status", "Progress and result of exports.", true, true, |h, _, a: ExportStatus| {
            let s = h.session()?;
            let one = a.id.map(|id| s.job(&id)).transpose()?;
            let jobs = one.as_ref().map_or_else(|| s.state().jobs.clone(), |j| vec![j.clone()]);
            let until = Instant::now() + Duration::from_secs(a.wait.unwrap_or(0).min(30));
            while jobs.iter().any(|j| j.busy()) && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
            }
            Ok(match one {
                Some(job) => job.view(),
                None => json!({ "exports": jobs.iter().rev().take(10).map(|j| j.view()).collect::<Vec<_>>(), "earlier": crate::jobs::earlier(&s, &jobs) }),
            }.into())
        }),
        on("export_cancel", "Stop an export. Nothing is left behind.", true, false, |h, _, a: JobId| {
            let s = h.session()?;
            let job = s.job(&a.id)?;
            job.cancel();
            s.touch();
            Ok(json!({ "ok": true }).into())
        }),
        on("caption_import", "Add captions from an SRT or WebVTT file.", true, false, |h, c, a: CaptionFile| {
            let s = h.session()?;
            let cues = captions::parse_subtitles(&media::read_text(&s, c, &a.path)?)?;
            let r = s.project().active().rate;
            let offset = a.offset.map_or(Ok(0), |t| t.resolve(r))?;
            let steps = cues.into_iter().map(|q| Op::CaptionAdd { start: (q.start + offset).into(), end: (q.end + offset).into(), text: q.text }.into()).collect();
            perform(&s, c, "Import captions", Some(a.expected_revision), steps)
        }),
        on("caption_export", "Write the captions of the sequence as SRT or WebVTT into the exports folder.", true, false, |h, c, a: CaptionExport| {
            let s = h.session()?;
            if c == Caller::Agent && a.path.is_some() {
                return Err(CoreError::new("not_allowed", "Agents write into the project's exports folder"));
            }
            let p = s.project();
            let vtt = matches!(a.format, SubtitleFormat::Vtt);
            let ext = if vtt { "vtt" } else { "srt" };
            if p.active().captions.is_empty() {
                return Err(CoreError::invalid("The sequence has no captions"));
            }
            let out = match a.path {
                Some(p) => p,
                None => free_name(&exports(&s)?, &clean_name(a.name.as_deref().unwrap_or(&p.title))?, ext, &[]),
            };
            crate::store::write_atomic(&out, captions::write_subtitles(&p.active().captions, vtt).as_bytes(), false)?;
            Ok(json!({ "file": out }).into())
        }),
    ]
}

/// Lower case without punctuation, for matching speech.
fn plain(w: &str) -> String {
    w.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn window() -> Vec<Command> {
    vec![
        on("watch", "Waits for news and returns the state of the window.", false, true, |h, _, a: Watch| Ok(watch(h, a).into())),
        on("app_info", "Version, settings, recent projects and the file types that can be imported.", true, true, |h, _, _: Nothing| {
            let agent = std::env::current_exe().map(|p| format!("\"{}\" mcp", p.display())).unwrap_or_default();
            let set = access::load();
            let moving = [&h.moving.done, &h.moving.total].map(|n| n.load(Relaxed));
            Ok(json!({ "version": env!("CARGO_PKG_VERSION"), "agentCommand": agent, "recent": set.recent, "cacheLimit": set.cache_limit, "copyMedia": set.copy_media, "ui": set.ui, "storage": storage::place(), "moving": moving, "extensions": tf_media::probe::EXTENSIONS }).into())
        }),
        on("storage_set", "Choose the folder that holds projects, settings and cache.", false, false, |h, _, a: StorageSet| Ok(json!({ "path": h.settle(&a.path, a.bring)? }).into())),
        on("storage_clear", "Empty the cache of waveforms and thumbnails. It fills again when needed.", true, false, |_, _, _: Nothing| Ok(json!({ "freed": storage::clear_cache()? }).into())),
        on("settings_set", "Change settings: size of the cache, whether imported files are copied into the project, language of the window as ui.lang.", true, false, |h, _, a: SettingsSet| {
            let s = access::change(|s| {
                s.cache_limit = a.cache_limit.map_or(s.cache_limit, |m| m.clamp(50, 1 << 20));
                s.copy_media = a.copy_media.unwrap_or(s.copy_media);
                if let Some(ui) = a.ui {
                    if !s.ui.is_object() { s.ui = json!({}); }
                    s.ui.as_object_mut().unwrap().extend(ui);
                }
            })?;
            if let Some(open) = h.current() { open.touch(); }
            Ok(json!({ "cacheLimit": s.cache_limit, "copyMedia": s.copy_media, "ui": s.ui }).into())
        }),
        on("host_open", "Open a project folder.", false, false, |h, _, a: PathArg| { h.open(&a.path)?; Ok(json!({ "ok": true }).into()) }),
        on("host_create", "Create a project folder.", false, false, |h, _, a: NewProject| Ok(json!({ "ok": true, "path": create(h, a.path, &a.title, (a.width, a.height), a.rate)? }).into())),
        on("project_list", "Projects on this computer, newest first. Works while none is open.", true, true, |h, _, _: Nothing| Ok(projects(h)?.into())),
        on("project_create", "Start a new project in the folder for projects and open it. The one that was open is saved and closed.", true, false, |h, _, a: Create| {
            idle(h)?;
            let dir = create(h, None, &a.title, (a.width.unwrap_or(1920), a.height.unwrap_or(1080)), rate_from(a.fps.unwrap_or(30.0))?)?;
            Ok(json!({ "ok": true, "path": dir, "revision": h.session()?.project().revision }).into())
        }),
        on("project_open", "Open another project. The one that was open is saved and closed.", true, false, |h, _, a: Which| {
            let dir = project_dir(&a.project)?;
            if h.current().is_none_or(|s| s.dir() != dir) {
                idle(h)?;
                h.open(&dir)?;
            }
            let s = h.session()?;
            let v = json!({ "ok": true, "path": dir, "title": s.project().title, "revision": s.project().revision });
            Ok(v.into())
        }),
        on("host_close", "Close the project.", false, false, |h, _, _: Nothing| { h.close()?; Ok(json!({ "ok": true }).into()) }),
        on("legacy_import", "Create a project from a first-generation TakeFoundry project.", false, false, |h, _, a: LegacyImport| {
            let dir = a.path.map_or_else(|| project_folder(&crate::legacy::title(&a.source)?), Ok)?;
            let (s, r) = crate::legacy::import(&a.source, &dir, h.headless)?;
            h.adopt(s)?;
            Ok(json!({ "ok": true, "path": h.session()?.dir(), "shots": r.shots, "takes": r.takes, "notes": r.notes, "missing": r.missing }).into())
        }),
        on("legacy_refresh", "Bring in takes and notes made in the old project since the import.", false, false, |h, _, _: Nothing| {
            let s = h.session()?;
            let source = s.project().imports.last().map(|i| i.source.clone()).ok_or_else(|| CoreError::invalid("This project was not imported from TakeFoundry 1"))?;
            let (d, r) = crate::legacy::refresh(&s, Path::new(&source))?;
            Ok(json!({ "revision": d.revision, "takes": r.takes, "notes": r.notes, "missing": r.missing }).into())
        }),
        on("project_save", "Write the project to disk now. It also happens by itself.", true, false, |h, _, _: Nothing| Ok(json!({ "saved": h.session()?.save()? }).into())),
        on("selection_set", "Tell agents what is selected.", false, false, |h, _, a: Selection| { h.session()?.select(a)?; Ok(json!({ "ok": true }).into()) }),
        on("proposal_project", "The project as it would be after a proposal.", false, true, |h, _, a: ProposalId| {
            let s = h.session()?;
            let p = s.state().proposals.get(&a.proposal_id).map(|p| p.project.clone()).ok_or_else(|| CoreError::not_found("Proposal", &a.proposal_id))?;
            Ok(document(&p).into())
        }),
        on("access_set", "Folders agents may read and whether their edits wait for approval.", false, false, |h, _, a: AccessArgs| {
            let s = h.session()?;
            let real = |p: PathBuf| p.canonicalize().map_err(|_| CoreError::new("not_found", format!("{} does not exist", p.display())));
            let (allow, forbid) = (a.allow.map(real).transpose()?, a.forbid);
            if allow.as_ref().is_some_and(|p| p.parent().is_none()) {
                return Err(CoreError::invalid("Choose a folder, not the whole disk"));
            }
            let g = access::set_grant(s.dir(), |g| {
                if let Some(p) = allow.filter(|p| !g.roots.contains(p)) { g.roots.push(p); }
                if let Some(p) = forbid { g.roots.retain(|r| *r != p); }
                if let Some(r) = a.review { g.review = r; }
            })?;
            s.state().review = g.review;
            s.touch();
            Ok(json!(g).into())
        }),
        on("media_relink", "Point an asset at its new location. With replace another file may take its place.", true, false, |h, c, a: Relink| Ok(done(media::relink(&h.session()?, c, &a.asset_id, &a.path, a.replace)?).into())),
        on("media_collect", "Copy files that lie outside the project into it, so the folder can move to another computer.", true, false, |h, c, _: Nothing| {
            let (revision, copied) = media::collect(&h.session()?, c)?;
            Ok(json!({ "revision": revision, "copied": copied }).into())
        }),
        on("media_find_missing", "Search a folder for missing files and link those that are the same.", true, false, |h, c, a: PathArg| Ok(json!({ "found": media::find_missing(&h.session()?, c, &a.path.to_string_lossy())? }).into())),
        on("shot_approve", "Choose the take for the finished film. People only.", false, false, |h, c, a: Approve| {
            let s = h.session()?;
            let d = media::direct(&s, c, "Approve take", json!({ "approve": a.shot_id, "take": a.take }), |p| {
                let shot = p.shots.iter_mut().find(|x| x.id == a.shot_id).ok_or_else(|| CoreError::not_found("Shot", &a.shot_id))?;
                if let Some(n) = a.take && !shot.takes.iter().any(|t| t.number == n && t.picture_asset.is_some()) {
                    return Err(CoreError::invalid(format!("Take {n} has no picture yet")));
                }
                shot.approved = a.take;
                Ok(vec![])
            })?;
            Ok(done(d).into())
        }),
        on("sequence_assemble", "New sequence from the approved or the newest takes of the shots.", true, false, |h, c, a: Assemble| {
            let s = h.session()?;
            Ok(done(media::direct(&s, c, "Assemble takes", json!({ "assemble": a.approved }), |p| Ok(vec![crate::legacy::assemble(p, &a.name, a.approved)?]))?).into())
        }),
        on("transcript_words", "Words of one asset with source times.", false, true, |h, _, a: AssetId| {
            let p = h.session()?.project();
            Ok(json!(p.transcript(&a.asset_id).ok_or_else(|| CoreError::not_found("Transcript of", &a.asset_id))?).into())
        }),
        on("play", "Start rendering ahead for playback.", false, false, |h, _, a: Play| {
            let s = h.session()?;
            let p = s.project();
            let (w, ht) = tf_media::render::preview_size(p.active(), a.size.clamp(64, 1920));
            let player = tf_media::playback::Player::start(s.lib.clone(), p.clone(), &p.active_sequence, a.from.max(0), w, ht).ok_or_else(|| CoreError::invalid("Nothing to play"))?;
            player.ready(std::time::Duration::from_millis(1500));
            let id = crate::store::random_hex(4);
            let end = player.end;
            *s.player.lock().unwrap() = Some((id.clone(), Arc::new(player)));
            Ok(json!({ "player": id, "end": end }).into())
        }),
        on("stop", "Stop playback.", false, false, |h, _, _: Nothing| { *h.session()?.player.lock().unwrap() = None; Ok(json!({ "ok": true }).into()) }),
    ]
}

pub fn find(name: &str) -> Result<&'static Command> {
    all().iter().find(|c| c.name == name).ok_or_else(|| CoreError::not_found("Command", name))
}

pub fn dispatch(h: &Arc<Host>, caller: Caller, name: &str, args: Value) -> Result<Reply> {
    let c = find(name)?;
    if caller == Caller::Agent && !c.tool {
        return Err(CoreError::new("not_allowed", format!("{name} is reserved for the user")));
    }
    // Somebody waits for the answer, whatever else the computer is busy with.
    tf_media::os::hurry(true);
    (c.run)(h, caller, if args.is_null() { json!({}) } else { args })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything else is a tool for agents. Whoever adds to this list decides that agents go without.
    #[test]
    fn agents_reach_everything_but_these() {
        // Decisions of the person: where data lives, what agents may read, which take is final, moving from version 1.
        let decisions = ["access_set", "legacy_import", "legacy_refresh", "shot_approve", "storage_set"];
        // What the window does for itself. Agents have project_open, project_create, show, selection_get,
        // transcript_range and preview_frame for the same purposes.
        let window = ["host_close", "host_create", "host_open", "play", "proposal_project", "selection_set", "stop", "transcript_words", "watch"];
        let mut without: Vec<&str> = all().iter().filter(|c| !c.tool).map(|c| c.name).collect();
        without.sort();
        let mut known = [&decisions[..], &window[..]].concat();
        known.sort();
        assert_eq!(without, known);
    }
}
