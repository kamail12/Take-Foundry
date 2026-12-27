// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Films from code, the way an agent makes them: through the real program and its second process.
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;
use tf_core::ops;

mod common;
use common::*;

const DOTS: &str = "export default ({ canvas, width, height }) => {
  const g = canvas.getContext('2d')
  return (t, n) => {
    g.clearRect(0, 0, width, height)
    g.fillStyle = COLOUR
    g.fillRect(0, 0, width / 2, height)
    console.log('frame', n)
  }
}";

fn studio() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let (home, film) = (dir.path().join("home"), dir.path().join("film"));
    cli(&home, &["new", film.to_str().unwrap(), "--size", "320x180", "--fps", "30"]);
    (dir, home, film.canonicalize().unwrap())
}

fn dots(colour: &str) -> Value {
    json!({ "scene.js": DOTS.replace("COLOUR", &format!("'{colour}'")) })
}

fn files(dir: &Path) -> Vec<String> {
    let mut all: Vec<String> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    all.sort();
    all
}

#[test]
fn a_scene_becomes_a_film_and_can_be_made_again() {
    let (_dir, home, film) = studio();
    let mut a = Agent::start(&home, &["--project", film.to_str().unwrap()]);
    a.tool("scene_write", json!({ "scene": "dots", "files": dots("#ff0000") }));

    let look = a.ask("tools/call", json!({ "name": "scene_look", "arguments": { "scene": "dots", "at": ["0f", "1s"] } }));
    let about: Value = serde_json::from_str(look["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!((&about["frames"], &about["log"]), (&json!(["0f", "30f"]), &json!(["frame 0", "frame 30"])));
    assert_eq!(look["content"][1]["mimeType"], "image/jpeg");

    let made = a.tool("scene_render", json!({ "scene": "dots", "seconds": 1, "place": { "at": "10f" } }));
    assert_eq!((&made["state"], &made["log"][29]), (&json!("done"), &json!("frame 29")), "{made}");
    let (first, clip) = (made["assetId"].clone(), made["created"][0]["ids"][0].clone());
    assert!(made["film"].as_str().unwrap().contains("320x180 30.000fps 1s scene=dots uses=1"), "{made}");

    // The same code is not drawn twice, other code takes the same place.
    let same = a.tool("scene_render", json!({ "scene": "dots", "seconds": 1 }));
    assert_eq!((&same["unchanged"], &same["assetId"]), (&json!(true), &first));
    a.tool("scene_write", json!({ "scene": "dots", "files": dots("#0000ff") }));
    let again = a.tool("scene_render", json!({ "scene": "dots", "seconds": 1 }));
    assert_eq!(again["swapped"], json!([clip]), "{again}");
    let line = a.tool("timeline_range", json!({}))["lines"][0].as_str().unwrap().to_string();
    assert!(line.contains("10f–40f") && line.contains(again["assetId"].as_str().unwrap()), "{line}");
    let undone = a.tool("undo", json!({ "expectedRevision": again["revision"] }));
    assert!(undone["diff"]["changes"].to_string().contains(first.as_str().unwrap()), "{undone}");
    a.tool("redo", json!({ "expectedRevision": undone["revision"] }));

    // With other parameters and another name it is a film of its own.
    let other = a.tool("scene_render", json!({ "scene": "dots", "seconds": 1, "film": "glass", "transparent": true, "params": { "x": 1 } }));
    assert!(other["file"].as_str().unwrap().ends_with("scenes/glass.mov"), "{other}");
    let scenes = a.tool("scene_status", json!({}));
    assert_eq!(scenes["scenes"][0]["films"].as_array().unwrap().len(), 2, "{scenes}");
    a.leave();

    // What nothing mentions any more goes away with the next start, except for what a backup needs.
    let kept = films(&film);
    assert_eq!(kept, ["dots 2.mp4", "dots.mp4", "glass.mov"]);
    std::fs::remove_dir_all(film.join("backups")).unwrap();
    std::fs::create_dir_all(film.join("media/generated/.work-1-m1")).unwrap();
    cli(&home, &["project_summary", "--project", film.to_str().unwrap()]);
    assert_eq!(films(&film), ["dots 2.mp4", "glass.mov"]);
    assert_eq!(files(&film.join("media/generated")), ["scenes"]);

    // Drawing the same scene again and again does not fill the disk.
    for n in 0..6 {
        cli(&home, &["scene_render", &json!({ "scene": "dots", "seconds": 1, "params": { "n": n } }).to_string(), "--project", film.to_str().unwrap()]);
    }
    assert!(films(&film).len() <= 4, "{:?}", films(&film));
}

fn films(film: &Path) -> Vec<String> {
    files(&film.join("media/generated/scenes"))
}

#[test]
fn mistakes_come_back_with_their_place() {
    let (_dir, home, film) = studio();
    let mut a = Agent::start(&home, &["--project", film.to_str().unwrap()]);
    let mut wrong = |code: &str| {
        a.tool("scene_write", json!({ "scene": "bad", "files": { "scene.js": code } }));
        a.fails("scene_look", json!({ "scene": "bad", "at": ["0f"] }))
    };
    let e = wrong("export default () => {\n  console.log('before')\n  return () => missing.thing()\n}");
    assert_eq!((&e["code"], &e["details"]["log"]), (&json!("scene_failed"), &json!(["before"])));
    assert!(e["message"].as_str().unwrap().contains("missing") && e["details"]["at"].as_str().unwrap().starts_with("scene.js:3:"), "{e}");
    let e = wrong("export default () => {\n  const = 1\n}");
    assert!(e["message"].as_str().unwrap().contains("SyntaxError") && e["details"]["at"].as_str().unwrap().starts_with("scene.js:2"), "{e}");
    assert!(wrong("export const x = 1")["message"].as_str().unwrap().contains("default export"));
    assert!(wrong("import 'three/addons/none.js'\nexport default () => () => {}")["code"] == "scene_failed");
    assert!(wrong("export default () => () => {}")["message"].as_str().unwrap().contains("Nothing was drawn"));
    assert_eq!(a.fails("scene_look", json!({ "scene": "none" }))["code"], "not_found");
    let e = a.fails("scene_render", json!({ "scene": "bad", "seconds": 1 }));
    assert_eq!(e["code"], "scene_failed");
    assert_eq!(files(&film.join("media/generated")), Vec::<String>::new());
    a.leave();
}

#[test]
fn a_scene_stays_in_its_folder_and_off_the_network() {
    let (dir, home, film) = studio();
    let mut a = Agent::start(&home, &["--project", film.to_str().unwrap()]);
    for path in ["../out.js", "/tmp/out.js", "a/../../out.js", ".hidden"] {
        assert_eq!(a.fails("scene_write", json!({ "scene": "s", "files": { "scene.js": "", path: "x" } }))["code"], "invalid_argument", "{path}");
    }
    for name in ["../film", "", ".git", "a/b"] {
        assert_eq!(a.fails("scene_write", json!({ "scene": name, "files": { "scene.js": "" } }))["code"], "invalid_argument", "{name}");
    }
    #[cfg(unix)]
    {
        std::fs::create_dir_all(film.join("scenes")).unwrap();
        std::os::unix::fs::symlink(dir.path(), film.join("scenes/link")).unwrap();
        assert_eq!(a.fails("scene_write", json!({ "scene": "link", "files": { "scene.js": "" } }))["code"], "not_allowed");
    }
    std::fs::write(dir.path().join("secret.txt"), "secret").unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let code = format!(
        "export default async ({{ canvas }}) => {{
  const tried = {{}}
  const attempt = async (name, f) => {{ try {{ tried[name] = await f() }} catch (e) {{ tried[name] = 'refused' }} }}
  await attempt('network', async () => (await fetch('http://127.0.0.1:{port}/')).status)
  await attempt('socket', async () => new Promise((ok, no) => {{ const s = new WebSocket('ws://127.0.0.1:{port}/'); s.onopen = () => ok('open'); s.onerror = no }}))
  await attempt('up', async () => (await fetch('../../../secret.txt')).ok)
  await attempt('coded', async () => (await fetch('scene://film/%2e%2e/%2e%2e/project.json')).ok)
  await attempt('own', async () => (await fetch('note.txt')).text())
  location.href = 'http://127.0.0.1:{port}/'
  const g = canvas.getContext('2d')
  g.fillRect(0, 0, 9, 9)
  return () => console.log(JSON.stringify(tried))
}}"
    );
    a.tool("scene_write", json!({ "scene": "nosy", "files": { "scene.js": code, "note.txt": "mine" } }));
    let v = a.tool("scene_look", json!({ "scene": "nosy", "at": ["0f"] }));
    let tried: Value = serde_json::from_str(v["log"][0].as_str().unwrap()).unwrap();
    assert_eq!(tried, json!({ "network": "refused", "socket": "refused", "up": false, "coded": false, "own": "mine" }));
    assert!(listener.accept().is_err(), "something reached the network");
    a.leave();
}

