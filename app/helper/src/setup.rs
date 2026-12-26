//! The steps behind "Use these headphones", the 7.1 switch and the uninstaller. Every step looks first and only changes what is
//! missing, so running it again is also the repair.

use crate::attach;
use crate::sys::{self, checked_copy, command, quiet, say, shipped, system, with_audio_stopped, Progress, Res};
use std::path::Path;
use std::time::{Duration, Instant};
use vellotone_core::protocol::{HELPER_VERSION, TASK_NAME};
use vellotone_core::{com, devices, paths};
use windows::core::BSTR;
use windows::Win32::Foundation::{VARIANT_BOOL, VARIANT_FALSE, VARIANT_TRUE};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::TaskScheduler::*;
use windows::Win32::System::Variant::VARIANT;
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE};
use winreg::RegKey;

const EAPO_SETUP: &str = "EqualizerAPO-x64-1.4.2.exe";
const CABLE_SHA: &str = "b950e39f01af1d04ea623c8f6d8eb9b6ea5c477c637295fabf20631c85116bfb";   // VBCABLE_Driver_Pack45.zip
/// Tasks of "Dolby Access Custom", the app Vellotone replaces. Left running they would undo what Vellotone sets.
const OLD_TASKS: [&str; 3] = ["HeSuVi Logon Check", "Dolby Access Custom Guard", "Dolby Access Custom 7.1 Bridge"];
const CONFIG: &str = "# Vellotone writes the sound modes. Settings that were here before are kept in Program Files\\Vellotone\\config-before.txt\r\n# and come back when Vellotone is uninstalled.\r\nInclude: Vellotone\\vellotone.txt\r\n";

/// What Vellotone changed on this PC, so uninstalling can undo exactly that.
pub fn ours() -> Res<RegKey> {
    RegKey::predef(HKEY_LOCAL_MACHINE).create_subkey_with_flags(r"SOFTWARE\Vellotone", KEY_READ | KEY_WRITE).map(|k| k.0).map_err(say("Vellotone settings"))
}

pub fn setup(r: &mut Progress, device: Option<&str>) -> Res {
    let mine = ours()?;
    r.step(5, "Getting ready");
    let own = paths::helper_exe();
    let me = std::env::current_exe().map_err(say("Own folder"))?;
    if !me.as_os_str().eq_ignore_ascii_case(own.as_os_str()) {
        // the copy the approved task runs has to be out of reach of other programs
        let _ = std::fs::rename(&own, own.with_extension("old"));     // fails when absent; a running copy can be renamed
        std::fs::copy(&me, &own).map_err(say("Could not prepare the helper"))?;
        let _ = std::fs::remove_file(own.with_extension("old"));
    }

    if !paths::eapo_installed() {
        r.step(15, "Installing the sound engine");
        let p = paths::helper_dir().join(EAPO_SETUP);
        shipped(EAPO_SETUP, &p)?;
        install_eapo(&p)?;
        let _ = std::fs::remove_file(&p);
        let _ = mine.set_value("InstalledEqualizerApo", &1u32);
        r.note("Equalizer APO 1.4.2 installed");
    }

    r.step(55, "Preparing sound modes");
    configure(r)?;
    disable_old_tasks(r, &mine);
    if let Err(e) = register_task() { r.note(&format!("Device task: {e}")) }     // without it every new device asks for permission

    let plugins = plugins_missing();
    let register = !devices::engine_registered();
    if device.is_some() { r.step(70, "Connecting your headphones") }
    if register || !plugins.is_empty() || device.is_some_and(|g| !attach::is_attached(g)) {
        with_audio_stopped(|| {
            for (name, to) in &plugins { shipped(name, to)? }
            if register { attach::register(r)? }
            match device { Some(g) => attach::attach(g).map(|_| ()), None => Ok(()) }
        })?;
    } else if let Some(g) = device {
        if attach::attach(g)? { with_audio_stopped(|| Ok(()))? }
    }
    r.step(95, "Checking");
    if !devices::engine_registered() { return Err("Windows did not accept the sound engine. Restart the PC and try again.".into()) }
    if let Some(g) = device { verify(r, g) }
    if let Some(g) = device { if !attach::is_attached(g) { return Err("Windows did not keep the change to this device. Try again.".into()) } }
    let _ = mine.set_value("HelperVersion", &HELPER_VERSION);
    Ok(())
}

