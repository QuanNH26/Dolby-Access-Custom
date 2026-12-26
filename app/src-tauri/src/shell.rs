//! Windows, tray icon and the commands the pages call. The app lives in the tray; its windows only exist while they are used, so in
//! the background it costs a few MB.

use crate::engine::{Engine, Msg, Shell, State};
use crate::{settings, update};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, RunEvent, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent, Wry};
use vellotone_core::{com, modes};
use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
use winreg::RegKey;

const MAIN: (f64, f64) = (1040.0, 740.0);
const PANEL: (f64, f64) = (340.0, 400.0);
static PANEL_USE: AtomicU64 = AtomicU64::new(0);

struct Link(AppHandle);

impl Shell for Link {
    fn state(&self, s: &State) {
        let _ = self.0.emit("state", s);
        let app = self.0.clone();
        let s = s.clone();
        let _ = self.0.run_on_main_thread(move || tray_state(&app, &s));
    }
    fn toast(&self, text: &str) { let _ = self.0.emit("toast", text); }
    fn ask(&self) {
        let app = self.0.clone();
        let _ = self.0.run_on_main_thread(move || if !focused(&app) { panel(&app, None, false) });
    }
    fn window_open(&self) -> bool { visible(&self.0) }
}

fn visible(app: &AppHandle) -> bool { app.webview_windows().values().any(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false)) }
fn focused(app: &AppHandle) -> bool { app.get_webview_window("main").is_some_and(|w| w.is_focused().unwrap_or(false)) }

fn light() -> bool {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").and_then(|k| k.get_value::<u32, _>("SystemUsesLightTheme")).ok() == Some(1)
}

fn tray_state(app: &AppHandle, s: &State) {
    let Some(tray) = app.tray_by_id("vellotone") else { return };
    let playing = s.on && s.paused.is_empty() && !s.compare;
    let icon: &[u8] = if playing { include_bytes!("../icons/tray-on.png") } else if light() { include_bytes!("../icons/tray-off-light.png") } else { include_bytes!("../icons/tray-off-dark.png") };
    let _ = tray.set_icon(Image::from_bytes(icon).ok());
    let name = title(&s.profile, &s.tone);
    let _ = tray.set_tooltip(Some(if playing { format!("Vellotone: {name}") } else if s.paused.is_empty() { "Vellotone: off".into() } else { "Vellotone: paused".into() }));
    if let Some(m) = app.try_state::<TrayMenu>() { let _ = m.0.set_checked(s.on); }
}

pub fn title(profile: &str, tone: &str) -> String {
    let name = match profile { "movie" => return "Movie".into(), "game" => "Game", "voice" => "Voice", _ => "Music" };
    if matches!(tone, "Off" | "Original") { name.into() } else { format!("{name}, {tone}") }
}

struct TrayMenu(CheckMenuItem<Wry>);

/// Starts with Windows, straight into the tray.
pub fn autostart(on: bool) {
    let Ok(k) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(r"Software\Microsoft\Windows\CurrentVersion\Run", KEY_SET_VALUE) else { return };
    if on { if let Ok(p) = std::env::current_exe() { let _ = k.set_value("Vellotone", &format!("\"{}\" --hidden", p.display())); } } else { let _ = k.delete_value("Vellotone"); }
}

fn background(app: &AppHandle) -> tauri::window::Color {
    let t = app.state::<Engine>().state().settings["theme"].as_str().unwrap_or("system").to_string();
    let apps_light = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").and_then(|k| k.get_value::<u32, _>("AppsUseLightTheme")).ok() == Some(1);
    if t == "light" || (t == "system" && apps_light) { tauri::window::Color(0xF3, 0xF3, 0xF5, 255) } else { tauri::window::Color(0x16, 0x16, 0x1A, 255) }
}

/// Only in the copy that tests/windows.ps1 builds: lets the test work the pages. The app people get is built without it.
fn testable<'a>(b: WebviewWindowBuilder<'a, Wry, AppHandle>) -> WebviewWindowBuilder<'a, Wry, AppHandle> {
    match option_env!("VELLOTONE_TEST_PORT") { Some(p) if !p.is_empty() => b.additional_browser_args(&format!("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --remote-debugging-port={p}")), _ => b }
}

/// Opens the main window, or brings it to the front.
pub fn open(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    // never build a window inside an event or a command: on Windows that waits for itself
    let app = app.clone();
    std::thread::spawn(move || {
        // all of the window has to fit, also on a small screen with large text
        let fit = app.primary_monitor().ok().flatten().map(|m| (m.work_area().size.width as f64 / m.scale_factor() - 24.0, m.work_area().size.height as f64 / m.scale_factor() - 24.0)).unwrap_or(MAIN);
        let (w, h) = (MAIN.0.min(fit.0), MAIN.1.min(fit.1));
        let r = testable(WebviewWindowBuilder::new(&app, "main", WebviewUrl::App("index.html".into())).title("Vellotone").inner_size(w, h).min_inner_size(w.min(760.0), h.min(600.0))
            .decorations(false).shadow(true).center().visible(false).background_color(background(&app))).build();
        app.state::<Engine>().send(Msg::Refresh);
        match r {
            // the page shows itself once it is drawn (command "drawn"); this is the fallback
            Ok(w) => { std::thread::sleep(Duration::from_millis(2500)); if !w.is_visible().unwrap_or(true) { let _ = w.show(); let _ = w.set_focus(); } }
            Err(e) => settings::log(&format!("Could not open the window: {e}")),
        }
    });
}

