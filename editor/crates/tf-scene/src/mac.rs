// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! The web view of macOS, without a window on the screen.

use crate::footage::{self, Footage};
use crate::{Make, Order, Said, mime, say, vendor};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_core_foundation::*;
use objc2_core_graphics::*;
use objc2_foundation::*;
use objc2_web_kit::*;
use serde_json::{Value, json};
use std::cell::{OnceCell, RefCell};
use std::collections::HashSet;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;
use tf_core::*;
use tf_media::made::{Film, Layout};
use tf_media::os::Spec;

/// Longest silence of a scene before it counts as stuck.
const PATIENCE: u64 = 120;
const HOST: &str = include_str!("page/host.html");
const BRIDGE: &str = include_str!("page/bridge.js");
const POLICY: &str = "default-src scene: blob: data:; script-src scene: blob: data: 'unsafe-inline' 'unsafe-eval'; style-src scene: 'unsafe-inline'; object-src 'none'; form-action 'none'";

struct Shared<T>(T);
// SAFETY: requests and their data are only read elsewhere, and answered on the main thread.
unsafe impl<T> Send for Shared<T> {}

type Task = Shared<Retained<ProtocolObject<dyn WKURLSchemeTask>>>;

enum Body {
    Data(Shared<Retained<NSData>>),
    Pixels(Vec<u8>),
}

struct Picture {
    n: i64,
    body: Body,
    layout: Layout,
    task: Task,
}

struct Wanted {
    id: String,
    n: i64,
    w: usize,
    h: usize,
    task: Task,
}

struct Ivars {
    order: Order,
    root: PathBuf,
    pictures: Sender<Picture>,
    wanted: Sender<Wanted>,
    finished: Sender<Vec<Value>>,
    view: OnceCell<Retained<WKWebView>>,
    window: OnceCell<Retained<NSWindow>>,
    /// Requests the page has given up. Answering those is an error.
    gone: RefCell<HashSet<usize>>,
}

/// Seconds since the scene last did something.
static QUIET: AtomicU64 = AtomicU64::new(0);

fn stop(e: CoreError) -> ! {
    say(&Said::Failed { code: e.code.into(), message: e.message, place: None });
    std::process::exit(1)
}

fn key(task: &ProtocolObject<dyn WKURLSchemeTask>) -> usize {
    task as *const _ as *const c_void as usize
}

thread_local!(static HANDLER: OnceCell<Retained<Handler>> = const { OnceCell::new() });

/// Answers on the main thread, where the page also says that it no longer waits.
fn answer(task: Task, status: isize, kind: &'static str, body: Vec<u8>) {
    let parts = RefCell::new(Some((task, body)));
    let block = RcBlock::new(move || {
        let Some((task, body)) = parts.borrow_mut().take() else { return };
        reply(&task.0, status, kind, body);
    });
    // SAFETY: the block owns everything it uses and runs once.
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
}

fn reply(task: &ProtocolObject<dyn WKURLSchemeTask>, status: isize, kind: &str, body: Vec<u8>) {
    if HANDLER.with(|h| h.get().is_some_and(|h| h.ivars().gone.borrow_mut().remove(&key(task)))) {
        return;
    }
    let names = ["Content-Type", "Content-Security-Policy", "Cache-Control"].map(NSString::from_str);
    let values = [kind, POLICY, "no-store"].map(NSString::from_str);
    let fields = NSDictionary::from_slices(&[&*names[0], &*names[1], &*names[2]], &[&*values[0], &*values[1], &*values[2]]);
    unsafe {
        let Some(url) = task.request().URL() else { return };
        let version = NSString::from_str("HTTP/1.1");
        let Some(r) = NSHTTPURLResponse::initWithURL_statusCode_HTTPVersion_headerFields(NSHTTPURLResponse::alloc(), &url, status, Some(&version), Some(&fields)) else { return };
        task.didReceiveResponse(&r);
        task.didReceiveData(&NSData::from_vec(body));
        task.didFinish();
    }
}

fn number(query: &str, name: &str) -> i64 {
    text(query, name).parse().unwrap_or(0)
}
fn text<'a>(query: &'a str, name: &str) -> &'a str {
    query.split('&').find_map(|p| p.split_once('=').filter(|(k, _)| *k == name)).map_or("", |(_, v)| v)
}

