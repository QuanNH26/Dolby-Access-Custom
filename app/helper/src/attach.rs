//! Puts Equalizer APO on a playback device: the same registry changes its own Device Selector makes (Equalizer APO 1.4
//! DeviceAPOInfo, install version 2), so nobody has to use that window. The device's own effects are remembered in Equalizer APO's
//! "Child APOs" key and come back on detach. They are not chained behind ours: two effects on top of each other sound wrong.

use crate::setup::ours;
use crate::sys::{quiet, say, system, Progress, Res};
use vellotone_core::devices::{self, is_call_link, BUS, EAPO, FORMAT, IFACE, NAME, RENDER};
use vellotone_core::paths;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{AdjustTokenPrivileges, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES};
use windows::Win32::System::Registry::{RegCloseKey, RegCreateKeyExW, HKEY as WHKEY, HKEY_LOCAL_MACHINE as WHKLM, KEY_ALL_ACCESS, REG_OPTION_BACKUP_RESTORE};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use winreg::enums::*;
use winreg::{RegKey, RegValue};

const PRE: &str = EAPO[0];
const POST: &str = EAPO[1];
const F: &str = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d}";
const MODE: &str = "{d3993a3f-99c2-4402-b5ec-a92a0367664b}";
const DEFAULT_MODE: &str = "{C18E2F7E-933D-4965-B7D1-1EEF228D2AF3}";
const DISABLE: &str = "{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},5";
const COMBINED: &str = "{b3f8fa53-0004-438e-9003-51a46e139bfc},41";   // Windows 11 combined Bluetooth device
const CHILDREN: &str = r"SOFTWARE\EqualizerAPO\Child APOs";
const LFX: u8 = 1;
const GFX: u8 = 2;
const SFX: u8 = 5;
const MFX: u8 = 6;
const EFX: u8 = 7;
const ALL: [u8; 5] = [LFX, GFX, SFX, MFX, EFX];

fn slot(n: u8) -> String { format!("{F},{n}") }
fn is_eapo(v: &str) -> bool { EAPO.iter().any(|e| e.eq_ignore_ascii_case(v)) }
fn text(k: &RegKey, n: &str) -> Option<String> { k.get_raw_value(n).ok().and_then(|v| devices::text(&v).into_iter().next()) }

struct Endpoint { path: String, name: String, cable: bool, combined: bool }

impl Endpoint {
    fn find(guid: &str) -> Res<Self> {
        let path = format!(r"{RENDER}\{{{guid}}}");
        let p = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(format!(r"{path}\Properties")).map_err(|_| "This playback device is no longer there.".to_string())?;
        let get = |n| text(&p, n).unwrap_or_default();
        let (name, iface) = (get(NAME), get(IFACE));
        if is_call_link(&name, &iface, &get(BUS).to_uppercase()) { return Err("This is the call side of a headset. Sound modes stay off there.".into()) }
        Ok(Self { cable: iface.contains("VB-Audio Virtual Cable"), combined: p.get_raw_value(COMBINED).is_ok(), name: format!("{name} ({iface})"), path })
    }
    fn read(&self, sub: &str) -> Option<RegKey> { RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(format!(r"{}\{sub}", self.path)).ok() }
    /// Administrators may only set and read values here; asking Windows for more is refused.
    fn write(&self, sub: &str) -> Res<RegKey> {
        RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(format!(r"{}\{sub}", self.path), KEY_SET_VALUE | KEY_QUERY_VALUE).map_err(say("Could not change the playback device"))
    }
}

/// Some devices come without an effects key. Administrators may not create one there, except with the "restore files" privilege.
fn create_fx(path: &str) -> Res {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES, &mut token).map_err(say("Permission"))?;
        for name in ["SeBackupPrivilege", "SeRestorePrivilege"] {
            let mut tp = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
            tp.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
            let _ = LookupPrivilegeValueW(PCWSTR::null(), &HSTRING::from(name), &mut tp.Privileges[0].Luid);
            let _ = AdjustTokenPrivileges(token, false, Some(&tp), 0, None, None);
        }
        let _ = CloseHandle(token);
        let mut k = WHKEY::default();
        let r = RegCreateKeyExW(WHKLM, &HSTRING::from(format!(r"{path}\FxProperties")), None, PCWSTR::null(), REG_OPTION_BACKUP_RESTORE, KEY_ALL_ACCESS, None, &mut k, None);
        if r.is_err() { return Err(format!("This device does not accept sound modes ({}).", r.to_hresult().message())) }
        let _ = RegCloseKey(k);
    }
    Ok(())
}