/// The small panel at the tray icon. `at` is where the icon is; without it, the corner next to the clock.
fn panel(app: &AppHandle, at: Option<PhysicalPosition<f64>>, focus: bool) {
    let app = app.clone();
    std::thread::spawn(move || show_panel(&app, at, focus));     // see `open`
}

fn show_panel(app: &AppHandle, at: Option<PhysicalPosition<f64>>, focus: bool) {
    let w: WebviewWindow = match app.get_webview_window("panel") {
        Some(w) => w,
        None => {
            let b = testable(WebviewWindowBuilder::new(app, "panel", WebviewUrl::App("panel.html".into())).title("Vellotone").inner_size(PANEL.0, PANEL.1).decorations(false).shadow(true).resizable(false)
                .skip_taskbar(true).always_on_top(true).visible(false).focused(focus).background_color(background(app))).build();
            match b { Ok(w) => w, Err(e) => { settings::log(&format!("Could not open the panel: {e}")); return } }
        }
    };
    let monitor = at.and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten()).or_else(|| app.primary_monitor().ok().flatten());
    if let Some(m) = monitor {
        let (k, area) = (m.scale_factor(), m.work_area());
        let (pw, ph, gap) = (PANEL.0 * k, PANEL.1 * k, 12.0 * k);
        let (l, t) = (area.position.x as f64, area.position.y as f64);
        let (r, b) = (l + area.size.width as f64, t + area.size.height as f64);
        let x = at.map_or(r - pw - gap, |p| p.x - pw / 2.0).clamp(l + gap, (r - pw - gap).max(l + gap));
        let y = at.map_or(b - ph - gap, |p| if p.y < t + area.size.height as f64 / 2.0 { t + gap } else { b - ph - gap });
        let _ = w.set_position(PhysicalPosition::new(x, y));
    }
    let _ = w.show();
    if focus { let _ = w.set_focus(); }
    PANEL_USE.fetch_add(1, Ordering::Relaxed);
    app.state::<Engine>().send(Msg::Refresh);
}

/// Hidden panels open instantly for a while, then their memory is given back.
fn hide_panel(w: &tauri::Window) {
    let _ = w.hide();
    let (app, n) = (w.app_handle().clone(), PANEL_USE.fetch_add(1, Ordering::Relaxed) + 1);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(90));
        if PANEL_USE.load(Ordering::Relaxed) == n { if let Some(p) = app.get_webview_window("panel") { let _ = p.destroy(); } }
    });
}

pub fn quit(app: &AppHandle) {
    app.state::<Engine>().quit();
    app.exit(0);
}

#[tauri::command]
fn state(e: tauri::State<Engine>) -> State { e.state() }

#[derive(serde::Serialize)]
struct Curve { profile: &'static str, tone: &'static str, db: Vec<f32> }

/// Every mode's tone curve at 15 frequencies, relative to 1 kHz.
#[tauri::command]
fn curves() -> Vec<Curve> {
    const F: [f32; 15] = [25., 40., 63., 100., 160., 250., 400., 630., 1000., 1600., 2500., 4000., 6300., 10000., 16000.];
    modes::MODES.iter().map(|m| {
        let c = m.curve();
        let at = |f: f32| {
            let i = c.iter().position(|p| p.0 >= f).unwrap_or(c.len() - 1);
            if i == 0 || c[i].0 == f { return c[i].1 }
            let (a, b) = (c[i - 1], c[i]);
            a.1 + (b.1 - a.1) * (f / a.0).ln() / (b.0 / a.0).ln()
        };
        let mid = at(1000.0);
        Curve { profile: m.profile, tone: m.tone, db: F.iter().map(|f| ((at(*f) - mid) * 10.0).round() / 10.0).collect() }
    }).collect()
}