define_class!(
    // SAFETY: NSObject has no requirements for subclasses, and there is no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "TakeFoundrySceneHandler"]
    #[ivars = Ivars]
    struct Handler;

    unsafe impl NSObjectProtocol for Handler {}

    unsafe impl WKURLSchemeHandler for Handler {
        #[unsafe(method(webView:startURLSchemeTask:))]
        fn start(&self, _view: &WKWebView, task: &ProtocolObject<dyn WKURLSchemeTask>) {
            QUIET.store(0, Relaxed);
            self.serve(task);
        }

        #[unsafe(method(webView:stopURLSchemeTask:))]
        fn stop(&self, _view: &WKWebView, task: &ProtocolObject<dyn WKURLSchemeTask>) {
            self.ivars().gone.borrow_mut().insert(key(task));
        }
    }

    unsafe impl WKNavigationDelegate for Handler {
        /// The page stays where it is. There is no way out to the network.
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide(&self, _view: &WKWebView, action: &WKNavigationAction, decide: &block2::DynBlock<dyn Fn(WKNavigationActionPolicy)>) {
            let to = unsafe { action.request().URL() }.and_then(|u| u.absoluteString()).map(|s| s.to_string()).unwrap_or_default();
            let inside = to.starts_with("scene://film/") || to.starts_with("about:") || to.starts_with("blob:scene:");
            decide.call((if inside { WKNavigationActionPolicy::Allow } else { WKNavigationActionPolicy::Cancel },));
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn died(&self, _view: &WKWebView) {
            stop(CoreError::new("scene_failed", "The scene crashed, most likely for want of memory"));
        }
    }
);

impl Handler {
    fn new(mtm: MainThreadMarker, ivars: Ivars) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ivars);
        // SAFETY: plain init of NSObject.
        unsafe { msg_send![super(this), init] }
    }

    fn serve(&self, task: &ProtocolObject<dyn WKURLSchemeTask>) {
        let me = self.ivars();
        let request = unsafe { task.request() };
        let url = request.URL();
        let path = url.as_ref().and_then(|u| u.path()).map(|p| p.to_string()).unwrap_or_default();
        let query = url.as_ref().and_then(|u| u.query()).map(|q| q.to_string()).unwrap_or_default();
        let owned = || Shared(objc2::Message::retain(task));
        if request.HTTPMethod().is_some_and(|m| m.to_string() == "POST") {
            let body = request.HTTPBody().unwrap_or_else(|| NSData::from_vec(vec![]));
            let words = || String::from_utf8_lossy(&body.to_vec()).into_owned();
            match path.as_str() {
                "/frame" => {
                    let layout = Layout { upside_down: number(&query, "flip") == 1, straight: number(&query, "straight") == 1, ..Default::default() };
                    let _ = me.pictures.send(Picture { n: number(&query, "n"), body: Body::Data(Shared(body)), layout, task: owned() });
                    return;
                }
                "/shot" => return self.shoot(number(&query, "n"), owned()),
                "/log" => say(&Said::Log(words())),
                "/failed" => {
                    let v: Value = serde_json::from_str(&words()).unwrap_or_default();
                    let file = v["file"].as_str().and_then(|f| f.strip_prefix("scene://film/")).unwrap_or_default();
                    let place = (!file.is_empty()).then(|| format!("{file}:{}:{}", v["line"].as_i64().unwrap_or(0), v["column"].as_i64().unwrap_or(0)));
                    say(&Said::Failed { code: "scene_failed".into(), message: v["message"].as_str().unwrap_or("The scene stopped").into(), place });
                    std::process::exit(1);
                }
                "/done" => {
                    let _ = me.finished.send(serde_json::from_str(&words()).unwrap_or_default());
                }
                _ => {}
            }
            return reply(task, 200, "text/plain", vec![]);
        }
        if path == "/footage" {
            let _ = me.wanted.send(Wanted {
                id: text(&query, "id").into(),
                n: number(&query, "n"),
                w: number(&query, "w").clamp(2, 8192) as usize,
                h: number(&query, "h").clamp(2, 8192) as usize,
                task: owned(),
            });
            return;
        }
        match self.file(&path) {
            Some((kind, bytes)) => reply(task, 200, kind, bytes),
            None => reply(task, 404, "text/plain", format!("{path} is not in the folder of the scene").into_bytes()),
        }
    }

    fn file(&self, path: &str) -> Option<(&'static str, Vec<u8>)> {
        let me = self.ivars();
        let html = "text/html; charset=utf-8";
        if path == "/" && me.order.entry != "index.html" {
            let page = HOST.replace("WIDTH", &me.order.width.to_string()).replace("HEIGHT", &me.order.height.to_string());
            return Some((html, format!("{}{page}", imports()).into_bytes()));
        }
        if let Some(bytes) = vendor(path) {
            return Some(("text/javascript; charset=utf-8", bytes.to_vec()));
        }
        let name = if path == "/" { "index.html" } else { path.trim_start_matches('/') };
        let real = me.root.join(name).canonicalize().ok().filter(|p| p.starts_with(&me.root))?;
        let bytes = std::fs::read(&real).ok()?;
        if name == "index.html" {
            let page = String::from_utf8_lossy(&bytes);
            // The names of the libraries have to be known before the first script.
            if !page.contains("importmap") {
                // Same length as the page, so places found here hold there.
                let low = page.to_ascii_lowercase();
                let after = |tag: &str| low.find(tag).and_then(|i| low[i..].find('>').map(|j| i + j + 1));
                let at = after("<head>").or_else(|| after("<head ")).or_else(|| after("<html")).or_else(|| after("<!doctype")).unwrap_or(0);
                return Some((html, format!("{}{}{}", &page[..at], imports(), &page[at..]).into_bytes()));
            }
        }
        Some((mime(&real), bytes))
    }

    /// Takes a picture of the whole page.
    fn shoot(&self, n: i64, task: Task) {
        let me = self.ivars();
        let (Some(view), Some(window)) = (me.view.get(), me.window.get()) else { return };
        let (w, h) = (me.order.width, me.order.height);
        let pictures = me.pictures.clone();
        let task = RefCell::new(Some(task));
        let done = RcBlock::new(move |image: *mut NSImage, e: *mut NSError| {
            let Some(task) = task.borrow_mut().take() else { return };
            // SAFETY: WebKit hands over a picture or an error.
            match unsafe { image.as_ref() }.and_then(|i| pixels(i, w, h)) {
                Some(data) => {
                    let _ = pictures.send(Picture { n, body: Body::Pixels(data), layout: Layout::default(), task });
                }
                None => stop(CoreError::new("scene_failed", format!("The page could not be drawn. {}", unsafe { e.as_ref() }.map(|e| e.localizedDescription().to_string()).unwrap_or_default()))),
            }
        });
        unsafe {
            let c = WKSnapshotConfiguration::new(self.mtm());
            // Given in points. On a dense screen a point is more than one pixel.
            c.setSnapshotWidth(Some(&NSNumber::new_f64(w as f64 / window.backingScaleFactor())));
            c.setAfterScreenUpdates(true);
            view.takeSnapshotWithConfiguration_completionHandler(Some(&c), &done);
        }
    }
}