#[test]
fn a_scene_that_never_ends_can_be_stopped() {
    let (_dir, home, film) = studio();
    let mut a = Agent::start(&home, &["--project", film.to_str().unwrap()]);
    a.tool("scene_write", json!({ "scene": "stuck", "files": { "scene.js": "export default ({ canvas }) => { canvas.getContext('2d'); return (t, n) => { while (n > 3); } }" } }));
    let v = a.tool("scene_render", json!({ "scene": "stuck", "wait": 1 }));
    assert_eq!(v["state"], "running", "{v}");
    // Everything else goes on.
    let began = Instant::now();
    a.tool("project_summary", json!({}));
    assert!(began.elapsed().as_millis() < 500);
    a.tool("scene_cancel", json!({ "id": v["id"] }));
    let e = a.fails("scene_status", json!({ "id": v["id"], "wait": 5 }));
    assert_eq!(e["code"], "cancelled");
    assert_eq!(files(&film.join("media/generated")), Vec::<String>::new());
    a.leave();
}

#[test]
fn three_and_pages_draw_and_show_footage() {
    let (dir, home, film) = studio();
    let blue = dir.path().join("blue.png");
    std::fs::write(&blue, tf_media::os::picture_file(64, 36, &[0, 0, 255, 255].repeat(64 * 36), None).unwrap()).unwrap();
    cli(&home, &["add", film.to_str().unwrap(), blue.to_str().unwrap()]);
    let mut a = Agent::start(&home, &["--project", film.to_str().unwrap()]);
    let three = "import * as THREE from 'three'
import { RoundedBoxGeometry } from 'three/addons/geometries/RoundedBoxGeometry.js'
export default async ({ canvas, width, height, footage }) => {
  const renderer = new THREE.WebGLRenderer({ canvas })
  renderer.setSize(width, height, false)
  const clip = await footage('blue.png')
  const scene = new THREE.Scene()
  const camera = new THREE.PerspectiveCamera(40, width / height, 0.1, 50)
  scene.add(new THREE.Mesh(new THREE.PlaneGeometry(20, 20), new THREE.MeshBasicMaterial({ map: clip.texture(THREE) })))
  scene.add(new THREE.Mesh(new RoundedBoxGeometry(1, 1, 0.1, 2, 0.01), new THREE.MeshBasicMaterial({ color: '#00ff00' })))
  return async (t) => {
    await clip.seek(t)
    camera.position.set(0, 0, 5 - t)
    renderer.render(scene, camera)
    return camera
  }
}";
    let page = "<!doctype html><html><head><style>body{margin:0;background:#00ff00}
div{position:absolute;inset:0;background:#0000ff;animation:go 1s linear both}@keyframes go{from{left:0}to{left:100%}}</style></head><body><div></div></body></html>";
    a.tool("scene_write", json!({ "scene": "box", "files": { "scene.js": three } }));
    a.tool("scene_write", json!({ "scene": "page", "files": { "index.html": page } }));
    let made = a.tool("scene_render", json!({ "scene": "box", "seconds": 1, "place": { "at": "0f" } }));
    assert_eq!(made["state"], "done", "{made}");
    a.tool("scene_render", json!({ "scene": "page", "seconds": 1, "place": { "at": "30f" } }));
    let packed = a.tool("previz_export", json!({ "start": "0f", "end": "30f", "prompt": "A green stone" }));
    let text = packed["prompt"].as_str().unwrap();
    assert!(text.starts_with("A green stone\n") && text.contains("the camera moves forward by 1.0"), "{text}");
    let folder = Path::new(packed["folder"].as_str().unwrap());
    assert_eq!(files(folder), ["camera.json", "first.png", "last.png", "prompt.txt", "reference.mp4", "shot.json"]);
    let camera: Value = serde_json::from_slice(&std::fs::read(folder.join("camera.json")).unwrap()).unwrap();
    assert_eq!(camera[0]["path"].as_array().unwrap().len(), 30);
    a.leave();

    let p = tf_engine::store::Store::open(&film).unwrap().project;
    let dir = dir.path().join("cache");
    let mut r = tf_media::Renderer::new(std::sync::Arc::new(tf_media::Library::new(dir, film.clone()).unwrap()), 64, 0).unwrap();
    let mut at = |frame: i64, x: usize, y: usize| -> [u8; 3] {
        let seq = p.active();
        let c = r.frame(&p, seq, seq.rate.frame_start(frame), 320, 180, tf_media::render::Options { strict: true }).unwrap();
        c.data[(y * 320 + x) * 4..][..3].try_into().unwrap()
    };
    let close = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 12);
    assert!(close(at(5, 160, 90), [0, 255, 0]) && close(at(5, 10, 10), [0, 0, 255]), "{:?} {:?}", at(5, 160, 90), at(5, 10, 10));
    // Half way through its second the blue sheet has left half of the page.
    assert!(close(at(45, 80, 90), [0, 255, 0]) && close(at(45, 240, 90), [0, 0, 255]), "{:?} {:?}", at(45, 80, 90), at(45, 240, 90));
}

