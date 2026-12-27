// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! `takefoundry`: the editor without its window. A library, so the desktop program can offer the same commands.

mod mcp;
mod target;

use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use target::Target;
use tf_core::{CoreError, Rate, Result};
use tf_media::made::{Film, Layout, Order};
use tf_media::os::{Codec, Quality, Spec};
use tf_engine::{Caller, Host, commands, dispatch, server};

const HELP: &str = "TakeFoundry, a frame-exact video editor

Projects
  takefoundry storage [FOLDER] [--move]                 show or choose the one folder for everything,
                                                        --move takes the projects along
  takefoundry new NAME|FOLDER [--title T] [--size 1920x1080] [--fps 30]
  takefoundry add FOLDER FILE...                        import media
  takefoundry allow FOLDER MEDIA_FOLDER                 let agents import from a folder
  takefoundry import-legacy OLD_PROJECT FOLDER          from first-generation TakeFoundry
  takefoundry export FOLDER [--out FILE] [--start 0f] [--end 240f] [--resolution 2160] [--shape 9:16]
                     [--fps 60] [--codec h264|hevc|hevc10|hevcAlpha|proRes422|proRes4444]
                     [--quality draft|standard|high] [--bitrate MBIT] [--max-mb MB] [--for mail|x|...]
                     [--file FILM] [--overwrite]

Agents
  takefoundry mcp [--project FOLDER]                    MCP server on standard input and output.
                                                        Without --project it joins the open window.
  takefoundry COMMAND [JSON] [--project FOLDER] [--image FILE]
                                                        any tool by name, e.g. timeline_range '{\"start\":\"0f\",\"end\":\"300f\"}'
  takefoundry tools                                     list the tools

Films from code
  PROGRAM | takefoundry frames --project FOLDER --name NAME --size 1920x1080 --fps 30
                     [--pixels rgba|bgra|rgb] [--bottom-up] [--transparent] [--at 120f]
                                                        a film from raw pictures of any program
  takefoundry scene_help                                scenes with Three.js, canvas, HTML and CSS

Browser
  takefoundry serve FOLDER [--port N] [--ui DIST]       serve the interface on this computer only

  takefoundry schema                                    JSON Schema of the project and operations
";

struct Args {
    plain: Vec<String>,
    named: HashMap<String, String>,
}

impl Args {
    fn read(list: impl Iterator<Item = String>) -> Result<Self> {
        let (mut plain, mut named) = (vec![], HashMap::new());
        let mut list = list.peekable();
        while let Some(a) = list.next() {
            match a.strip_prefix("--") {
                Some(name @ ("overwrite" | "help" | "version" | "move" | "transparent" | "bottom-up")) => {
                    named.insert(name.to_string(), String::new());
                }
                Some(name) => {
                    let value = list.next().ok_or_else(|| CoreError::invalid(format!("--{name} needs a value")))?;
                    named.insert(name.to_string(), value);
                }
                None => plain.push(a),
            }
        }
        Ok(Self { plain, named })
    }
    fn at(&self, i: usize, what: &str) -> Result<&str> {
        self.plain.get(i).map(String::as_str).ok_or_else(|| CoreError::invalid(format!("{what} is missing. See takefoundry --help")))
    }
    fn get(&self, name: &str) -> Option<&str> {
        self.named.get(name).map(String::as_str)
    }
}

fn absolute(p: &str) -> PathBuf {
    std::path::absolute(p).unwrap_or_else(|_| p.into())
}

/// The folder of a project. A bare name also works for one that lies in the folder for projects.
fn project(p: &str) -> PathBuf {
    let here = absolute(p);
    if !here.exists() && !p.contains(['/', '\\'])
        && let Ok(all) = tf_engine::storage::projects()
        && all.join(p).is_dir()
    {
        return all.join(p);
    }
    here
}

fn print(v: &Value) {
    println!("{}", serde_json::to_string_pretty(v).unwrap_or_default());
}

fn frame_rate(text: &str) -> Result<Rate> {
    let bad = || CoreError::invalid(format!("Cannot read the frame rate {text}. Use 24, 29.97 or 30000/1001"));
    if let Some((n, d)) = text.split_once('/') {
        return Ok(Rate::new(n.parse().map_err(|_| bad())?, d.parse().map_err(|_| bad())?));
    }
    commands::rate_from(text.parse().map_err(|_| bad())?)
}

/// Opens a project on behalf of the person at the keyboard.
fn opened(dir: &str) -> Result<Arc<Host>> {
    let h = Host::new(true)?;
    h.open(&project(dir))?;
    Ok(h)
}