fn imports() -> &'static str {
    "<script type=\"importmap\">{\"imports\":{\"three\":\"/three/three.module.js\",\"three/addons/\":\"/three/addons/\",\"previz\":\"/takefoundry/previz.js\"}}</script>"
}

fn pixels(image: &NSImage, w: usize, h: usize) -> Option<Vec<u8>> {
    let mut data = vec![0u8; w * h * 4];
    unsafe {
        let picture = image.CGImageForProposedRect_context_hints(std::ptr::null_mut(), None, None)?;
        let space = CGColorSpace::with_name(Some(kCGColorSpaceSRGB))?;
        let context = CGBitmapContextCreate(data.as_mut_ptr() as *mut c_void, w, h, 8, w * 4, Some(&space), CGImageAlphaInfo::PremultipliedLast.0)?;
        CGContext::draw_image(Some(&context), CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w as f64, h as f64)), Some(&picture));
    }
    Some(data)
}

/// Puts the pictures into a film, or shrinks and passes on the few that are wanted.
fn maker(order: Order, pictures: Receiver<Picture>, finished: Receiver<Vec<Value>>) {
    let mut film = match &order.make {
        Make::Film { out, codec, quality, bitrate } => {
            let spec = Spec { codec: *codec, width: order.width, height: order.height, rate: order.rate, quality: *quality, bitrate: *bitrate, sound: false, careful: false };
            Some(Film::create(out, spec).unwrap_or_else(|e| stop(e)))
        }
        Make::Stills { .. } => None,
    };
    let side = if let Make::Stills { side, .. } = order.make { side.max(16) } else { 0 };
    let mut done = 0;
    loop {
        match pictures.recv_timeout(Duration::from_millis(20)) {
            Ok(p) => {
                QUIET.store(0, Relaxed);
                let bytes = match &p.body {
                    // SAFETY: nobody changes the data of a request.
                    Body::Data(d) => unsafe { d.0.as_bytes_unchecked() },
                    Body::Pixels(v) => v,
                };
                match &mut film {
                    Some(f) => {
                        if p.n != f.frames() {
                            stop(CoreError::new("scene_failed", format!("Picture {} came instead of {}", p.n, f.frames())));
                        }
                        f.frame(bytes, p.layout).unwrap_or_else(|e| stop(e));
                    }
                    None => {
                        let (w, h, data) = smaller(bytes, &order, p.layout, side);
                        say(&Said::Still { frame: p.n, width: w, height: h, data: crate::base64(&data) });
                    }
                }
                done += 1;
                if done % 10 == 0 {
                    say(&Said::Done(done));
                }
                answer(p.task, 200, "text/plain", vec![]);
            }
            Err(_) => {
                if let Ok(camera) = finished.try_recv() {
                    if let Some(f) = film.take() {
                        f.finish().unwrap_or_else(|e| stop(e));
                    }
                    say(&Said::Finished { frames: done, camera });
                    std::process::exit(0);
                }
            }
        }
    }
}

