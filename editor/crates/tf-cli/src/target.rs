// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Finds where a command should run: in the open window, or in this process without one.

use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tf_core::CoreError;
use tf_engine::commands::project_dir;
use tf_engine::{Caller, Host, client, dispatch, host, server};

/// How long a window may take between holding a project and answering for it.
const PATIENCE: Duration = Duration::from_secs(5);

pub struct Target {
    /// Without one the open window decides.
    project: Mutex<Option<PathBuf>>,
    /// Our own copy of the project, while no window has it.
    own: Mutex<(Option<Arc<Host>>, Option<Instant>)>,
    /// Our earlier ones. A window has their project now, exports may still be running here.
    before: Mutex<Vec<Arc<Host>>>,
}

/// JSON answer and an optional base64 JPEG, or an error object.
pub type Answer = Result<(Value, Option<String>), Value>;

fn error(e: CoreError) -> Value {
    serde_json::to_value(e).unwrap_or_default()
}

fn remote(b: &host::Beacon, name: &str, args: &Value) -> Answer {
    let mut v = client::call(b, name, args).map_err(error)?;
    if !v["error"].is_null() {
        return Err(v["error"].take());
    }
    Ok((v["result"].take(), v["image"].as_str().map(Into::into)))
}

impl Target {
    pub fn new(project: Option<PathBuf>) -> Self {
        Self { project: Mutex::new(project), own: Mutex::new((None, None)), before: Mutex::default() }
    }

    pub fn call(&self, name: &str, args: &Value) -> Answer {
        let began = Instant::now();
        loop {
            let answer = self.try_call(name, args);
            // Whoever had the project left between our finding them and our command. It did nothing yet.
            let left = matches!(&answer, Err(e) if e["code"] == "not_open" || e["code"] == "no_project" && self.project.lock().unwrap().is_some());
            if !left || began.elapsed() > PATIENCE {
                return answer;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn try_call(&self, name: &str, args: &Value) -> Answer {
        let project = self.project.lock().unwrap().clone();
        if ["project_list", "project_create", "project_open"].contains(&name) {
            return self.switch(project, name, args);
        }
        let Some(project) = project else {
            let mut open = host::all_open();
            // A project held in the background says more than a window without one.
            open.sort_by_key(|b| b.project.is_empty());
            return match open.first() {
                Some(b) => remote(b, name, args),
                // Help, settings and storage need no project.
                None => dispatch(&Host::new(true).map_err(error)?, Caller::Agent, name, args.clone()).map(|r| (r.value, None)).map_err(error),
            };
        };
        let host = {
            let mut own = self.own.lock().unwrap();
            let held = own.0.as_ref().is_some_and(|h| h.current().is_some());
            if !held {
                let dir = project.canonicalize().map_err(|_| error(CoreError::new("not_found", format!("{} does not exist", project.display()))))?;
                let dir = if dir.is_file() { dir.parent().map(Into::into).unwrap_or(dir) } else { dir };
                // A window asked for the project. Give it a moment to appear before taking it back.
                if let Some(h) = own.0.take() {
                    self.before.lock().unwrap().push(h);
                    own.1 = Some(Instant::now());
                }
                let asked = Instant::now();
                let h = loop {
                    if let Some(b) = host::find_open(&dir) {
                        drop(own);
                        return remote(&b, name, args);
                    }
                    if own.1.is_none_or(|t| t.elapsed() > PATIENCE) {
                        let h = Host::new(true).map_err(error)?;
                        match h.open(&dir) {
                            Ok(()) => break h,
                            // A window that has just started holds the project before it can be reached.
                            Err(e) if e.code == "project_in_use" && asked.elapsed() < PATIENCE => {}
                            Err(e) => return Err(error(e)),
                        }
                    }
                    std::thread::sleep(Duration::from_millis(100));
                };
                own.1 = None;
                server::serve(&h, 0, None).map_err(error)?;
                own.0 = Some(h);
            }
            own.0.clone().unwrap()
        };
        let reply = dispatch(&host, Caller::Agent, name, args.clone()).map_err(error)?;
        Ok((reply.value, reply.image.map(|i| server::base64(&i))))
    }

    /// Lists, starts and opens projects: in the window when there is one, otherwise right here.
    fn switch(&self, project: Option<PathBuf>, name: &str, args: &Value) -> Answer {
        let mut own = self.own.lock().unwrap();
        // Who works apart from the window keeps working apart from it.
        let apart = own.0.as_ref().is_some_and(|h| h.current().is_some());
        let window = host::all_open().into_iter().find(|b| !b.headless).filter(|b| !apart && project.as_ref().is_none_or(|p| p.canonicalize().is_ok_and(|p| p == Path::new(&b.project))));
        let answer = if let Some(b) = window {
            remote(&b, name, args)
        } else {
            let h = match own.0.take() {
                Some(h) => h,
                None => {
                    let h = Host::new(true).map_err(error)?;
                    server::serve(&h, 0, None).map_err(error)?;
                    h
                }
            };
            let reply = dispatch(&h, Caller::Agent, name, args.clone());
            // Someone else has it open: they answer from now on.
            let theirs = matches!(&reply, Err(e) if e.code == "project_in_use").then(|| args["project"].as_str().and_then(|p| project_dir(p).ok())).flatten();
            if h.current().is_some() && theirs.is_none() {
                own.0 = Some(h);
            } else {
                self.before.lock().unwrap().push(h);
            }
            drop(own);
            if let Some(dir) = theirs {
                *self.project.lock().unwrap() = Some(dir);
                return self.call("project_summary", &Value::Null);
            }
            reply.map(|r| (r.value, None)).map_err(error)
        };
        if let Ok((v, _)) = &answer
            && let Some(dir) = v["path"].as_str()
        {
            *self.project.lock().unwrap() = Some(dir.into());
        }
        answer
    }

    /// For a single command without a window: exports and films end with this process, so the answer
    /// is how they went and not that they have begun.
    pub fn finished(&self, name: &str, mut answer: Answer) -> Answer {
        let status = match name {
            "export_start" | "render_range" => "export_status",
            "scene_render" | "frames_import" => "scene_status",
            _ => return answer,
        };
        while let Ok((v, _)) = &answer
            && (v["state"] == "queued" || v["state"] == "running")
            && self.own.lock().unwrap().0.as_ref().is_some_and(|h| h.current().is_some())
        {
            answer = self.call(status, &serde_json::json!({ "id": v["id"], "wait": 30 }));
        }
        answer
    }

    /// Leaves the project. Returns when everything that was asked for is made.
    pub fn close(&self) {
        let own = self.own.lock().unwrap().0.take();
        for h in self.before.lock().unwrap().drain(..).chain(own) {
            if let Err(e) = h.close_after_guests() {
                // Nobody may be listening any more.
                let _ = writeln!(std::io::stderr(), "{e}");
            }
        }
    }
}
