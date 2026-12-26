//! Keeps sound the way the user set it: one worker thread owns the settings, follows the playback devices, writes the sound engine's
//! configuration, runs 7.1 playback and tells the windows what to show. Everything else only sends it messages.

use crate::settings::{self, DeviceChoice, Settings};
use serde::Serialize;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use vellotone_core::bridge::Bridge;
use vellotone_core::devices::{self, Device, Kind};
use vellotone_core::elevate::{self, Failure};
use vellotone_core::render::{self, Surround, Target};
use vellotone_core::{com, modes, notify, paths, route};
use windows::Win32::Media::Audio::IMMDeviceEnumerator;

pub enum Msg {
    /// A device came, went or became the default one.
    Devices,
    /// A window opened: look again now.
    Refresh,
    SetOn(bool),
    SetMode { profile: String, tone: Option<String> },
    Compare(bool),
    /// Sound modes for one device, on or off.
    Device { guid: String, on: bool },
    /// "Not now" on the question about new headphones.
    NotNow,
    Setup(String),
    Surround(bool),
    App { exe: String, on: bool },
    Setting { name: String, value: serde_json::Value },
    Repair,
    /// A job with administrator rights ended.
    JobDone { job: Job, result: Result<Vec<String>, Failure> },
    JobStep { text: String, percent: u8 },
    Quit(Sender<()>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Job { Setup(String), Attach(String), Detach(String), Surround, Repair }

#[derive(Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct DeviceView { guid: String, name: String, kind: String, connected: bool, default: bool, on: bool, profile: String, tone: String, maker_fx: String }

#[derive(Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Busy { text: String, percent: u8, guid: String }

#[derive(Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SurroundView { pub on: bool, pub ready: bool, apps: Vec<route::App>, note: String }

/// Everything the windows show.
#[derive(Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub version: String,
    pub onboarded: bool,
    /// Sound modes shape the current device right now.
    pub on: bool,
    pub compare: bool,
    pub paused: String,
    pub device: Option<DeviceView>,
    pub profile: String,
    pub tone: String,
    pub devices: Vec<DeviceView>,
    pub ask: Option<DeviceView>,
    pub busy: Option<Busy>,
    pub surround: SurroundView,
    pub settings: serde_json::Value,
}

/// What the worker needs from the app shell.
pub trait Shell: Send + 'static {
    fn state(&self, s: &State);
    fn toast(&self, text: &str);
    /// New headphones: show the question even when no window is open.
    fn ask(&self);
    fn window_open(&self) -> bool;
}

#[derive(Clone)]
pub struct Engine { tx: Sender<Msg>, state: Arc<Mutex<State>> }

impl Engine {
    pub fn start(shell: impl Shell) -> Self {
        let (tx, rx) = channel();
        let state = Arc::new(Mutex::new(State::default()));
        let (t, s) = (tx.clone(), state.clone());
        std::thread::Builder::new().name("engine".into()).spawn(move || {
            com::init();
            let Ok(en) = com::enumerator() else { return };
            let wake = t.clone();
            let _watch = notify::watch(move || { let _ = wake.send(Msg::Devices); });
            let mut w = Worker {
                set: Settings::load(), en, tx: t, shell: Box::new(shell), shared: s, devices: vec![], compare: false, spatial: false, busy: None, asked: HashSet::new(), ask: None,
                healed: HashSet::new(), bridge: None, apps: vec![], written: String::new(), before_ask: None,
            };
            w.begin();
            w.run(rx);
        }).expect("engine thread");
        Self { tx, state }
    }
    pub fn send(&self, m: Msg) { let _ = self.tx.send(m); }
    pub fn state(&self) -> State { self.state.lock().unwrap().clone() }
    /// Apps that play in 7.1 go back to the headphones first, or they would fall silent.
    pub fn quit(&self) {
        let (a, b) = channel();
        self.send(Msg::Quit(a));
        let _ = b.recv_timeout(Duration::from_secs(4));
    }
}

struct Worker {
    set: Settings,
    en: IMMDeviceEnumerator,
    tx: Sender<Msg>,
    shell: Box<dyn Shell>,
    shared: Arc<Mutex<State>>,
    devices: Vec<Device>,
    compare: bool,
    spatial: bool,
    busy: Option<Busy>,
    /// New devices already asked about since the app started.
    asked: HashSet<String>,
    ask: Option<String>,
    /// Devices reattached since the app started: tried once each, so a refusing driver does not cause a loop.
    healed: HashSet<String>,
    bridge: Option<Bridge>,
    apps: Vec<route::App>,
    written: String,
    /// When the unknown default device was first seen.
    before_ask: Option<Instant>,
}

