// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Films made from code or from the pictures of other programs. The code lives in the project under
//! `scenes`, the films under `media/generated`, so the folder stays complete. Drawing happens in a
//! second process of this program, see [`tf_scene`].

use crate::jobs::{JobState, free_name};
use crate::media;
use crate::session::{Caller, Session};
use crate::store::{io, write_atomic};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tf_core::ops::{Placing, Step};
use tf_core::*;
use tf_media::made::{Film, Layout};
use tf_media::os::{self, Codec, Quality, Spec};
use tf_media::pixels::Pixels;
use tf_media::render::Canvas;
use tf_scene::{Make, Order, Said};

pub const SYSTEM: &str = "scene";
/// First argument that turns this program into the one that draws scenes.
pub const WORKER: &str = "scene-worker";

static PROGRAM: OnceLock<PathBuf> = OnceLock::new();

/// Which program draws scenes. This one, unless another is chosen and still there.
pub fn drawn_by(program: PathBuf) {
    let _ = PROGRAM.set(program);
}

pub fn root(s: &Session) -> PathBuf {
    s.dir().join("scenes")
}

/// Films of other programs lie here, films of scenes one folder deeper.
pub const FILMS: &str = "media/generated";

fn films(s: &Session) -> PathBuf {
    s.dir().join(FILMS)
}

/// Folder and file names: letters, digits, dots, dashes and spaces.
fn plain(name: &str, what: &str) -> Result<String> {
    let n = name.trim();
    let ok = !n.is_empty() && n.len() <= 80 && !n.starts_with('.') && !n.ends_with('.') && n.chars().all(|c| c.is_alphanumeric() || " -_.".contains(c));
    if ok { Ok(n.into()) } else { Err(CoreError::invalid(format!("{what} \"{name}\" needs a plain name: letters, digits, spaces, dots and dashes"))) }
}

/// The folder of a scene, for certain inside the project.
fn folder(s: &Session, name: &str, create: bool) -> Result<PathBuf> {
    let dir = root(s).join(plain(name, "The scene")?);
    if create {
        std::fs::create_dir_all(&dir).map_err(io("Cannot create the scene folder"))?;
    }
    let real = dir.canonicalize().map_err(|_| CoreError::not_found("Scene", name).with(json!({ "scenes": names(s) })))?;
    if real.starts_with(s.dir()) { Ok(real) } else { Err(CoreError::new("not_allowed", "The scene folder leads out of the project")) }
}

pub fn names(s: &Session) -> Vec<String> {
    let mut list: Vec<String> = std::fs::read_dir(root(s)).into_iter().flatten().flatten().filter(|e| entry(&e.path()).is_some()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    list.sort();
    list
}

/// The file a scene starts with.
fn entry(dir: &Path) -> Option<&'static str> {
    ["scene.js", "index.html"].into_iter().find(|f| dir.join(f).is_file())
}

/// Writes the files of a scene. Paths stay inside its folder.
pub fn write(s: &Session, name: &str, files: &BTreeMap<String, String>) -> Result<Value> {
    if files.is_empty() {
        return Err(CoreError::invalid("Give at least one file, for example scene.js"));
    }
    for (path, text) in files {
        if path.is_empty() || !Path::new(path).components().all(|c| matches!(c, Component::Normal(n) if !n.to_string_lossy().starts_with('.'))) {
            return Err(CoreError::invalid(format!("{path} is not a path inside the scene")));
        }
        if text.len() > 4 << 20 {
            return Err(CoreError::invalid(format!("{path} is larger than 4 MB")));
        }
    }
    let dir = folder(s, name, true)?;
    for (path, text) in files {
        let to = dir.join(path);
        let parent = to.parent().unwrap_or(&dir);
        std::fs::create_dir_all(parent).map_err(io("Cannot create the scene folder"))?;
        // A link inside the folder must not carry the text somewhere else.
        if !parent.canonicalize().is_ok_and(|p| p.starts_with(&dir)) || to.is_symlink() {
            return Err(CoreError::new("not_allowed", format!("{path} leads out of the scene")));
        }
        write_atomic(&to, text.as_bytes(), false)?;
    }
    if entry(&dir).is_none() {
        return Err(CoreError::invalid("A scene starts with scene.js or index.html"));
    }
    Ok(json!({ "scene": name, "folder": media::stored(s.dir(), &dir), "files": files.keys().collect::<Vec<_>>() }))
}

