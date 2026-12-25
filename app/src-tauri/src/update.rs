//! Updates, as in Agent Hub: look quietly, download in the background, then one button "Restart to update". Every download has to
//! carry the signature of the project's own key (tauri.conf.json, "pubkey") or it is thrown away.

use crate::engine::Engine;
use crate::settings;
use serde::Serialize;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

/// First look after the start, then this often.
const FIRST: Duration = Duration::from_secs(20);
const EVERY: Duration = Duration::from_secs(4 * 3600);

#[derive(Clone, Serialize, Default)]
pub struct View {
    /// "", "checking", "available", "downloading", "ready", "installing" or "failed"
    pub stage: &'static str,
    pub version: String,
    pub percent: u8,
}

#[derive(Default)]
pub struct Updates { view: Mutex<View>, found: Mutex<Option<Update>>, file: Mutex<Option<Vec<u8>>>, last: Mutex<Option<Instant>> }

fn set(app: &AppHandle, f: impl FnOnce(&mut View)) {
    let u = app.state::<Updates>();
    let v = { let mut v = u.view.lock().unwrap(); f(&mut v); v.clone() };
    let _ = app.emit("update", v);
}
fn stage(app: &AppHandle) -> &'static str { app.state::<Updates>().view.lock().unwrap().stage }

#[tauri::command]
pub fn update_state(u: tauri::State<Updates>) -> View { u.view.lock().unwrap().clone() }

pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(FIRST);
        loop {
            check(app.clone(), false);
            // short sleeps: after the PC was asleep the next look should not wait hours
            loop {
                std::thread::sleep(Duration::from_secs(300));
                if app.state::<Updates>().last.lock().unwrap().is_none_or(|t| t.elapsed() > EVERY) { break }
            }
        }
    });
}

/// `asked`: the user pressed "Check for updates" and wants an answer in any case.
pub fn check(app: AppHandle, asked: bool) {
    if ["checking", "downloading", "ready", "installing"].contains(&stage(&app)) { return }
    let old = stage(&app);
    if asked { set(&app, |v| v.stage = "checking") }
    tauri::async_runtime::spawn(async move {
        *app.state::<Updates>().last.lock().unwrap() = Some(Instant::now());
        let r = match app.updater_builder().timeout(Duration::from_secs(30)).build() { Ok(u) => u.check().await, Err(e) => Err(e) };
        match r {
            Ok(Some(u)) => {
                settings::log(&format!("Version {} is available", u.version));
                let v = u.version.clone();
                *app.state::<Updates>().found.lock().unwrap() = Some(u);
                set(&app, |s| { s.stage = "available"; s.version = v });
                if app.state::<Engine>().state().settings["auto"].as_bool().unwrap_or(true) { download(app) }
            }
            Ok(None) => { set(&app, |s| s.stage = ""); if asked { let _ = app.emit("toast", "You have the latest version."); } }
            Err(e) => {
                set(&app, |s| s.stage = if asked { "" } else { old });
                settings::log(&format!("Looking for updates failed: {e}"));
                if asked { let _ = app.emit("toast", "Could not look for updates. Check your internet connection."); }
            }
        }
    });
}

fn download(app: AppHandle) {
    let Some(u) = app.state::<Updates>().found.lock().unwrap().clone() else { return };
    set(&app, |v| { v.stage = "downloading"; v.percent = 0 });
    tauri::async_runtime::spawn(async move {
        let (mut have, a) = (0u64, app.clone());
        let r = u.download(move |n, total| {
            have += n as u64;
            let p = total.map_or(0, |t| (have * 100 / t.max(1)).min(100) as u8);
            if a.state::<Updates>().view.lock().unwrap().percent != p { set(&a, |v| v.percent = p) }
        }, || {}).await;      // checks the signature before it returns
        match r {
            Ok(b) => { *app.state::<Updates>().file.lock().unwrap() = Some(b); set(&app, |v| v.stage = "ready"); settings::log("The update is downloaded and its signature is right") }
            Err(e) => { settings::log(&format!("Downloading the update failed: {e}")); set(&app, |v| v.stage = "failed") }
        }
    });
}

/// The one button: does whatever comes next.
pub fn click(app: AppHandle) {
    match stage(&app) {
        "available" | "failed" => download(app),
        "ready" => {
            set(&app, |v| v.stage = "installing");
            std::thread::spawn(move || {
                let u = app.state::<Updates>();
                let (Some(up), Some(file)) = (u.found.lock().unwrap().clone(), u.file.lock().unwrap().clone()) else { return };
                settings::log(&format!("Installing version {}", up.version));
                app.state::<Engine>().quit();            // 7.1 apps go back to the headphones, files are let go
                if let Err(e) = up.install(file) {       // starts the installer, which ends this process and opens the new version
                    settings::log(&format!("Installing the update failed: {e}"));
                    app.restart();                       // the version that is there keeps working
                }
            });
        }
        "" => check(app, true),
        _ => {}
    }
}