/// The helper next to the app, not the copy in Program Files: it can bring a newer version along.
/// The virtual sound card is there and set up, with the plug-in that hands its sound to the app.
fn surround_ready(devices: &[Device]) -> bool { devices::cable(devices).is_some_and(|c| c.attached && c.channels == 8) && paths::vst().join(render::LINK).exists() }

fn helper() -> PathBuf { std::env::current_exe().map(|p| p.with_file_name("vellotone-helper.exe")).unwrap_or_else(|_| paths::helper_exe()) }

impl Worker {
    fn begin(&mut self) {
        let v = env!("CARGO_PKG_VERSION");
        settings::log(&format!("Vellotone {v} started"));
        if self.set.last_version != v {
            if !self.set.last_version.is_empty() { self.shell.toast(&format!("Updated to {v}. Your settings are unchanged.")) }
            self.set.last_version = v.into();
            self.set.save();
        }
        self.look();
        // known devices are not news
        for d in &self.devices { if d.connected && !d.default { self.asked.insert(d.guid.clone()); } }
        self.follow();
        self.apply();
        self.publish();
    }

    fn run(&mut self, rx: Receiver<Msg>) {
        loop {
            // Windows does not tell when Spatial sound is switched; apps for 7.1 come and go
            let pause = if self.shell.window_open() || self.set.surround { 2 } else { 5 };
            let first = match rx.recv_timeout(Duration::from_secs(pause)) {
                Ok(m) => m,
                Err(RecvTimeoutError::Timeout) => { self.tick(); continue }
                Err(_) => return,
            };
            if matches!(first, Msg::Devices) {
                // connecting headphones sends a burst of messages: wait for the last one
                let mut rest = vec![];
                loop {
                    match rx.recv_timeout(Duration::from_millis(400)) { Ok(Msg::Devices) => continue, Ok(m) => { rest.push(m); break } Err(_) => break }
                }
                self.look();
                self.follow();
                self.apply();
                self.publish();
                for m in rest { if self.handle(m) { return } }
            } else if self.handle(first) { return }
        }
    }

    fn look(&mut self) {
        self.devices = devices::scan(&self.en);
        self.spatial = self.current().is_some_and(|d| d.attached && d.connected) && self.default_guid().is_some_and(|g| devices::spatial_on(&self.en, &g));
    }

    fn tick(&mut self) {
        let before = self.spatial;
        self.look();
        if before != self.spatial { settings::log(if self.spatial { "Windows Spatial sound is on for this device: sound modes pause" } else { "Windows Spatial sound is off again: sound modes are back" }) }
        self.follow();
        self.apply();
        self.publish();
    }

    fn current(&self) -> Option<&Device> { self.devices.iter().find(|d| d.default && d.kind != Kind::Cable) }
    fn default_guid(&self) -> Option<String> { self.current().map(|d| d.guid.clone()) }
    fn choice(&self, guid: &str) -> DeviceChoice {
        self.set.devices.get(guid).cloned().unwrap_or_else(|| {
            let (profile, tone) = settings::earlier_mode().unwrap_or(("music".into(), "Warm".into()));
            DeviceChoice { name: self.devices.iter().find(|d| d.guid == guid).map(|d| d.name.clone()).unwrap_or_default(), on: false, profile, tone }
        })
    }
    fn change(&mut self, guid: &str, f: impl FnOnce(&mut DeviceChoice)) {
        let mut c = self.choice(guid);
        f(&mut c);
        self.set.devices.insert(guid.into(), c);
        self.set.save();
    }

    /// Reacts to the default device: takes settings over for re-paired headphones, asks about new ones, repairs lost ones.
    fn follow(&mut self) {
        let present: Vec<String> = self.devices.iter().map(|d| d.guid.clone()).collect();
        for d in self.devices.clone() {
            if self.set.adopt(&d.guid, &d.name, &present) { settings::log(&format!("{} was paired again, its settings are kept", d.name)); self.set.save() }
        }
        if let Some(g) = &self.ask { if !self.devices.iter().any(|d| &d.guid == g && d.connected) { self.ask = None } }
        if !self.set.onboarded || self.busy.is_some() { return }
        let Some(d) = self.current().cloned() else { return };
        match self.set.devices.get(&d.guid) {
            Some(c) if c.on && !d.attached && self.healed.insert(d.guid.clone()) => {
                settings::log(&format!("{} lost its connection to the sound engine (driver or Windows update), putting it back", d.name));
                self.start(Job::Attach(d.guid), false);
            }
            None if d.kind == Kind::Headphones && self.set.ask_new && !self.asked.contains(&d.guid) => {
                // headphones often show up a moment before they really play
                match self.before_ask { None => { self.before_ask = Some(Instant::now()); return } Some(t) if t.elapsed() < Duration::from_millis(1500) => return, _ => {} }
                self.asked.insert(d.guid.clone());
                self.ask = Some(d.guid.clone());
                settings::log(&format!("New headphones: {}", d.name));
                self.publish();
                self.shell.ask();
            }
            _ => {}
        }
        self.before_ask = None;
    }