/// Size and speed of a film to make. The sequence decides what is left out.
#[derive(Clone, Debug, Default)]
pub struct Shape {
    pub width: Option<usize>,
    pub height: Option<usize>,
    pub fps: Option<f64>,
    pub seconds: Option<f64>,
}

impl Shape {
    fn settle(&self, s: &Session) -> Result<(usize, usize, Rate, i64)> {
        let p = s.project();
        let seq = p.active();
        let (sw, sh) = (seq.width as f64, seq.height as f64);
        let even = |v: f64| (v / 2.0).round() as usize * 2;
        let (w, h) = match (self.width, self.height) {
            (Some(w), Some(h)) => (w, h),
            (Some(w), None) => (w, even(w as f64 * sh / sw)),
            (None, Some(h)) => (even(h as f64 * sw / sh), h),
            (None, None) => (seq.width as usize, seq.height as usize),
        };
        if [w, h].iter().any(|v| !(16..=8192).contains(v) || v % 2 == 1) {
            return Err(CoreError::invalid(format!("{w}x{h} does not work. Sides are even and between 16 and 8192")));
        }
        let rate = self.fps.map_or(Ok(seq.rate), crate::commands::rate_from)?;
        let seconds = self.seconds.unwrap_or(5.0);
        let frames = (seconds * rate.as_f64()).round() as i64;
        if !(seconds.is_finite() && (1..=400_000).contains(&frames)) {
            return Err(CoreError::invalid("A film needs at least one frame and at most two hours"));
        }
        Ok((w, h, rate, frames))
    }
}

/// How to put the finished film on the timeline.
#[derive(Clone, Debug, Default)]
pub struct Place {
    pub at: Option<TimeArg>,
    pub track_id: Option<String>,
    pub mode: Placing,
}

#[derive(Default)]
struct Inside {
    state: Option<JobState>,
    result: Option<Result<Value>>,
    log: Vec<String>,
}

/// A film being made.
pub struct Making {
    pub id: String,
    /// What people see: the name of the scene or of the film.
    pub name: String,
    frames: i64,
    done: AtomicI64,
    stop: AtomicBool,
    child: Mutex<Option<Child>>,
    inside: Mutex<Inside>,
}