/// Averages blocks of points, over black.
fn smaller(bytes: &[u8], order: &Order, layout: Layout, side: usize) -> (usize, usize, Vec<u8>) {
    let (w, h) = (order.width, order.height);
    let scale = (side as f64 / w.max(h) as f64).min(1.0);
    let [tw, th] = [w, h].map(|v| ((v as f64 * scale).round() as usize).max(1));
    let mut out = vec![255u8; tw * th * 4];
    for y in 0..th {
        let rows = y * h / th..((y + 1) * h / th).max(y * h / th + 1);
        for x in 0..tw {
            let columns = x * w / tw..((x + 1) * w / tw).max(x * w / tw + 1);
            let (mut sum, count) = ([0u32; 3], (rows.len() * columns.len()) as u32);
            for sy in rows.clone() {
                let sy = if layout.upside_down { h - 1 - sy } else { sy };
                for sx in columns.clone() {
                    let p = &bytes[(sy * w + sx) * 4..][..4];
                    let alpha = if layout.straight { p[3] as u32 } else { 255 };
                    for (s, v) in sum.iter_mut().zip(p) {
                        *s += *v as u32 * alpha / 255;
                    }
                }
            }
            for (o, s) in out[(y * tw + x) * 4..].iter_mut().zip(sum) {
                *o = (s / count) as u8;
            }
        }
    }
    (tw, th, out)
}

/// Films of the project, opened when the scene first asks for one.
fn projector(assets: Vec<Asset>, wanted: Receiver<Wanted>) {
    let mut footage = None;
    for r in wanted {
        let made = match &mut footage {
            Some(f) => Ok(f),
            None => Footage::open(&assets).map(|f| footage.insert(f)),
        };
        match made.and_then(|f| f.frame(&r.id, r.n, r.w, r.h)) {
            Ok(c) => answer(r.task, 200, "application/octet-stream", c.data.to_vec()),
            Err(e) => answer(r.task, 500, "text/plain", e.message.into_bytes()),
        }
    }
}