/// The example of the guide is what assistants start from, so it has to work as printed.
#[test]
fn the_rough_film_of_the_guide_works() {
    let (_dir, home, film) = studio();
    let mut a = Agent::start(&home, &["--project", film.to_str().unwrap()]);
    let guide = include_str!("../../tf-engine/src/scenes.md");
    let part = guide.split("## Rough film").nth(1).unwrap();
    let code: String = part.lines().skip_while(|l| !l.starts_with("    ")).take_while(|l| l.is_empty() || l.starts_with("    ")).map(|l| format!("{}\n", l.trim_start())).collect();
    a.tool("scene_write", json!({ "scene": "rough", "files": { "scene.js": code } }));
    let made = a.tool("scene_render", json!({ "scene": "rough", "seconds": 6, "fps": 24, "width": 640, "height": 360, "place": { "at": "0f" } }));
    assert!(made["state"] == "done" && made["film"].as_str().unwrap().contains("640x360 24.000fps 6s"), "{made}");
    let packed = a.tool("previz_export", json!({ "start": "0s", "end": "6s" }));
    let text = packed["prompt"].as_str().unwrap();
    assert!(text.contains("turns left by") || text.contains("circles right"), "{text}");
    a.leave();
}

/// A camera bolted to a flying thing sees it at the same place of the picture, however it tilts.
/// One that only rides along does not.
#[test]
fn a_camera_can_sit_in_a_cockpit_and_look_at_a_point() {
    let (_dir, home, film) = studio();
    let mut a = Agent::start(&home, &["--project", film.to_str().unwrap()]);
    a.tool("scene_write", json!({ "scene": "cockpit", "files": { "scene.js": "
        import * as THREE from 'three'
        import { between, take } from 'previz'
        const path = {
          fps: 30, far: 5000,
          ride: [[0, [0, 0, 0]], [30, [40, 300, -2000]]],
          keys: [[0, [0, 0, 0]], [60, [0, 0, 0]]],
          aim: [[0, [2, 1, -8]], [60, [2, 1, -8]]],
          lens: [[0, [0, 40]], [60, [0, 40]]],
          mount: [[0, 1], [30, 1], [31, 0], [60, 0]],
        }
        export default (stage) => {
          const scene = new THREE.Scene(), ship = new THREE.Group(), nose = new THREE.Object3D()
          nose.position.set(2, 1, -8)
          ship.add(nose)
          scene.add(ship)
          let seen
          const draw = take(stage, { scene, path, on: ship, pose: (f, eye, camera) => {
            ship.position.set(...between(path.ride, f))
            ship.rotation.set(0.4 * Math.sin(f), 0.3, 0.5 * Math.cos(f))
            seen = camera
          } })
          return (t, n) => {
            draw(t)
            scene.updateMatrixWorld()
            const at = nose.getWorldPosition(new THREE.Vector3()).project(seen)
            console.log(n, Math.hypot(at.x, at.y) < 0.001 ? 'centred' : 'off')
          }
        }" } }));
    let look = a.tool("scene_look", json!({ "scene": "cockpit", "at": ["0f", "14f", "30f", "45f"] }));
    assert_eq!(look["log"], json!(["0 centred", "14 centred", "30 centred", "45 off"]), "{look}");
    a.leave();
}

#[test]
fn any_program_can_hand_over_its_pictures() {
    let (dir, home, film) = studio();
    let film_name = film.to_str().unwrap();
    let pipe = |args: &[&str], bytes: &[u8]| {
        let mut c = Command::new(BIN).arg("frames").args(["--project", film_name, "--fps", "30"]).args(args).env("TAKEFOUNDRY_HOME", &home).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let _ = c.stdin.take().unwrap().write_all(bytes);
        c.wait_with_output().unwrap()
    };
    let red = [255u8, 0, 0].repeat(64 * 36);
    let out = pipe(&["--name", "plain", "--size", "64x36", "--pixels", "rgb", "--at", "0f"], &red.repeat(15));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&out.stderr)));
    assert_eq!((&v["frames"], v["placed"]["created"].is_array()), (&json!(15), true), "{v}");
    let out = pipe(&["--name", "torn", "--size", "64x36", "--pixels", "rgba"], &red.repeat(3));
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("Check --size and --pixels"));
    assert_eq!(files(&film.join("media/generated")), ["plain.mp4"]);

    // Numbered pictures, in the order of their numbers.
    let folder = film.join("render");
    std::fs::create_dir(&folder).unwrap();
    for n in 1..=12u8 {
        std::fs::write(folder.join(format!("shot{n}.png")), tf_media::os::picture_file(64, 36, &[n * 20, 0, 0, 255].repeat(64 * 36), None).unwrap()).unwrap();
    }
    let v = cli(&home, &["frames_import", r#"{"path":"render","fps":12,"place":{"at":"60f"}}"#, "--project", film_name]);
    assert_eq!(v["state"], "done", "{v}");
    let p = tf_engine::store::Store::open(&film).unwrap().project;
    let mut r = tf_media::Renderer::new(std::sync::Arc::new(tf_media::Library::new(dir.path().join("cache"), film.clone()).unwrap()), 64, 0).unwrap();
    let seq = p.active();
    let mut red_at = |t: f64| r.frame(&p, seq, tf_core::time::from_seconds(2.0 + t), 320, 180, tf_media::render::Options { strict: true }).unwrap().data[(90 * 320 + 160) * 4];
    let (second, tenth) = (red_at(1.5 / 12.0), red_at(9.5 / 12.0));
    assert!(second.abs_diff(40) < 6 && tenth.abs_diff(200) < 6, "{second} {tenth}");
    let _ = ops::signatures();
}