pub fn is_attached(guid: &str) -> bool {
    Endpoint::find(guid).ok().and_then(|e| e.read("FxProperties")).is_some_and(|k| ALL.iter().any(|s| text(&k, &slot(*s)).is_some_and(|v| is_eapo(&v))))
}

/// What Device Selector does when it starts: makes Windows accept Equalizer APO's effects. Its installer leaves this to that window.
pub fn register(r: &mut Progress) -> Res {
    let audio = RegKey::predef(HKEY_LOCAL_MACHINE).create_subkey(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Audio").map_err(say("Windows Audio settings"))?.0;
    audio.set_value("DisableProtectedAudioDG", &1u32).map_err(say("Windows Audio settings"))?;
    if !devices::engine_registered() {
        quiet(system("regsvr32.exe"), &["/s", &paths::eapo().join("EqualizerAPO.dll").display().to_string()])?;
        r.note("Sound engine registered with Windows");
    }
    Ok(())
}

/// Returns false when there was nothing to change. Takes effect when Windows Audio restarts.
pub fn attach(guid: &str) -> Res<bool> {
    let ep = Endpoint::find(guid)?;
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut changed = false;

    let had_key = ep.read("FxProperties").is_some();
    if !had_key { create_fx(&ep.path)? }
    let (fx, now) = (ep.write("FxProperties")?, ep.read("FxProperties").ok_or("no effects key")?);
    let get = |s: u8| text(&now, &slot(s));
    let child_path = format!(r"{CHILDREN}\{{{guid}}}");
    let set = |s: u8| -> Res {
        fx.set_value(slot(s), &if s == LFX || s == SFX { PRE } else { POST }).map_err(say("Could not change the playback device"))?;
        let mode = format!("{MODE},{s}");
        if s >= SFX && now.get_raw_value(&mode).is_err() { fx.set_value(mode, &vec![DEFAULT_MODE]).map_err(say("Could not change the playback device"))? }
        Ok(())
    };
    let clear = |s: u8| { let _ = fx.delete_value(slot(s)); };

    if ALL.iter().any(|s| get(*s).is_some_and(|v| is_eapo(&v))) {
        if ep.cable && get(EFX).is_some_and(|v| is_eapo(&v)) {       // the 7.1 player listens before the EFX slot
            set(MFX)?;
            match hklm.open_subkey(&child_path).ok().and_then(|c| text(&c, &slot(EFX))).filter(|v| v.starts_with('{')) {
                Some(own) => fx.set_value(slot(EFX), &own).map_err(say("Could not change the playback device"))?,
                None => clear(EFX),
            }
            changed = true;
        }
    } else {
        let child = hklm.create_subkey(&child_path).map_err(say("Equalizer APO settings"))?.0;
        let put = |n: &str, v: &str| child.set_value(n, &v).map_err(say("Equalizer APO settings"));
        for s in ALL { put(&slot(s), &match get(s) { _ if !had_key => "!KEY".into(), Some(v) => v, None => "!VALUE".to_string() })? }
        for (n, v) in [("PreMixChild", ""), ("PostMixChild", ""), ("AllowSilentBufferModification", "false"), ("Version", "2")] { put(n, v)? }
        let _ = child.delete_value("DisableAutomaticAdjustment");
        // the slot pair Device Selector picks for a new device
        let new = [SFX, MFX, EFX, 13, 14, 15].iter().any(|s| get(*s).is_some());
        let old = get(LFX).is_some() || get(GFX).is_some();
        let (a, b) = if ep.cable { (SFX, MFX) } else if old && !new { (LFX, GFX) } else if ep.combined { (SFX, MFX) } else { (SFX, EFX) };
        for s in ALL { if s != a && s != b && ((s >= SFX) != (a >= SFX)) { clear(s) } }
        set(a)?;
        set(b)?;
        ours()?.create_subkey(format!(r"Attached\{guid}")).map_err(say("Vellotone settings"))?;
        changed = true;
    }

    // "Disable all enhancements" also disables Equalizer APO
    if let Ok(mine) = ours()?.open_subkey_with_flags(format!(r"Attached\{guid}"), KEY_READ | KEY_WRITE) {
        for (sub, k) in [("FxProperties", ep.read("FxProperties")), ("Properties", ep.read("Properties"))] {
            if k.and_then(|k| k.get_value::<u32, _>(DISABLE).ok()) == Some(1) {
                let _ = mine.set_value(sub, &1u32);
                ep.write(sub)?.set_value(DISABLE, &0u32).map_err(say("Could not turn on enhancements"))?;
                changed = true;
            }
        }
    }
    Ok(changed)
}

/// Drivers from before Windows 8.1 only take effects in the LFX and GFX slots and ignore the newer ones without a word. The device's
/// own values stay remembered, so `detach` works the same for both.
pub fn use_slots(guid: &str, old: bool) -> Res {
    let ep = Endpoint::find(guid)?;
    let (fx, now) = (ep.write("FxProperties")?, ep.read("FxProperties").ok_or("no effects key")?);
    let (a, b) = if old { (LFX, GFX) } else if ep.combined || ep.cable { (SFX, MFX) } else { (SFX, EFX) };
    for s in ALL { if s != a && s != b { let _ = fx.delete_value(slot(s)); } }
    for (s, v) in [(a, PRE), (b, POST)] {
        fx.set_value(slot(s), &v).map_err(say("Could not change the playback device"))?;
        let mode = format!("{MODE},{s}");
        if s >= SFX && now.get_raw_value(&mode).is_err() { fx.set_value(mode, &vec![DEFAULT_MODE]).map_err(say("Could not change the playback device"))? }
    }
    Ok(())
}

pub fn uses_old_slots(guid: &str) -> bool { Endpoint::find(guid).ok().and_then(|e| e.read("FxProperties")).is_some_and(|k| text(&k, &slot(GFX)).is_some_and(|v| is_eapo(&v))) }

/// Gives the device its own effects back. Returns false when there was nothing to change.
pub fn detach(guid: &str) -> Res<bool> {
    let mine = ours()?;
    let forget = |r| { let _ = mine.delete_subkey_all(format!(r"Attached\{guid}")); r };
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let child_path = format!(r"{CHILDREN}\{{{guid}}}");
    let Ok(child) = hklm.open_subkey(&child_path) else { return forget(Ok(false)) };
    if let Ok(ep) = Endpoint::find(guid) {
        let fx = ep.write("FxProperties")?;
        for s in ALL {
            match text(&child, &slot(s)) {
                Some(v) if v.starts_with('{') => fx.set_value(slot(s), &v).map_err(say("Could not change the playback device"))?,
                Some(_) => { let _ = fx.delete_value(slot(s)); }
                None => {}
            }
        }
        if let Ok(was) = mine.open_subkey(format!(r"Attached\{guid}")) {
            for sub in ["FxProperties", "Properties"] { if was.get_value::<u32, _>(sub).is_ok() { let _ = ep.write(sub)?.set_value(DISABLE, &1u32); } }
        }
    }
    drop(child);
    hklm.delete_subkey_all(&child_path).map_err(say("Equalizer APO settings"))?;
    forget(Ok(true))
}

/// Makes the virtual cable a 7.1 device (48 kHz, 24 bit), the same value the Sound control panel writes.
pub fn make_71(guid: &str) -> Res<bool> {
    let ep = Endpoint::find(guid)?;
    if !ep.cable { return Err(format!("{} is not the virtual cable", ep.name)) }
    let old = ep.read("Properties").and_then(|k| k.get_raw_value(FORMAT).ok()).map(|v| v.bytes.to_vec()).unwrap_or_default();
    let mut b = vec![0x41, 0, 0, 0, 1, 0, 0, 0];
    if old.len() >= 8 { b.copy_from_slice(&old[..8]) }
    for v in [0xFFFEu16, 8] { b.extend(v.to_le_bytes()) }
    for v in [48000u32, 48000 * 24] { b.extend(v.to_le_bytes()) }
    for v in [24u16, 24, 22, 24] { b.extend(v.to_le_bytes()) }
    b.extend(0x63Fu32.to_le_bytes());
    b.extend([1, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71]);
    if old.len() >= 12 && old[10] == 8 { return Ok(false) }
    ep.write("Properties")?.set_raw_value(FORMAT, &RegValue { bytes: b.into(), vtype: RegType::REG_BINARY }).map_err(say("Could not switch the virtual cable to 7.1"))?;
    Ok(true)
}