pub fn run(order: Order) -> ! {
    let mtm = MainThreadMarker::new().expect("runs on the main thread");
    let root = order.folder.canonicalize().unwrap_or_else(|_| stop(CoreError::not_found("Scene folder", &order.folder.display().to_string())));
    let page = order.entry == "index.html";
    if !root.join(&order.entry).is_file() {
        stop(CoreError::not_found("Scene file", &order.entry));
    }

    // The other side holds our input open for as long as it wants the film.
    std::thread::spawn(|| {
        let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
        std::process::exit(2);
    });
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(Duration::from_secs(1));
            if QUIET.fetch_add(1, Relaxed) >= PATIENCE {
                stop(CoreError::new("scene_failed", format!("The scene has not drawn anything for {PATIENCE} seconds. Look for a loop without an end")));
            }
        }
    });
    let (pictures, pictures_in) = channel();
    let (finished, finished_in) = channel();
    let (wanted, wanted_in) = channel();
    let for_maker = order.clone();
    std::thread::spawn(move || maker(for_maker, pictures_in, finished_in));
    let assets = order.footage.clone();
    std::thread::spawn(move || projector(assets, wanted_in));

    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    let why = NSString::from_str("Drawing a scene");
    let _awake = NSProcessInfo::processInfo().beginActivityWithOptions_reason(NSActivityOptions::UserInitiated | NSActivityOptions::LatencyCritical, &why);

    let stills = if let Make::Stills { at, .. } = &order.make { json!(at) } else { Value::Null };
    let films: Vec<Value> = order
        .footage
        .iter()
        .filter_map(|a| {
            let v = a.video.as_ref()?;
            let (frames, rate) = (footage::frames(a), footage::rate(a));
            Some(json!({ "id": a.id, "name": a.name, "width": v.width, "height": v.height, "fps": rate.as_f64(), "frames": frames, "seconds": time::to_seconds(rate.frame_start(frames)) }))
        })
        .collect();
    let facts = json!({
        "width": order.width, "height": order.height, "fps": order.rate.as_f64(), "frames": order.frames, "params": order.params,
        "entry": order.entry, "page": page, "stills": stills, "footage": films,
    });
    let script = NSString::from_str(&BRIDGE.replace("ORDER", &facts.to_string()));
    let (w, h) = (order.width as f64, order.height as f64);
    let handler = Handler::new(mtm, Ivars { order, root, pictures, wanted, finished, view: OnceCell::new(), window: OnceCell::new(), gone: RefCell::default() });
    HANDLER.with(|c| c.set(handler.clone()).ok());

    unsafe {
        let config = WKWebViewConfiguration::new(mtm);
        config.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
        config.setURLSchemeHandler_forURLScheme(Some(ProtocolObject::from_ref(&*handler)), &NSString::from_str("scene"));
        config.preferences().setInactiveSchedulingPolicy(WKInactiveSchedulingPolicy::None);
        let user = WKUserScript::initWithSource_injectionTime_forMainFrameOnly(WKUserScript::alloc(mtm), &script, WKUserScriptInjectionTime::AtDocumentStart, true);
        config.userContentController().addUserScript(&user);
        // Transparent where the page draws nothing.
        config.setValue_forKey(Some(&NSNumber::new_bool(false)), &NSString::from_str("drawsBackground"));

        let rect = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w, h));
        let view = WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), rect, &config);
        view.setNavigationDelegate(Some(ProtocolObject::from_ref(&*handler)));
        // Gives the page a size and a density. Nobody gets to see it.
        let window = NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), rect, NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, false);
        window.setReleasedWhenClosed(false);
        window.setContentView(Some(&view));
        // macOS slows a page down to a quarter once it has been out of sight for a second. Saying that
        // it does not matter whether it can be seen keeps its full speed.
        let ignore = sel!(_setWindowOcclusionDetectionEnabled:);
        let place = if view.respondsToSelector(ignore) {
            let _: () = msg_send![&*view, _setWindowOcclusionDetectionEnabled: false];
            CGPoint::new(-30_000.0, -30_000.0)
        } else {
            // One see-through point in the corner of the screen counts as visible.
            CGPoint::new(1.0 - w, 1.0 - h)
        };
        window.setAlphaValue(0.0);
        window.setIgnoresMouseEvents(true);
        window.setExcludedFromWindowsMenu(true);
        window.setCollectionBehavior(NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::IgnoresCycle | NSWindowCollectionBehavior::CanJoinAllSpaces);
        window.setFrameOrigin(place);
        window.orderFrontRegardless();
        let _ = handler.ivars().window.set(window);
        let _ = handler.ivars().view.set(view.clone());
        let start = NSURL::URLWithString(&NSString::from_str("scene://film/")).expect("a valid address");
        view.loadRequest(&NSURLRequest::requestWithURL(&start));
    }
    app.run();
    std::process::exit(0)
}