fn export(a: &Args) -> Result<()> {
    let h = opened(a.at(1, "The project folder")?)?;
    let mut args = json!({});
    for k in ["start", "end", "quality", "codec", "shape", "name", "for", "file"] {
        if let Some(v) = a.get(k) {
            args[k] = json!(v);
        }
    }
    for (flag, k) in [("resolution", "resolution"), ("fps", "fps"), ("bitrate", "bitrate"), ("max-mb", "maxMb")] {
        if let Some(v) = a.get(flag) {
            let n: f64 = v.parse().map_err(|_| CoreError::invalid(format!("--{flag} takes a number")))?;
            args[k] = if n.fract() == 0.0 { json!(n as u64) } else { json!(n) };
        }
    }
    if let Some(v) = a.get("out") {
        args["path"] = json!(absolute(v));
    }
    args["overwrite"] = json!(a.get("overwrite").is_some());
    let id = dispatch(&h, Caller::User, "export_start", args)?.value["id"].clone();
    loop {
        std::thread::sleep(std::time::Duration::from_millis(200));
        let v = dispatch(&h, Caller::User, "export_status", json!({ "id": id }))?.value;
        match v["state"].as_str() {
            Some("queued" | "running") => eprint!("\r{} / {} frames", v["progress"]["frames"], v["progress"]["of"]),
            Some("done") => {
                eprintln!();
                print(&v["report"]);
                return h.close();
            }
            _ => {
                eprintln!();
                return Err(CoreError::new("export_failed", v["error"]["message"].as_str().unwrap_or("The export stopped").to_string()));
            }
        }
    }
}

/// Makes a film from raw pictures on standard input. They go to the encoder as they come.
fn frames(a: &Args) -> Result<()> {
    let t = Target::new(a.get("project").map(project));
    let ask = |name: &str, args: Value| t.call(name, &args).map(|r| r.0).map_err(|e| CoreError::new("failed", e["message"].as_str().unwrap_or("The project does not answer").to_string()));
    let about = ask("project_summary", json!({}))?;
    let pair = |s: &str| s.split_once('x').and_then(|(w, h)| Some((w.parse::<usize>().ok()?, h.parse::<usize>().ok()?)));
    let (width, height) = pair(a.get("size").or(about["sequence"]["size"].as_str()).unwrap_or_default()).ok_or_else(|| CoreError::invalid("--size looks like 1920x1080"))?;
    let rate = frame_rate(a.get("fps").or(about["sequence"]["fps"].as_str()).unwrap_or("30"))?;
    let order = match a.get("pixels").unwrap_or("rgba") {
        "rgba" => Order::Rgba,
        "bgra" => Order::Bgra,
        "rgb" => Order::Rgb,
        other => return Err(CoreError::invalid(format!("--pixels takes rgba, bgra or rgb, not {other}"))),
    };
    let transparent = a.get("transparent").is_some();
    if transparent && order == Order::Rgb {
        return Err(CoreError::invalid("--transparent needs rgba or bgra"));
    }
    let layout = Layout { order, upside_down: a.get("bottom-up").is_some(), straight: true };
    let codec = if transparent { Codec::HevcAlpha } else { Codec::Hevc };
    let folder = PathBuf::from(about["folder"].as_str().unwrap_or_default());
    let out = tf_engine::jobs::free_name(&folder.join(tf_engine::scenes::FILMS), a.get("name").unwrap_or("film").trim_matches(['.', '/', '\\']), codec.extension(), &[]);
    let mut film = Film::create(&out, Spec { codec, width, height, rate, quality: Quality::High, bitrate: None, sound: false, careful: false })?;
    let mut picture = vec![0; film.size(layout)];
    let mut input = std::io::stdin().lock();
    loop {
        let mut have = 0;
        while have < picture.len() {
            match std::io::Read::read(&mut input, &mut picture[have..]) {
                Ok(0) => break,
                Ok(n) => have += n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return Err(CoreError::new("io_error", format!("The pictures stopped: {e}"))),
            }
        }
        if have == 0 {
            break;
        }
        if have < picture.len() {
            return Err(CoreError::invalid(format!("Picture {} has {have} bytes instead of {}. Check --size and --pixels", film.frames(), picture.len())));
        }
        film.frame(&picture, layout)?;
        if film.frames() % 30 == 0 {
            eprint!("\r{} frames", film.frames());
        }
    }
    let count = film.frames();
    film.finish()?;
    eprintln!("\r{count} frames");
    let added = ask("media_import", json!({ "paths": [out] }))?;
    let mut v = json!({ "assetId": added["assets"][0], "file": out, "frames": count, "revision": added["revision"] });
    if let Some(at) = a.get("at") {
        let placed = ask("edit_batch", json!({ "expectedRevision": added["revision"], "label": "Add film", "ops": [{ "type": "clip.insert", "assetId": added["assets"][0], "start": at }] }))?;
        v["placed"] = placed;
    }
    print(&v);
    t.close();
    Ok(())
}