fn plugins_missing() -> Vec<(&'static str, std::path::PathBuf)> {
    ["MemLeveler.dll", "TDR Nova.dll", vellotone_core::render::LINK].into_iter().map(|n| (n, paths::vst().join(n))).filter(|(n, p)| !sys::same_as_shipped(n, p)).collect()
}

/// Equalizer APO's installer opens its Device Selector (and may open its editor) at the end, even when silent, and waits for it.
fn install_eapo(setup: &Path) -> Res {
    let mut p = command(setup, &["/S"]).spawn().map_err(say("Could not start the sound engine's installer"))?;
    let t = Instant::now();
    loop {
        for w in ["DeviceSelector.exe", "Configurator.exe"] { let _ = quiet(system("taskkill.exe"), &["/f", "/im", w]); }
        if p.try_wait().ok().flatten().is_some() { break }
        if t.elapsed() > Duration::from_secs(120) { let _ = p.kill(); return Err("The sound engine took too long to install.".into()) }
        std::thread::sleep(Duration::from_millis(400));
    }
    if paths::eapo_installed() { Ok(()) } else { Err("The sound engine could not be installed.".into()) }
}

fn configure(r: &mut Progress) -> Res {
    let dir = paths::ours();
    std::fs::create_dir_all(&dir).map_err(say("Could not create the sound mode folder"))?;
    // the app changes modes without administrator rights (S-1-5-32-545 is "Users" in every language)
    quiet(system("icacls.exe"), &[&dir.display().to_string(), "/grant", "*S-1-5-32-545:(OI)(CI)M", "/q"])?;
    for f in ["kemar_44.wav", "kemar_48.wav"] { if !sys::same_as_shipped(f, &dir.join(f)) { shipped(f, &dir.join(f))? } }
    if !paths::config_file().exists() { std::fs::write(paths::config_file(), "# Vellotone\r\n").map_err(say("Sound mode file"))? }
    if paths::configured() && std::fs::read_to_string(paths::eapo_config().join("config.txt")).is_ok_and(|t| t == CONFIG) { return Ok(()) }
    let live = paths::eapo_config().join("config.txt");
    let keep = paths::helper_dir().join("config-before.txt");
    if live.exists() && !keep.exists() { std::fs::copy(&live, &keep).map_err(say("Could not back up the sound engine's settings"))?; r.note("Earlier Equalizer APO settings kept in config-before.txt") }
    std::fs::write(&live, CONFIG).map_err(say("Could not write the sound engine's settings"))
}

fn scheduler() -> windows::core::Result<(ITaskService, ITaskFolder)> {
    unsafe {
        let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_ALL)?;
        let v = VARIANT::default();
        s.Connect(&v, &v, &v, &v)?;
        let f = s.GetFolder(&BSTR::from("\\"))?;
        Ok((s, f))
    }
}

fn disable_old_tasks(r: &mut Progress, mine: &RegKey) {
    let Ok((_, folder)) = scheduler() else { return };
    let mut off: Vec<String> = mine.get_value("DisabledTasks").unwrap_or_default();
    for name in OLD_TASKS {
        unsafe {
            let Ok(t) = folder.GetTask(&BSTR::from(name)) else { continue };
            if t.Enabled().is_ok_and(|e| e == VARIANT_FALSE) { continue }
            let _ = t.Stop(0);
            if t.SetEnabled(VARIANT_FALSE).is_ok() { r.note(&format!("Switched off the older task \"{name}\"")); if !off.iter().any(|o| o == name) { off.push(name.into()) } }
        }
    }
    let _ = mine.set_value("DisabledTasks", &off);
}

/// The approved door for `attach` and `detach`: runs this helper with rights, on demand only, with one checked argument.
fn register_task() -> windows::core::Result<()> {
    let (s, folder) = scheduler()?;
    unsafe {
        let t = s.NewTask(0)?;
        let i = t.RegistrationInfo()?;
        i.SetAuthor(&BSTR::from("Vellotone"))?;
        i.SetDescription(&BSTR::from("Lets Vellotone turn sound modes on for headphones you connect, without asking for permission each time. Runs only when Vellotone asks."))?;
        let p = t.Principal()?;
        p.SetLogonType(TASK_LOGON_INTERACTIVE_TOKEN)?;
        p.SetRunLevel(TASK_RUNLEVEL_HIGHEST)?;
        let c = t.Settings()?;
        let (yes, no): (VARIANT_BOOL, VARIANT_BOOL) = (VARIANT_TRUE, VARIANT_FALSE);
        c.SetAllowDemandStart(yes)?;
        c.SetDisallowStartIfOnBatteries(no)?;
        c.SetStopIfGoingOnBatteries(no)?;
        c.SetExecutionTimeLimit(&BSTR::from("PT2M"))?;
        c.SetMultipleInstances(TASK_INSTANCES_QUEUE)?;
        let a: IExecAction = windows::core::Interface::cast(&t.Actions()?.Create(TASK_ACTION_EXEC)?)?;
        a.SetPath(&BSTR::from(paths::helper_exe().display().to_string()))?;
        a.SetArguments(&BSTR::from("task $(Arg0)"))?;
        let v = VARIANT::default();
        folder.RegisterTaskDefinition(&BSTR::from(TASK_NAME), &t, TASK_CREATE_OR_UPDATE.0, &v, &v, TASK_LOGON_INTERACTIVE_TOKEN, &v)?;
    }
    Ok(())
}