    /// Writes the configuration and keeps 7.1 playback in step.
    fn apply(&mut self) {
        if !paths::configured() { return }
        let cable = devices::cable(&self.devices).cloned();
        let ready = surround_ready(&self.devices);
        let paused = if self.spatial { self.default_guid() } else { None };
        let targets: Vec<(String, DeviceChoice)> = if self.set.on && !self.compare {
            self.set.devices.iter().filter(|(g, d)| d.on && Some(*g) != paused.as_ref()).map(|(g, d)| (g.clone(), d.clone())).collect()
        } else { vec![] };
        let list: Vec<Target> = targets.iter().map(|(guid, d)| Target { guid, profile: &d.profile, tone: &d.tone }).collect();
        let (h44, h48, gain_db) = paths::hrir();
        let s = cable.as_ref().filter(|_| ready && self.set.surround).map(|c| Surround { cable: &c.guid, hrir44: &h44, hrir48: &h48, gain_db });
        let text = render::config(&list, s.as_ref(), cable.as_ref().filter(|_| ready).map(|c| c.guid.as_str()), &paths::vst().display().to_string());
        if text != self.written {
            let f = paths::config_file();
            // renamed into place: the sound engine never reads half a file
            let t = f.with_extension("tmp");
            match std::fs::write(&t, &text).and_then(|_| std::fs::rename(&t, &f)).or_else(|_| std::fs::write(&f, &text)) {
                Ok(()) => self.written = text,
                Err(e) => settings::log(&format!("Could not write the sound mode: {e}")),
            }
        }
        // stays on while 7.1 is off: an app still sent to the cable then plays in plain stereo instead of nothing
        match (&cable, ready) {
            (Some(c), true) => if self.bridge.is_none() { self.bridge = Some(Bridge::start(c.guid.clone(), settings::log)) },
            _ => self.bridge = None,
        }
        if let (Some(c), true) = (&cable, ready && (self.set.surround || self.shell.window_open())) {
            let guids: Vec<String> = self.devices.iter().filter(|d| d.connected).map(|d| d.guid.clone()).collect();
            self.apps = route::apps(&guids, &c.guid);
            for a in &mut self.apps {
                let want = self.set.surround && self.set.surround_apps.iter().any(|e| e.eq_ignore_ascii_case(&a.exe));
                if want != a.surround && (want || self.set.surround_apps.iter().any(|e| e.eq_ignore_ascii_case(&a.exe))) && route::send(a, want.then_some(&c.guid)) { a.surround = want }
            }
        } else { self.apps.clear() }
    }

    fn view(&self, d: &Device) -> DeviceView {
        let c = self.choice(&d.guid);
        DeviceView { guid: d.guid.clone(), name: d.name.clone(), kind: format!("{:?}", d.kind).to_lowercase(), connected: d.connected, default: d.default, on: c.on, profile: c.profile, tone: c.tone,
            maker_fx: d.maker_fx.clone() }
    }

    fn publish(&mut self) {
        let cur = self.current().map(|d| self.view(d));
        let mut devices: Vec<DeviceView> = self.devices.iter().filter(|d| d.kind != Kind::Cable && (d.connected || self.set.devices.contains_key(&d.guid))).map(|d| self.view(d)).collect();
        // headphones Vellotone knows but Windows has not seen in this session
        for (g, c) in &self.set.devices {
            if c.on && !devices.iter().any(|d| &d.guid == g) {
                devices.push(DeviceView { guid: g.clone(), name: c.name.clone(), kind: "headphones".into(), on: true, profile: c.profile.clone(), tone: c.tone.clone(), ..Default::default() });
            }
        }
        let cable = devices::cable(&self.devices);
        let st = State {
            version: env!("CARGO_PKG_VERSION").into(),
            onboarded: self.set.onboarded,
            on: self.set.on && cur.as_ref().is_some_and(|d| d.on),
            compare: self.compare,
            paused: if self.spatial { "Windows Spatial sound is on for these headphones, so sound modes are paused.".into() } else { String::new() },
            profile: cur.as_ref().map(|d| d.profile.clone()).unwrap_or_else(|| "music".into()),
            tone: cur.as_ref().map(|d| d.tone.clone()).unwrap_or_else(|| "Warm".into()),
            ask: self.ask.as_ref().and_then(|g| self.devices.iter().find(|d| &d.guid == g)).map(|d| self.view(d)),
            device: cur,
            devices,
            busy: self.busy.clone(),
            surround: SurroundView {
                on: self.set.surround, ready: surround_ready(&self.devices), apps: self.apps.clone(),
                note: self.bridge.as_ref().map(|b| b.status()).filter(|s| s.contains("default device")).map(|s| s.trim_start_matches("7.1 playback: ").to_string()).unwrap_or_default(),
            },
            settings: serde_json::json!({ "start": self.set.start_with_windows, "ask": self.set.ask_new, "auto": self.set.auto_download, "theme": self.set.theme }),
        };
        let mut s = self.shared.lock().unwrap();
        if *s != st { *s = st.clone(); drop(s); self.shell.state(&st) }
    }