/// Everything the pages can ask for; see `Msg`.
#[tauri::command]
fn act(app: AppHandle, e: tauri::State<Engine>, what: String, id: Option<String>, on: Option<bool>, tone: Option<String>, value: Option<serde_json::Value>) -> Result<(), String> {
    let id = id.unwrap_or_default();
    let on = on.unwrap_or(false);
    let device = |id: &str| if vellotone_core::render::is_guid(id) { Ok(id.to_string()) } else { Err("unknown device".to_string()) };
    e.send(match what.as_str() {
        "on" => Msg::SetOn(on),
        "mode" => Msg::SetMode { profile: id, tone },
        "compare" => Msg::Compare(on),
        "device" => Msg::Device { guid: device(&id)?, on },
        "not-now" => Msg::NotNow,
        "setup" => Msg::Setup(device(&id)?),
        "surround" => Msg::Surround(on),
        "app" => Msg::App { exe: id, on },
        "setting" => {
            if id == "auto" && on { update::check(app, false) }
            Msg::Setting { name: id, value: value.unwrap_or(serde_json::Value::Bool(on)) }
        }
        "repair" => Msg::Repair,
        "open" => { open(&app); if let Some(p) = app.get_webview_window("panel") { let _ = p.hide(); } return Ok(()) }
        "log" => { let _ = std::process::Command::new("notepad.exe").arg(vellotone_core::paths::data().join("activity.log")).spawn(); return Ok(()) }
        "sound-settings" => { let _ = std::process::Command::new("explorer.exe").arg("ms-settings:sound").spawn(); return Ok(()) }
        "update" => { update::click(app); return Ok(()) }
        _ => return Err(format!("unknown action {what}")),
    });
    Ok(())
}

#[tauri::command]
fn drawn(window: WebviewWindow) {
    if window.label() == "main" { let _ = window.show(); let _ = window.set_focus(); }
}

/// For "Copy technical details": no names of files or people, just what matters for support.
#[tauri::command]
fn details(e: tauri::State<Engine>) -> String {
    let s = e.state();
    let win: String = RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion").and_then(|k| k.get_value("CurrentBuild")).unwrap_or_default();
    com::init();
    let list = com::enumerator().map(|en| vellotone_core::devices::scan(&en)).unwrap_or_default();
    let mut t = format!("Vellotone {}\nWindows build {win}\nSound engine installed: {}\nSound engine configured: {}\nMode: {} (on: {}, paused: {})\n7.1: on {}, ready {}\n", s.version,
        vellotone_core::paths::eapo_installed(), vellotone_core::paths::configured(), title(&s.profile, &s.tone), s.on, !s.paused.is_empty(), s.surround.on, s.surround.ready);
    for d in list { t += &format!("- {} [{:?}] connected {}, default {}, {} channels, attached {}, maker's effects: {}\n", d.name, d.kind, d.connected, d.default, d.channels, d.attached, if d.maker_fx.is_empty() { "none" } else { &d.maker_fx }) }
    t
}

pub fn run() {
    // Vellotone --quit: used by the installer before it replaces files and by the uninstaller
    let quit_only = std::env::args().any(|a| a == "--quit");
    let hidden = std::env::args().any(|a| a == "--hidden");
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if args.iter().any(|a| a == "--quit") { quit(app) } else if !args.iter().any(|a| a == "--hidden") { open(app) }
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![state, curves, act, drawn, details, update::update_state])
        .setup(move |app| {
            if quit_only { std::process::exit(0) }
            let h = app.handle().clone();
            app.manage(update::Updates::default());
            app.manage(Engine::start(Link(h.clone())));

            let toggle = CheckMenuItem::with_id(app, "toggle", "Sound modes", true, false, None::<&str>)?;
            let menu = Menu::with_items(app, &[&MenuItem::with_id(app, "open", "Open Vellotone", true, None::<&str>)?, &toggle, &PredefinedMenuItem::separator(app)?, &MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?])?;
            app.manage(TrayMenu(toggle));
            TrayIconBuilder::with_id("vellotone").icon(Image::from_bytes(include_bytes!("../icons/tray-off-dark.png"))?).tooltip("Vellotone").menu(&menu).show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id().as_ref() {
                    "open" => open(app),
                    "toggle" => { let e = app.state::<Engine>(); let on = e.state().on; e.send(Msg::SetOn(!on)) }
                    "quit" => quit(app),
                    _ => {}
                })
                .on_tray_icon_event(|tray, e| {
                    let app = tray.app_handle();
                    match e {
                        TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, position, .. } => {
                            if !app.state::<Engine>().state().onboarded { return open(app) }
                            // clicking the icon takes the focus from an open panel, which hides it: do not open it right back
                            if LAST_HIDE.lock().unwrap().is_some_and(|t| t.elapsed() < Duration::from_millis(300)) { return }
                            panel(app, Some(position), true)
                        }
                        TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } => open(app),
                        _ => {}
                    }
                })
                .build(app)?;
            if !hidden { open(&h) }
            update::start(h);
            Ok(())
        })
        .on_window_event(|w, e| {
            if w.label() != "panel" { return }
            match e {
                WindowEvent::Focused(false) => { *LAST_HIDE.lock().unwrap() = Some(std::time::Instant::now()); hide_panel(w) }
                WindowEvent::CloseRequested { api, .. } => { api.prevent_close(); hide_panel(w) }
                _ => {}
            }
        })
        .build(tauri::generate_context!())
        .expect("Vellotone could not start");
    app.run(|_, e| if let RunEvent::ExitRequested { code: None, api, .. } = e { api.prevent_exit() });   // closing the window leaves the tray running
}

static LAST_HIDE: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