pub fn attach_device(r: &mut Progress, guid: &str) -> Res {
    r.step(20, "Connecting your headphones");
    if !paths::eapo_installed() { return Err("The sound engine is missing. Use Check and repair in Settings.".into()) }
    if attach::attach(guid)? { with_audio_stopped(|| Ok(()))?; verify(r, guid) }
    Ok(())
}

/// Whether the sound engine works on this device: told to mute it for a moment, the device's level meter has to drop to nothing.
/// None: cannot tell, for example because the device is not connected.
fn takes_hold(guid: &str) -> Option<bool> {
    let file = paths::eapo_config().join("config.txt");
    let keep = std::fs::read(&file).ok()?;
    let t = Instant::now();
    // devices come back a moment after Windows Audio does
    let r = loop {
        let mute = || {
            let mut text = format!("# Vellotone checks a device, this goes away in a moment\r\nIf: sizeof(regexSearch(\"{guid}\", tolower(deviceGuid))) > 0\r\nStage: pre-mix\r\nPreamp: -200 dB\r\nEndIf:\r\nStage: post-mix\r\n").into_bytes();
            text.extend(&keep);
            let _ = std::fs::write(&file, text);
        };
        match vellotone_core::check::obeys(guid, mute) { Ok(v) => break v, Err(_) if t.elapsed() < Duration::from_secs(4) => std::thread::sleep(Duration::from_millis(250)), Err(_) => break None }
    };
    if std::fs::read(&file).is_ok_and(|now| now != keep) { let _ = std::fs::write(&file, keep); }
    r
}

/// Looks whether the sound modes really take hold, and tries the other effect slots when they do not.
fn verify(r: &mut Progress, guid: &str) {
    match takes_hold(guid) {
        Some(true) => return r.note("The sound engine works on this device"),
        None => return r.note("The device could not be checked, it is not ready or has no usable level meter"),
        Some(false) => {}
    }
    let old = !attach::uses_old_slots(guid);
    let mut switch = |old| with_audio_stopped(|| attach::use_slots(guid, old)).unwrap_or_else(|e| r.note(&e));
    switch(old);
    if takes_hold(guid) == Some(true) { return r.note(if old { "The sound engine works on this device, connected the way older drivers need" } else { "The sound engine works on this device, connected the newer way" }) }
    switch(!old);
    r.note("The sound engine could not be seen working on this device");
}

pub fn detach_device(r: &mut Progress, guid: &str) -> Res {
    r.step(20, "Giving the device its own sound back");
    if attach::detach(guid)? { with_audio_stopped(|| Ok(()))? }
    Ok(())
}

fn cable_guid() -> Option<String> {
    let en = com::enumerator().ok()?;
    devices::cable(&devices::scan(&en)).map(|d| d.guid.clone())
}