impl Making {
    pub fn state(&self) -> JobState {
        self.inside.lock().unwrap().state.unwrap_or(JobState::Queued)
    }
    pub fn busy(&self) -> bool {
        matches!(self.state(), JobState::Queued | JobState::Running)
    }
    /// Frames that are ready.
    pub fn done(&self) -> i64 {
        self.done.load(Relaxed)
    }
    pub fn view(&self) -> Value {
        let i = self.inside.lock().unwrap();
        let state = i.state.unwrap_or(JobState::Queued);
        let mut v = json!({ "id": self.id, "name": self.name, "state": state });
        match &i.result {
            Some(Ok(r)) => v.as_object_mut().unwrap().extend(r.as_object().cloned().unwrap_or_default()),
            Some(Err(e)) => v["error"] = json!(e),
            None if state == JobState::Running => v["progress"] = json!({ "frames": self.done.load(Relaxed), "of": self.frames }),
            None => {}
        }
        if !i.log.is_empty() {
            v["log"] = json!(i.log);
        }
        v
    }
    /// The view, or the error with the console of the scene when it failed.
    pub fn outcome(&self) -> Result<Value> {
        let i = self.inside.lock().unwrap();
        if let Some(Err(e)) = &i.result {
            let mut about = e.details.clone().unwrap_or_else(|| json!({}));
            about["id"] = json!(self.id);
            if !i.log.is_empty() {
                about["log"] = json!(i.log);
            }
            return Err(e.clone().with(about));
        }
        drop(i);
        Ok(self.view())
    }
    pub fn cancel(&self) {
        self.stop.store(true, Relaxed);
        if let Some(c) = &mut *self.child.lock().unwrap() {
            let _ = c.kill();
        }
    }
    /// Until it is finished or `wait` is over.
    pub fn wait(&self, wait: Duration) {
        let until = Instant::now() + wait;
        while self.busy() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// Two films at a time. More would only take turns on the graphics processor.
struct Turn;
static TURNS: (Mutex<usize>, Condvar) = (Mutex::new(2), Condvar::new());
impl Turn {
    fn take() -> Self {
        let mut free = TURNS.0.lock().unwrap();
        while *free == 0 {
            free = TURNS.1.wait(free).unwrap();
        }
        *free -= 1;
        Turn
    }
}
impl Drop for Turn {
    fn drop(&mut self) {
        *TURNS.0.lock().unwrap() += 1;
        TURNS.1.notify_one();
    }
}

/// Codes stay the same across processes.
fn known(code: &str) -> &'static str {
    ["not_found", "disk_full", "io_error", "no_encoder", "encode_failed", "unsupported_system", "out_of_memory", "invalid_argument", "file_exists"].into_iter().find(|c| *c == code).unwrap_or("scene_failed")
}

/// Runs the second process and passes on what it says.
fn draw(order: &Order, making: Option<&Making>, mut hear: impl FnMut(Said)) -> Result<()> {
    let failed = |e: std::io::Error| CoreError::new("scene_failed", format!("Scenes cannot be drawn: {e}"));
    let program = PROGRAM.get().filter(|p| p.exists()).cloned().map_or_else(std::env::current_exe, Ok).map_err(failed)?;
    let mut child = Command::new(program).arg(WORKER).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(failed)?;
    // Held open to the end: the other side stops when it closes.
    let mut input = child.stdin.take().expect("piped");
    let output = BufReader::new(child.stdout.take().expect("piped"));
    writeln!(input, "{}", json!(order)).map_err(failed)?;
    let mut own = Some(child);
    if let Some(m) = making {
        *m.child.lock().unwrap() = own.take();
        if m.stop.load(Relaxed) {
            m.cancel();
        }
    }
    let mut result = Err(CoreError::new("scene_failed", "The scene ended without a film"));
    for line in output.lines() {
        let Ok(line) = line else { break };
        match serde_json::from_str(&line) {
            Ok(Said::Failed { code, message, place }) => {
                let e = CoreError::new(known(&code), message);
                result = Err(match place {
                    Some(p) => e.with(json!({ "at": p })),
                    None => e,
                });
            }
            Ok(said) => {
                if matches!(said, Said::Finished { .. }) {
                    result = Ok(());
                }
                hear(said);
            }
            // WebKit may print something of its own.
            Err(_) => {}
        }
    }
    if let Some(m) = making {
        own = m.child.lock().unwrap().take();
        if m.stop.load(Relaxed) {
            result = Err(CoreError::new("cancelled", "Cancelled"));
        }
    }
    if let Some(mut c) = own {
        let _ = c.kill();
        let _ = c.wait();
    }
    result
}

/// Films and pictures of the project a scene may show.
fn footage(s: &Session) -> Vec<Asset> {
    let p = s.project();
    p.assets
        .iter()
        .filter(|a| a.video.is_some())
        .filter_map(|a| {
            let path = s.lib.resolve(a);
            path.is_file().then(|| Asset { path: path.to_string_lossy().into_owned(), origin: None, ..a.clone() })
        })
        .collect()
}

/// A picture of the code and of everything else that decides what the film looks like.
fn signature(dir: &Path, facts: &Value, footage: &[Asset]) -> Result<String> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() => walk(&e.path(), out),
                Ok(t) if t.is_file() && !e.file_name().to_string_lossy().starts_with('.') => out.push(e.path()),
                _ => {}
            }
        }
    }
    let mut files = vec![];
    walk(dir, &mut files);
    files.sort();
    let mut h = Sha256::new();
    let mut code = String::new();
    for f in files {
        h.update(f.strip_prefix(dir).unwrap_or(&f).to_string_lossy().as_bytes());
        let bytes = std::fs::read(&f).map_err(io("Cannot read the scene"))?;
        h.update((bytes.len() as u64).to_le_bytes());
        h.update(&bytes);
        if bytes.len() < 4 << 20 {
            code += &String::from_utf8_lossy(&bytes);
        }
    }
    h.update(facts.to_string());
    let params = facts["params"].to_string();
    for a in footage.iter().filter(|a| [&a.id, &a.name].iter().any(|n| code.contains(*n) || params.contains(*n))) {
        h.update(&a.fingerprint.sha256);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn order(s: &Session, name: &str, shape: &Shape, params: Value, make: Make) -> Result<Order> {
    let dir = folder(s, name, false)?;
    let entry = entry(&dir).ok_or_else(|| CoreError::invalid("A scene starts with scene.js or index.html"))?;
    let (width, height, rate, frames) = shape.settle(s)?;
    Ok(Order { folder: dir, entry: entry.into(), width, height, rate, frames, params, footage: footage(s), make })
}

/// Draws a few moments without making a film.
pub fn look(s: &Arc<Session>, name: &str, at: &[TimeArg], shape: &Shape, params: Value, size: usize) -> Result<(Value, Vec<u8>)> {
    let mut o = order(s, name, shape, params, Make::Stills { at: vec![], side: 0 })?;
    let mut frames = at.iter().map(|t| Ok(o.rate.frame_at(t.resolve(o.rate)?))).collect::<Result<Vec<_>>>()?;
    if frames.is_empty() {
        frames = (0..6).map(|i| (o.frames - 1) * i / 5).collect();
    }
    frames.sort();
    frames.dedup();
    if frames.len() > 16 || frames.iter().any(|f| !(0..o.frames).contains(f)) {
        return Err(CoreError::invalid(format!("Ask for up to 16 moments between 0f and {}f. Give seconds for a longer scene", o.frames - 1)));
    }
    let size = size.clamp(160, 2560);
    let side = crate::picture::cell(size, frames.len(), (o.width as usize, o.height as usize));
    o.make = Make::Stills { at: frames, side };
    let (mut pictures, mut labels, mut written, mut log, mut camera) = (vec![], vec![], vec![], vec![], vec![]);
    let _turn = Turn::take();
    draw(&o, None, |said| match said {
        Said::Still { frame, width, height, data } => {
            labels.push(format!("{frame}f"));
            written.push(format!("{}  {frame}f", tf_core::time::seconds_label(o.rate.frame_start(frame))));
            pictures.push(Canvas { w: width, h: height, data: Pixels::from(&crate::server::unbase64(&data)[..]) });
        }
        Said::Log(line) => log.push(line),
        Said::Finished { camera: c, .. } => camera = c,
        _ => {}
    })
    .map_err(|e| if log.is_empty() { e } else { let at = e.details.clone().unwrap_or_default(); e.with(json!({ "at": at["at"], "log": log })) })?;
    let mut v = json!({ "scene": name, "frames": labels, "of": o.frames, "size": format!("{}x{}", o.width, o.height) });
    if !log.is_empty() {
        v["log"] = json!(log);
    }
    if !camera.is_empty() {
        v["camera"] = json!(camera);
    }
    Ok((v, crate::picture::sheet(s, &pictures, &written, size)?))
}

pub struct Wanted {
    pub scene: String,
    /// Name of the film. A scene can become several films with different parameters.
    pub film: String,
    pub shape: Shape,
    pub params: Value,
    pub transparent: bool,
    pub codec: Option<Codec>,
    pub place: Option<Place>,
}

/// Starts making the film of a scene. A film that already looks like this is used again.
pub fn render(s: &Arc<Session>, caller: Caller, w: Wanted) -> Result<Arc<Making>> {
    let codec = w.codec.unwrap_or(if w.transparent { Codec::HevcAlpha } else { Codec::Hevc });
    if w.transparent && !codec.transparent() {
        return Err(CoreError::invalid("Transparency needs hevcAlpha or proRes4444"));
    }
    let film = plain(&w.film, "The film")?;
    let quality = Quality::High;
    let mut o = order(s, &w.scene, &w.shape, w.params, Make::Stills { at: vec![], side: 0 })?;
    let facts = json!({ "width": o.width, "height": o.height, "rate": o.rate, "frames": o.frames, "params": o.params, "codec": codec, "three": tf_scene::three_version(), "program": env!("CARGO_PKG_VERSION") });
    let origin = SceneFilm { name: w.scene.clone(), film: film.clone(), sha256: signature(&o.folder, &facts, &o.footage)?, params: o.params.clone() };
    let making = begin(s, &film, o.frames);
    let same = s.project().assets.iter().rev().find(|a| made_from(a).is_some_and(|x| x.sha256 == origin.sha256) && s.lib.resolve(a).is_file()).cloned();
    let (session, job) = (s.clone(), making.clone());
    let place = w.place;
    run(making.clone(), s.clone(), move || {
        if let Some(a) = same {
            let mut v = settle(&session, caller, Ok(a.id), &origin, place)?;
            v["unchanged"] = json!(true);
            return Ok(v);
        }
        let work = Work::new(&films(&session), &job.id)?;
        let part = work.0.join(format!("film.{}", codec.extension()));
        let spec = Spec { codec, width: o.width, height: o.height, rate: o.rate, quality, bitrate: None, sound: false, careful: false };
        room(&work.0, &spec, o.frames)?;
        o.make = Make::Film { out: part.clone(), codec, quality, bitrate: None };
        let (began, mut camera) = (Instant::now(), vec![]);
        draw(&o, Some(&job), |said| match said {
            Said::Done(n) => {
                job.done.store(n, Relaxed);
                session.touch();
            }
            Said::Log(line) => job.inside.lock().unwrap().log.push(line),
            Said::Finished { camera: c, .. } => camera = c,
            _ => {}
        })?;
        let elapsed = began.elapsed().as_secs_f64();
        let out = free_name(&films(&session).join("scenes"), &film, codec.extension(), &[]);
        std::fs::create_dir_all(films(&session).join("scenes")).map_err(io("Cannot create the folder for films"))?;
        std::fs::rename(&part, &out).map_err(io("Cannot finish the film"))?;
        if !camera.is_empty() {
            let text = json!({ "scene": origin.name, "fps": o.rate.as_f64(), "frames": camera });
            write_atomic(&camera_file(&out), text.to_string().as_bytes(), false)?;
        }
        let v = settle(&session, caller, Err(&out), &origin, place);
        if v.is_err() {
            let _ = std::fs::remove_file(&out);
            let _ = std::fs::remove_file(camera_file(&out));
        }
        let mut v = v?;
        v["elapsed"] = json!((elapsed * 100.0).round() / 100.0);
        if !camera.is_empty() {
            v["camera"] = json!(media::stored(session.dir(), &camera_file(&out)));
        }
        Ok(v)
    });
    Ok(making)
}

/// Where the path of the camera is kept: next to the film.
pub fn camera_file(film: &Path) -> PathBuf {
    film.with_extension("camera.json")
}

pub fn made_from(a: &Asset) -> Option<&SceneFilm> {
    a.origin.as_ref()?.scene.as_ref()
}

/// A folder for unfinished files. It goes away with them.
struct Work(PathBuf);
impl Work {
    fn new(films: &Path, id: &str) -> Result<Self> {
        let dir = films.join(format!(".work-{}-{id}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(io("Cannot create a folder for the film"))?;
        Ok(Self(dir))
    }
}
impl Drop for Work {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn room(dir: &Path, spec: &Spec, frames: i64) -> Result<()> {
    let need = tf_media::export::bytes_needed(spec, time::to_seconds(spec.rate.frame_start(frames)));
    match fs4::available_space(dir) {
        Ok(free) if free < need => Err(CoreError::new("disk_full", format!("The film needs about {} MB free, {} MB available", need >> 20, free >> 20))),
        _ => Ok(()),
    }
}

fn begin(s: &Arc<Session>, name: &str, frames: i64) -> Arc<Making> {
    let mut st = s.state();
    st.counter += 1;
    let m = Arc::new(Making {
        id: format!("m{}", st.counter),
        name: name.into(),
        frames,
        done: AtomicI64::new(0),
        stop: AtomicBool::new(false),
        child: Mutex::default(),
        inside: Mutex::default(),
    });
    st.making.push(m.clone());
    while st.making.len() > 50 {
        let Some(i) = st.making.iter().position(|m| !m.busy()) else { break };
        st.making.remove(i);
    }
    drop(st);
    s.touch();
    m
}

fn run(m: Arc<Making>, s: Arc<Session>, work: impl FnOnce() -> Result<Value> + Send + 'static) {
    std::thread::spawn(move || {
        let _turn = Turn::take();
        let result = if m.stop.load(Relaxed) {
            Err(CoreError::new("cancelled", "Cancelled"))
        } else {
            m.inside.lock().unwrap().state = Some(JobState::Running);
            s.touch();
            work()
        };
        let mut i = m.inside.lock().unwrap();
        i.state = Some(match &result {
            Ok(_) => JobState::Done,
            Err(e) if e.code == "cancelled" => JobState::Cancelled,
            Err(_) => JobState::Failed,
        });
        i.result = Some(result);
        drop(i);
        s.touch();
    });
}

/// Adds the film to the project, shows it wherever its earlier version was, and places it if asked.
fn settle(s: &Arc<Session>, caller: Caller, film: Result<String, &Path>, origin: &SceneFilm, place: Option<Place>) -> Result<Value> {
    let from = AssetOrigin { system: SYSTEM.into(), scene: Some(origin.clone()), ..Default::default() };
    let id = match film {
        Ok(id) => id,
        Err(path) => {
            let probed = media::probe_all(&[path.to_path_buf()]).pop().expect("one answer for one file")?;
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let mut id = String::new();
            media::direct(s, caller, "Add film", json!({ "scene": origin.name }), |p| {
                id = p.alloc("a");
                p.assets.push(Asset { origin: Some(from), ..media::asset(id.clone(), name, media::stored(s.dir(), path), probed) });
                Ok(vec![])
            })?;
            s.queue_prepare([id.clone()]);
            id
        }
    };
    let mut v = json!({});
    let mut swapped = vec![];
    // Someone may be editing right now. The film fits the newest state just as well.
    for attempt in 0.. {
        let (p, steps);
        (p, steps, swapped) = placing(s, &id, origin, place.clone());
        if steps.is_empty() {
            v["revision"] = json!(p.revision);
            break;
        }
        match crate::commands::perform(s, caller, &format!("Film {}", origin.film), Some(p.revision), steps) {
            Ok(reply) => v = reply.value,
            Err(e) if e.code == "conflict" && attempt < 5 => continue,
            // The film is there and can be placed by hand.
            Err(e) => v["notPlaced"] = json!(e),
        }
        break;
    }
    v["assetId"] = json!(id);
    if !swapped.is_empty() {
        v["swapped"] = json!(swapped);
    }
    let p = s.project();
    if let Some(a) = p.asset(&id) {
        v["film"] = json!(crate::view::asset_line(&p, a, true));
        v["file"] = json!(s.lib.resolve(a));
        v["bytes"] = json!(a.fingerprint.size);
    }
    Ok(v)
}

/// Steps that show a new film where its earlier version is, or put it where it is wanted.
fn placing(s: &Session, id: &str, origin: &SceneFilm, place: Option<Place>) -> (Arc<Project>, Vec<Step>, Vec<String>) {
    let p = s.project();
    let (mut steps, mut swapped): (Vec<Step>, _) = (vec![], vec![]);
    let earlier: Vec<&Asset> = p.assets.iter().filter(|a| a.id != id && made_from(a).is_some_and(|x| x.name == origin.name && x.film == origin.film)).collect();
    let is_earlier = |c: &Clip| earlier.iter().any(|a| c.asset_id() == Some(&a.id));
    for c in p.active().tracks.iter().filter(|t| !t.locked).flat_map(|t| &t.clips).filter(|c| is_earlier(c)) {
        steps.push(ops::Op::ClipSwap { clip_id: c.id.clone(), asset_id: id.into(), source_in: None, whole: false }.into());
        swapped.push(c.id.clone());
    }
    // The earlier version leaves the project with the same step, so undo brings both back.
    for a in &earlier {
        let left = p.sequences.iter().any(|q| q.clips().any(|c| c.asset_id() == Some(&a.id) && !swapped.contains(&c.id)));
        if !left {
            steps.push(ops::Op::AssetDelete { asset_id: a.id.clone() }.into());
        }
    }
    // A film that is on the timeline already stays where it is.
    if let Some(pl) = place.filter(|_| swapped.is_empty()) {
        steps.push(insertion(s, &p, id, pl));
    }
    (p, steps, swapped)
}

fn insertion(s: &Session, p: &Project, id: &str, place: Place) -> Step {
    let start = Some(place.at.unwrap_or_else(|| p.active().rate.floor(s.state().selection.playhead).into()));
    ops::Op::ClipInsert { asset_id: id.into(), track_id: place.track_id, start, source_in: None, duration: None, audio: None, audio_track_id: None, mode: place.mode }.into()
}

/// Makes a film from the numbered pictures another program has written.
pub fn from_pictures(s: &Arc<Session>, caller: Caller, path: &str, fps: Option<f64>, name: Option<&str>, transparent: bool, place: Option<Place>) -> Result<Arc<Making>> {
    let dir = media::locate(s, caller, path)?;
    if !dir.is_dir() {
        return Err(CoreError::invalid(format!("{path} is not a folder with pictures")));
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map_err(io("Cannot read the folder"))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| ["png", "jpg", "jpeg", "tif", "tiff", "webp", "exr", "heic", "bmp"].contains(&e.to_string_lossy().to_lowercase().as_str())) && !p.file_name().unwrap_or_default().to_string_lossy().starts_with('.'))
        .collect();
    files.sort_by_key(|p| numbered(&p.file_name().unwrap_or_default().to_string_lossy()));
    let first = files.first().ok_or_else(|| CoreError::invalid(format!("There are no pictures in {path}")))?;
    let (w, h, _) = os::still_size(first)?;
    let (w, h) = (w as usize, h as usize);
    let rate = fps.map_or(Ok(s.project().active().rate), crate::commands::rate_from)?;
    let film = plain(name.unwrap_or(&dir.file_name().unwrap_or_default().to_string_lossy()), "The film")?;
    let codec = if transparent { Codec::HevcAlpha } else { Codec::Hevc };
    let making = begin(s, &film, files.len() as i64);
    let (session, job) = (s.clone(), making.clone());
    run(making.clone(), s.clone(), move || {
        let work = Work::new(&films(&session), &job.id)?;
        let part = work.0.join(format!("film.{}", codec.extension()));
        let spec = Spec { codec, width: w, height: h, rate, quality: Quality::High, bitrate: None, sound: false, careful: false };
        room(&work.0, &spec, files.len() as i64)?;
        let mut out = Film::create(&part, spec)?;
        // Reading pictures takes far longer than encoding them, so several are read at once.
        for group in files.chunks(8) {
            if job.stop.load(Relaxed) {
                return Err(CoreError::new("cancelled", "Cancelled"));
            }
            let read: Vec<Result<os::Still>> = std::thread::scope(|sc| {
                let all: Vec<_> = group.iter().map(|f| sc.spawn(move || os::still(f, w.max(h)))).collect();
                all.into_iter().map(|t| t.join().unwrap_or_else(|_| Err(CoreError::new("unreadable_media", "A picture could not be read")))).collect()
            });
            for (still, file) in read.into_iter().zip(group) {
                let still = still?;
                if (still.w, still.h) != (w, h) {
                    return Err(CoreError::invalid(format!("{} is {}x{}, the first picture is {w}x{h}", file.display(), still.w, still.h)));
                }
                out.frame(&still.data, Layout::default())?;
            }
            job.done.store(out.frames(), Relaxed);
            session.touch();
        }
        out.finish()?;
        let to = free_name(&films(&session), &film, codec.extension(), &[]);
        std::fs::rename(&part, &to).map_err(io("Cannot finish the film"))?;
        let done = media::import(&session, caller, &[to.to_string_lossy().into_owned()])?;
        let id = done.assets.first().cloned().unwrap_or_default();
        let mut v = json!({ "revision": done.revision });
        if let Some(pl) = place {
            let step = insertion(&session, &session.project(), &id, pl);
            match crate::commands::perform(&session, caller, &format!("Film {film}"), None, vec![step]) {
                Ok(reply) => v = reply.value,
                Err(e) => v["notPlaced"] = json!(e),
            }
        }
        v["assetId"] = json!(id);
        v["file"] = json!(to);
        Ok(v)
    });
    Ok(making)
}

/// Sorts frame2 before frame10.
fn numbered(name: &str) -> Vec<(String, u64)> {
    let mut out = vec![(String::new(), 0u64)];
    let mut digits = false;
    for c in name.to_lowercase().chars() {
        if let Some(d) = c.to_digit(10) {
            let last = out.last_mut().unwrap();
            last.1 = last.1.saturating_mul(10).saturating_add(d as u64);
            digits = true;
        } else {
            if digits {
                out.push((String::new(), 0));
                digits = false;
            }
            out.last_mut().unwrap().0.push(c);
        }
    }
    out
}

/// The guide for whoever writes scenes.
pub fn guide() -> String {
    let program = std::env::current_exe().map_or_else(|_| "takefoundry".into(), |p| p.display().to_string());
    let addons: Vec<&str> = tf_scene::addons().filter(|a| a.ends_with(".js") && !a.starts_with("libs/")).collect();
    include_str!("scenes.md").replace("PROGRAM", &program).replace("VERSION", tf_scene::three_version()).replace("ADDONS", &addons.join(" "))
}

pub fn making(s: &Session, id: &str) -> Result<Arc<Making>> {
    s.state().making.iter().find(|m| m.id == id).cloned().ok_or_else(|| CoreError::not_found("Film in the making", id))
}

/// Scenes of the project with the films made from them, and what is being drawn now.
pub fn list(s: &Session) -> Value {
    let p = s.project();
    let scenes: Vec<Value> = names(s)
        .into_iter()
        .map(|n| {
            let films: Vec<String> = p.assets.iter().filter(|a| made_from(a).is_some_and(|x| x.name == n)).map(|a| crate::view::asset_line(&p, a, s.lib.resolve(a).is_file())).collect();
            json!({ "scene": n, "starts": entry(&root(s).join(&n)), "films": films })
        })
        .collect();
    let making: Vec<Value> = s.state().making.iter().rev().take(10).map(|m| m.view()).collect();
    json!({ "scenes": scenes, "making": making })
}

/// Removes films of scenes that neither the project nor its last backup mentions, and what a crash
/// left behind. Runs before a project opens, when nothing can be undone any more. Older backups may
/// miss a film then. It can be made again, and ten versions of every film would fill the disk.
pub fn sweep(dir: &Path) {
    let films = dir.join(FILMS);
    let list = |d: &Path| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let documents = ["project.json", "autosave.json"].map(|f| dir.join(f)).into_iter().chain(list(&dir.join("backups")).into_iter().max());
    let texts: Vec<String> = documents.filter_map(|f| std::fs::read_to_string(f).ok()).collect();
    for path in [&films, &films.join("scenes")].iter().flat_map(|d| list(d)) {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if name.starts_with(".work-") {
            let _ = std::fs::remove_dir_all(&path);
        } else if path.parent().is_some_and(|p| p.ends_with("scenes")) && path.is_file() {
            let film = name.strip_suffix(".camera.json").unwrap_or(&name);
            let film = json!(format!("{FILMS}/scenes/{film}")).to_string();
            // The path of the camera belongs to a film with either ending.
            let film = film.trim_matches('"');
            if !texts.iter().any(|t| t.contains(film)) {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
}
