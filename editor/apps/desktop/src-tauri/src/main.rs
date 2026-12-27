// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! The desktop window. All work happens in `tf-engine`, this file only connects it to the webview.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use tauri::menu::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tf_core::CoreError;
use tf_engine::{Caller, Host, dispatch, picture, server};

/// The engine, or the reason it could not start. The window opens either way and shows it.
struct Engine(Result<Arc<Host>, CoreError>);

type Answer<T> = Result<T, CoreError>;

/// Waiting for news takes up to 20 seconds, so nothing here may block the window's own thread.
async fn work<T: Send + 'static>(f: impl FnOnce() -> Answer<T> + Send + 'static) -> Answer<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| CoreError::new("internal", e.to_string()))?
}

#[tauri::command]
async fn call(engine: State<'_, Engine>, name: String, args: Value) -> Answer<Value> {
    let host = engine.0.clone()?;
    work(move || dispatch(&host, Caller::User, &name, args).map(|r| r.value)).await
}

/// Pictures, sound and waveforms as raw bytes.
#[tauri::command]
async fn blob(engine: State<'_, Engine>, kind: String, query: HashMap<String, String>) -> Answer<tauri::ipc::Response> {
    let host = engine.0.clone()?;
    work(move || picture::blob(&host, &kind, &query).map(|(_, bytes)| tauri::ipc::Response::new(bytes))).await
}

/// Shows an exported file in the file manager. Only files this project has exported.
#[tauri::command]
async fn reveal(engine: State<'_, Engine>, path: PathBuf) -> Answer<()> {
    let host = engine.0.clone()?;
    work(move || {
        let known = host.session()?.state().jobs.iter().any(|j| j.view()["file"].as_str().is_some_and(|f| Path::new(f) == path));
        if !known || !path.is_file() {
            return Err(CoreError::not_found("File", &path.to_string_lossy()));
        }
        show_in_folder(&path).map_err(|e| CoreError::new("io_error", e.to_string()))
    })
    .await
}

fn show_in_folder(path: &Path) -> std::io::Result<()> {
    use std::process::Command;
    #[cfg(target_os = "macos")]
    let mut c = Command::new("/usr/bin/open");
    #[cfg(target_os = "macos")]
    c.arg("-R").arg(path);
    #[cfg(windows)]
    let mut c = Command::new("explorer.exe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.raw_arg(format!("/select,\"{}\"", path.display()));
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    let mut c = Command::new("xdg-open");
    #[cfg(not(any(target_os = "macos", windows)))]
    c.arg(path.parent().unwrap_or(path));
    c.spawn().map(|_| ())
}

/// Items have no accelerators: the interface handles the keys itself, and they would fire twice.
fn menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let polish = system_language_is_polish();
    let l = |en: &'static str, pl: &'static str| if polish { pl } else { en };
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let line = || PredefinedMenuItem::separator(app);
    let file = Submenu::with_items(
        app,
        l("File", "Plik"),
        true,
        &[
            &item("new", l("New Project…", "Nowy projekt…"))?,
            &item("open", l("Open Project…", "Otwórz projekt…"))?,
            &item("legacy", l("Import from TakeFoundry 1…", "Importuj z TakeFoundry 1…"))?,
            &line()?,
            &item("import", l("Import Media…", "Importuj materiały…"))?,
            &item("save", l("Save", "Zapisz"))?,
            &item("export", l("Export…", "Eksportuj…"))?,
            &line()?,
            &item("close", l("Close Project", "Zamknij projekt"))?,
        ],
    )?;
    let edit = Submenu::with_items(app, l("Edit", "Edycja"), true, &[
        &item("undo", l("Undo", "Cofnij"))?,
        &item("redo", l("Redo", "Ponów"))?,
        &line()?,
        &PredefinedMenuItem::cut(app, Some(l("Cut", "Wytnij")))?,
        &PredefinedMenuItem::copy(app, Some(l("Copy", "Kopiuj")))?,
        &PredefinedMenuItem::paste(app, Some(l("Paste", "Wklej")))?,
    ])?;
    let window = Submenu::with_items(app, l("Window", "Okno"), true, &[
        &PredefinedMenuItem::minimize(app, None)?,
        &PredefinedMenuItem::fullscreen(app, None)?,
    ])?;
    let help = Submenu::with_items(app, l("Help", "Pomoc"), true, &[&item("shortcuts", l("Keyboard Shortcuts", "Skróty klawiszowe"))?, &item("agents", l("Agents", "Agenci"))?])?;
    #[cfg(target_os = "macos")]
    {
        let about = AboutMetadata { copyright: Some("Copyright 2026 kamail12 and Take Foundry contributors".into()), ..Default::default() };
        let own = Submenu::with_items(app, "TakeFoundry", true, &[
            &PredefinedMenuItem::about(app, None, Some(about))?,
            &line()?,
            &item("settings", l("Settings…", "Ustawienia…"))?,
            &line()?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &line()?,
            &PredefinedMenuItem::quit(app, None)?,
        ])?;
        Menu::with_items(app, &[&own, &file, &edit, &window, &help])
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = AboutMetadata::default();
        file.append(&item("settings", l("Settings…", "Ustawienia…"))?)?;
        Menu::with_items(app, &[&file, &edit, &window, &help])
    }
}