/// VB-CABLE is free (donationware) but not ours to pass on, so the app downloads it from its maker; only that exact file runs here.
pub fn surround(r: &mut Progress) -> Res {
    if !paths::eapo_installed() { return Err("Set up your headphones first.".into()) }
    if cable_guid().is_none() {
        r.step(10, "Installing the virtual sound card");
        let dir = paths::helper_dir().join("cable");
        let _ = std::fs::remove_dir_all(&dir);
        let zip = dir.join("cable.zip");
        let from = std::env::current_exe().map_err(say("Own folder"))?.with_file_name("download").join("cable.zip");
        checked_copy(&from, &zip, CABLE_SHA).map_err(|_| "The download of the virtual sound card is damaged. Try again.".to_string())?;
        quiet(system("tar.exe"), &["-xf", &zip.display().to_string(), "-C", &dir.display().to_string()])?;
        let before = com::Defaults::remember();
        let mut p = command(dir.join("VBCABLE_Setup_x64.exe"), &["-i", "-h"]).current_dir(&dir).spawn().map_err(say("Could not start the virtual sound card's installer"))?;
        let t = Instant::now();
        while p.try_wait().ok().flatten().is_none() {
            if t.elapsed() > Duration::from_secs(120) { let _ = p.kill(); break }
            std::thread::sleep(Duration::from_millis(300));
        }
        let t = Instant::now();
        while cable_guid().is_none() && t.elapsed() < Duration::from_secs(20) { std::thread::sleep(Duration::from_millis(500)) }
        before.restore();      // Windows makes every new sound card the default one
        if cable_guid().is_none() { return Err("The virtual sound card is installed but Windows needs a restart before it can be used.".into()) }
        let _ = ours()?.set_value("InstalledCable", &1u32);
        r.note("VB-CABLE installed");
    }
    r.step(60, "Setting up 7.1");
    let guid = cable_guid().ok_or("The virtual sound card is missing.")?;
    let before = com::Defaults::remember();
    with_audio_stopped(|| {
        for (name, to) in &plugins_missing() { shipped(name, to)? }
        attach::make_71(&guid)?;
        attach::attach(&guid).map(|_| ())
    })?;
    std::thread::sleep(Duration::from_millis(800));
    before.restore();
    Ok(())
}

/// Undoes what Vellotone did, and only that: things that were on the PC before stay.
pub fn cleanup(r: &mut Progress) -> Res {
    let mine = ours()?;
    r.step(10, "Giving your devices their own sound back");
    let list: Vec<String> = mine.open_subkey("Attached").map(|k| k.enum_keys().flatten().collect()).unwrap_or_default();
    let mut back = false;
    for g in &list { match attach::detach(g) { Ok(c) => back |= c, Err(e) => r.note(&e) } }
    let keep = paths::helper_dir().join("config-before.txt");
    let live = paths::eapo_config().join("config.txt");
    if keep.exists() && std::fs::read_to_string(&live).is_ok_and(|t| t.contains(r"Vellotone\vellotone.txt")) { let _ = std::fs::copy(&keep, &live); }
    let _ = std::fs::remove_dir_all(paths::ours());
    if let Ok((_, folder)) = scheduler() {
        unsafe {
            let _ = folder.DeleteTask(&BSTR::from(TASK_NAME), 0);
            for t in mine.get_value::<Vec<String>, _>("DisabledTasks").unwrap_or_default() { if let Ok(t) = folder.GetTask(&BSTR::from(t)) { let _ = t.SetEnabled(VARIANT_TRUE); } }
        }
    }
    let flag = |n: &str| mine.get_value::<u32, _>(n).ok() == Some(1);
    if back { with_audio_stopped(|| Ok(())).unwrap_or_else(|e| r.note(&e)) }
    // Windows Audio may still hold it for a moment
    for _ in 0..10 { let f = paths::vst().join(vellotone_core::render::LINK); if !f.exists() || std::fs::remove_file(&f).is_ok() { break } std::thread::sleep(Duration::from_millis(300)) }
    if flag("InstalledCable") {
        r.step(50, "Removing the virtual sound card");
        let dir = paths::helper_dir().join("cable");
        if let Err(e) = quiet(dir.join("VBCABLE_Setup_x64.exe"), &["-u", "-h"]) { r.note(&e) }
    }
    if flag("InstalledEqualizerApo") {
        r.step(70, "Removing the sound engine");
        // "_?=" makes the uninstaller run in place, so waiting for it works; it then cannot delete itself
        let dir = paths::eapo();
        let un = dir.join("Uninstall.exe");
        if un.exists() {
            use std::os::windows::process::CommandExt;
            let _ = std::process::Command::new(&un).raw_arg("/S").raw_arg(format!("_?={}", dir.display())).creation_flags(sys::NO_WINDOW).status();
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
    let _ = RegKey::predef(HKEY_LOCAL_MACHINE).delete_subkey_all(r"SOFTWARE\Vellotone");
    // this exe and the report are still in use: a hidden command removes the folder a moment after we end
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new(system("cmd.exe")).raw_arg(format!("/c ping -n 6 127.0.0.1 >nul & rmdir /s /q \"{}\"", paths::helper_dir().display()))
        .creation_flags(sys::NO_WINDOW).current_dir(system("")).spawn();
    Ok(())
}