fn run() -> Result<()> {
    if std::env::args().nth(1).as_deref() == Some(tf_engine::scenes::WORKER) {
        tf_scene::work();
    }
    let a = Args::read(std::env::args().skip(1))?;
    if a.get("version").is_some() {
        println!("takefoundry {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let Some(name) = a.plain.first().filter(|n| *n != "help" && a.get("help").is_none()) else {
        print!("{HELP}");
        return Ok(());
    };
    let user = |h: &Arc<Host>, name: &str, args: Value| dispatch(h, Caller::User, name, args).map(|r| print(&r.value));
    match name.as_str() {
        "new" => {
            let size = a.get("size").unwrap_or("1920x1080");
            let (w, ht) = size.split_once('x').and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))).ok_or_else(|| CoreError::invalid("--size looks like 1920x1080"))?;
            let name = a.at(1, "The project name or folder")?;
            // A bare name goes to the folder for projects, anything with a slash is a place.
            let dir = if name.contains(['/', '\\']) { Some(absolute(name)) } else { None };
            let title = a.get("title").map_or_else(|| Path::new(name).file_name().unwrap_or_default().to_string_lossy().into_owned(), Into::into);
            let h = Host::new(true)?;
            user(&h, "host_create", json!({ "path": dir, "title": title, "width": w, "height": ht, "rate": frame_rate(a.get("fps").unwrap_or("30"))? }))?;
            h.close()
        }
        "add" => {
            let h = opened(a.at(1, "The project folder")?)?;
            let files: Vec<PathBuf> = a.plain[2..].iter().map(|f| absolute(f)).collect();
            user(&h, "media_import", json!({ "paths": files }))?;
            h.close()
        }
        "allow" => {
            let h = opened(a.at(1, "The project folder")?)?;
            user(&h, "access_set", json!({ "allow": absolute(a.at(2, "The media folder")?) }))?;
            h.close()
        }
        "import-legacy" => {
            let h = Host::new(true)?;
            user(&h, "legacy_import", json!({ "source": absolute(a.at(1, "The old project")?), "path": absolute(a.at(2, "The new project folder")?) }))?;
            h.close()
        }
        "storage" => {
            let h = Host::new(true)?;
            match a.plain.get(1) {
                None => print(&tf_engine::storage::usage()),
                Some(dir) => user(&h, "storage_set", json!({ "path": absolute(dir), "bring": a.get("move").is_some() }))?,
            }
            Ok(())
        }
        "export" => export(&a),
        "frames" => frames(&a),
        "serve" => {
            let h = Host::new(false)?;
            if a.plain.len() > 1 {
                h.open(&project(&a.plain[1]))?;
            }
            let port = a.get("port").map_or(Ok(0), str::parse).map_err(|_| CoreError::invalid("--port takes a number"))?;
            let s = server::serve(&h, port, a.get("ui").map(Into::into))?;
            println!("http://127.0.0.1:{}/#token={}", s.port, s.user_token);
            loop {
                std::thread::park();
            }
        }
        "mcp" => mcp::relay(a.get("project")).map_err(|e| CoreError::new("io_error", format!("The server does not start: {e}"))),
        "mcp-work" => {
            mcp::run(Target::new(a.get("project").map(project)));
            Ok(())
        }
        "tools" => {
            for c in commands::all().iter().filter(|c| c.tool) {
                println!("{:<20} {}", c.name, c.about);
            }
            Ok(())
        }
        "schema" => {
            let mut g = schemars::generate::SchemaSettings::draft2020_12().for_serialize().into_generator();
            g.subschema_for::<tf_core::Project>();
            g.subschema_for::<tf_core::diff::Diff>();
            g.subschema_for::<tf_engine::session::Selection>();
            // Operations are described as input, where fields with defaults may be left out.
            let ops = schemars::schema_for!(tf_core::ops::Op).to_value();
            let mut defs = g.take_definitions(true);
            for (name, def) in ops["$defs"].as_object().into_iter().flatten() {
                if !defs.contains_key(name) || ["Ripple", "Placing", "Time"].contains(&name.as_str()) {
                    defs.insert(name.clone(), def.clone());
                }
            }
            defs.insert("Op".into(), json!({ "description": ops["description"], "oneOf": ops["oneOf"] }));
            print(&json!({ "$defs": defs }));
            Ok(())
        }
        tool => {
            commands::find(tool)?;
            let args = a.plain.get(1).map_or(Ok(json!({})), |t| serde_json::from_str(t)).map_err(|e| CoreError::invalid(format!("The arguments are not JSON: {e}")))?;
            let t = Target::new(a.get("project").map(project));
            let answer = t.finished(tool, t.call(tool, &args));
            t.close();
            match answer {
                Ok((v, image)) => {
                    match v["guide"].as_str() {
                        Some(text) => println!("{text}"),
                        None => print(&v),
                    }
                    if let (Some(data), Some(file)) = (image, a.get("image")) {
                        std::fs::write(file, server::unbase64(&data)).map_err(|e| CoreError::new("io_error", e.to_string()))?;
                    }
                    Ok(())
                }
                Err(e) => {
                    print(&json!({ "error": e }));
                    std::process::exit(1);
                }
            }
        }
    }
}

pub fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{}", json!({ "error": e }));
            ExitCode::FAILURE
        }
    }
}