    fn start(&mut self, job: Job, may_ask: bool) {
        if self.busy.is_some() { return }
        let guid = match &job { Job::Setup(g) | Job::Attach(g) | Job::Detach(g) => g.clone(), _ => self.default_guid().unwrap_or_default() };
        self.busy = Some(Busy { text: "Waiting for permission".into(), percent: 0, guid: guid.clone() });
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            com::init();
            let step = |r: &vellotone_core::protocol::Report| { let _ = tx.send(Msg::JobStep { text: r.step.clone(), percent: r.percent }); };
            let ask = |args: &[&str]| elevate::prompt(&helper(), args, elevate::ticket(), step);
            let quiet = |a: &str| {
                let _ = tx.send(Msg::JobStep { text: "Setting up. Sound may pause for a moment.".into(), percent: 30 });
                elevate::silent(a, &guid).unwrap_or_else(|| if may_ask { ask(&[a, &guid]) } else { Err(Failure::Message("Use Check and repair in Settings.".into())) })
            };
            let r = match &job {
                Job::Setup(g) => ask(&["setup", g]),
                Job::Repair => ask(&["setup", if guid.is_empty() { "none" } else { &guid }]),
                Job::Attach(_) => quiet("attach"),
                Job::Detach(_) => quiet("detach"),
                Job::Surround => download_cable().and_then(|_| ask(&["surround"])).inspect_err(|e| if matches!(e, Failure::Message(_)) { let _ = std::fs::remove_file(cable_zip()); }),
            };
            let _ = tx.send(Msg::JobDone { job, result: r.map(|r| r.log) });
        });
    }

    fn done(&mut self, job: Job, result: Result<Vec<String>, Failure>) {
        self.busy = None;
        self.look();
        let name = |w: &Self, g: &str| w.devices.iter().find(|d| d.guid == g).map(|d| d.name.clone()).unwrap_or_else(|| "The device".into());
        match result {
            Ok(notes) => {
                for n in notes { settings::log(&format!("  {n}")) }
                self.written.clear();
                match job {
                    Job::Setup(g) => {
                        self.set.on = true;
                        self.set.onboarded = true;
                        self.change(&g, |c| c.on = true);
                        crate::shell::autostart(self.set.start_with_windows);
                    }
                    Job::Attach(g) => { let n = name(self, &g); self.set.on = true; self.change(&g, |c| c.on = true); self.shell.toast(&format!("{n} is ready.")) }
                    Job::Detach(g) => { let n = name(self, &g); self.change(&g, |c| c.on = false); self.shell.toast(&format!("{n} plays its own sound again.")) }
                    Job::Surround => { self.set.surround = true; self.set.save(); self.shell.toast("7.1 surround is ready. Pick the apps that play in it.") }
                    Job::Repair => { self.healed.clear(); self.shell.toast("Repaired. Everything is set up correctly.") }
                }
            }
            Err(Failure::Declined) => {
                settings::log("Permission was not given");
                self.shell.toast("Nothing was changed. Windows needs your permission for this step.");
            }
            Err(Failure::Message(m)) => { settings::log(&format!("{job:?} failed: {m}")); self.shell.toast(&m) }
        }
    }

    /// Returns true when the worker should end.
    fn handle(&mut self, m: Msg) -> bool {
        match m {
            Msg::Devices | Msg::Refresh => { self.look(); self.follow() }
            Msg::SetOn(on) => {
                self.compare = false;
                match self.default_guid() {
                    // the switch on the Sound page turns modes on for the headphones in use, also when they never had them
                    Some(g) if on && !self.choice(&g).on => { self.set.on = true; self.set.save(); return self.handle(Msg::Device { guid: g, on: true }) }
                    _ => { self.set.on = on; self.set.save() }
                }
            }
            Msg::SetMode { profile, tone } => if let Some(g) = self.default_guid() {
                self.compare = false;
                let m = modes::find(&profile, tone.as_deref().unwrap_or(""));
                let tone = tone.unwrap_or_else(|| if profile == "music" { self.choice(&g).tone } else { String::new() });
                self.change(&g, |c| { c.profile = m.profile.into(); if m.profile == "music" { c.tone = modes::find("music", &tone).tone.into() } });
                if !self.choice(&g).on || !self.set.on { self.apply(); self.publish(); return self.handle(Msg::SetOn(true)) }
            },
            Msg::Compare(c) => self.compare = c,
            Msg::NotNow => if let Some(g) = self.ask.take() { self.change(&g, |c| c.on = false) },
            Msg::Device { guid, on } => {
                if self.ask.as_ref() == Some(&guid) { self.ask = None }
                match self.devices.iter().find(|d| d.guid == guid) {
                    Some(d) if on && !d.attached => { self.healed.insert(guid.clone()); self.start(Job::Attach(guid), true) }
                    // speakers with effects of their own get those back; plain devices just stop being shaped
                    Some(d) if !on && d.attached && d.kind != Kind::Headphones => self.start(Job::Detach(guid), true),
                    _ => self.change(&guid, |c| c.on = on),
                }
            }
            Msg::Setup(g) => self.start(Job::Setup(g), true),
            Msg::Surround(on) => {
                if on && !surround_ready(&self.devices) { self.start(Job::Surround, true) }
                else { self.set.surround = on; self.set.save() }
            }
            Msg::App { exe, on } => {
                if on { if !self.set.surround_apps.contains(&exe) { self.set.surround_apps.push(exe) } }
                else {
                    if let Some(a) = self.apps.iter_mut().find(|a| a.exe == exe) { if route::send(a, None) { a.surround = false } }
                    self.set.surround_apps.retain(|e| *e != exe);
                }
                self.set.save();
            }
            Msg::Setting { name, value } => {
                let b = value.as_bool().unwrap_or(true);
                match name.as_str() {
                    "start" => { self.set.start_with_windows = b; crate::shell::autostart(b) }
                    "ask" => self.set.ask_new = b,
                    "auto" => self.set.auto_download = b,
                    "theme" => self.set.theme = value.as_str().filter(|t| ["dark", "light"].contains(t)).unwrap_or("system").into(),
                    _ => {}
                }
                self.set.save();
            }
            Msg::Repair => {
                self.look();
                let bad = !paths::eapo_installed() || !devices::engine_registered() || !paths::configured() || ["MemLeveler.dll", "TDR Nova.dll", render::LINK].iter().any(|f| !paths::vst().join(f).exists()) || !paths::helper_exe().exists()
                    || self.current().is_some_and(|d| !d.attached && self.choice(&d.guid).on);
                self.written.clear();
                if bad { settings::log("Check: something is missing, repairing"); self.start(Job::Repair, true) } else { settings::log("Check: everything is set up correctly"); self.shell.toast("Everything is set up correctly.") }
            }
            Msg::JobStep { text, percent } => if let Some(b) = &mut self.busy { b.text = text; b.percent = percent },
            Msg::JobDone { job, result } => self.done(job, result),
            Msg::Quit(done) => {
                for a in self.apps.iter().filter(|a| a.surround) { route::send(a, None); }
                self.bridge = None;
                settings::log("Vellotone closed");
                let _ = done.send(());
                return true;
            }
        }
        self.apply();
        self.publish();
        false
    }
}

/// VB-CABLE straight from its maker. The helper checks that it is exactly the expected file before running it.
fn cable_zip() -> PathBuf { helper().with_file_name("download").join("cable.zip") }
fn download_cable() -> Result<(), Failure> {
    let to = cable_zip();
    if to.exists() { return Ok(()) }
    let err = |e: String| Failure::Message(format!("Could not download the virtual sound card. Check your internet connection. ({e})"));
    let bytes = tauri::async_runtime::block_on(async {
        let r = reqwest::Client::builder().timeout(Duration::from_secs(90)).build()?.get("https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack45.zip").send().await?.error_for_status()?;
        r.bytes().await
    }).map_err(|e: reqwest::Error| err(e.to_string()))?;
    std::fs::create_dir_all(to.parent().unwrap()).and_then(|_| std::fs::write(&to, &bytes)).map_err(|e| err(e.to_string()))
}