fn system_language_is_polish() -> bool {
    #[cfg(target_os = "macos")]
    if let Ok(o) = std::process::Command::new("/usr/bin/defaults").args(["read", "-g", "AppleLanguages"]).output() {
        return String::from_utf8_lossy(&o.stdout).lines().nth(1).is_some_and(|l| l.trim().trim_matches('"').starts_with("pl"));
    }
    ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty())).is_some_and(|v| v.starts_with("pl"))
}

/// A copy of this program outside the application. macOS counts a process from inside as a part of the
/// window and gives its web view the lowest priority as soon as another program is in front.
#[cfg(target_os = "macos")]
fn outside() -> Option<PathBuf> {
    let own = std::env::current_exe().ok()?;
    let facts = own.metadata().ok()?;
    let stamp = facts.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis();
    let dir = tf_engine::storage::cache().ok()?.join("program");
    let copy = dir.join(format!("takefoundry-scenes-{stamp:x}"));
    if copy.metadata().is_ok_and(|m| m.len() == facts.len()) {
        return Some(copy);
    }
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).ok()?;
    let part = dir.join(format!("{}.part", std::process::id()));
    std::fs::copy(&own, &part).ok()?;
    std::fs::rename(&part, &copy).ok()?;
    Some(copy)
}

/// Opens the window, or acts as the command line when called with a command such as `mcp`.
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let project = args.iter().position(|a| a == "--window").and_then(|i| args.get(i + 1)).map(PathBuf::from);
    if project.is_none() && args.first().is_some_and(|a| !a.starts_with("-psn")) {
        return tf_cli::main();
    }
    // Agents work here while the person looks at another program. macOS slows down a program nobody
    // sees, and films would take ten times as long.
    #[cfg(target_os = "macos")]
    let _awake = {
        use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};
        NSProcessInfo::processInfo().beginActivityWithOptions_reason(NSActivityOptions::UserInitiatedAllowingIdleSystemSleep, &NSString::from_str("Working for agents"))
    };
    #[cfg(target_os = "macos")]
    if let Some(p) = outside() {
        tf_engine::scenes::drawn_by(p);
    }
    let engine = Host::new(false).and_then(|h| {
        // Lets the command line and assistants of the same user reach the open project.
        server::serve(&h, 0, None)?;
        if let Some(p) = project {
            h.open(&p)?;
        }
        Ok(h)
    });
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Engine(engine))
        .menu(menu)
        .on_menu_event(|app, e| {
            let _ = app.emit("menu", e.id().as_ref());
        })
        .invoke_handler(tauri::generate_handler![call, blob, reveal])
        .on_window_event(|window, event| {
            let WindowEvent::CloseRequested { api, .. } = event else { return };
            let engine = window.state::<Engine>();
            let exporting = engine.0.as_ref().ok().and_then(|h| h.current()).is_some_and(|s| s.state().jobs.iter().any(|j| matches!(j.view()["state"].as_str(), Some("queued" | "running"))));
            if !exporting {
                return;
            }
            api.prevent_close();
            let pl = system_language_is_polish();
            let (ask, quit, stay) = if pl { ("Eksport jeszcze trwa. Zamknięcie go przerwie.", "Zamknij", "Zostań") } else { ("An export is still running. Closing stops it.", "Close", "Stay") };
            let app = window.app_handle().clone();
            app.clone().dialog().message(ask).kind(MessageDialogKind::Warning).buttons(MessageDialogButtons::OkCancelCustom(quit.into(), stay.into())).show(move |yes| {
                if yes {
                    app.exit(0);
                }
            });
        })
        .build(tauri::generate_context!());
    let app = match app {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{}", json!({ "error": { "code": "window_failed", "message": e.to_string() } }));
            return ExitCode::FAILURE;
        }
    };
    app.run(|app, event| {
        if let RunEvent::Exit = event
            && let Ok(h) = &app.state::<Engine>().0
        {
            let _ = h.leave();
        }
    });
    ExitCode::SUCCESS
}
