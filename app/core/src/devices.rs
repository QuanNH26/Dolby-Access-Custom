//! Playback devices, read from the registry. Names and effects can be read without opening a device, which matters: opening the
//! Hands-Free side of a Bluetooth headset switches it to call quality and silences music.

use crate::com;
use serde::Serialize;
use windows::Win32::Media::Audio::{ISpatialAudioClient, IMMDeviceEnumerator};
use windows::Win32::System::Com::CLSCTX_ALL;
use winreg::enums::{RegType, HKEY_CLASSES_ROOT, HKEY_LOCAL_MACHINE};
use winreg::{RegKey, RegValue};

pub const RENDER: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render";
pub const NAME: &str = "{a45c254e-df1c-4efd-8020-67d146a850e0},2";
pub const BUS: &str = "{a45c254e-df1c-4efd-8020-67d146a850e0},24";
pub const IFACE: &str = "{b3f8fa53-0004-438e-9003-51a46e139bfc},6";
pub const FORMAT: &str = "{f19f064d-082c-4e27-bc73-6882a1bb8e4c},0";
const FORM: &str = "{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},0";
const FX: &str = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d}";
pub const EAPO: [&str; 2] = ["{EACD2258-FCAC-4FF4-B36D-419E924A6D79}", "{EC1CC9CE-FAED-4822-828A-82A81A6F018F}"];
/// Effects that come with Windows and do nothing until the user turns an enhancement on.
const WINDOWS_FX: [&str; 8] = ["637c490d-eee3-4c0a-973f-371958802da2", "c9453e73-8c5c-4463-9984-af8bab2f5447", "13ab3ebd-137e-4903-9d89-60be8277fd17",
    "62dc1a93-ae24-464c-a43e-452f824c4250", "5860e1c5-f95c-4a7a-8ec8-8aef24f379a1", "889c03c8-abad-4004-bf0a-bc7bb825e166",
    "00000000-0000-0000-0000-000000000000", "0eac8ea6-00ae-4f8a-b222-f4f3196eab21"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind { Headphones, Speakers, Cable, Other }

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Device {
    pub guid: String,
    /// What people call it: the maker's name of the headphones, not "Headphones (2- ...)".
    pub name: String,
    pub kind: Kind,
    pub connected: bool,
    pub default: bool,
    pub channels: u16,
    /// Equalizer APO sits on this device.
    pub attached: bool,
    /// The maker's own effect that shapes this device now (empty when there is none).
    pub maker_fx: String,
}

pub fn text(v: &RegValue) -> Vec<String> {
    match v.vtype {
        RegType::REG_SZ | RegType::REG_EXPAND_SZ | RegType::REG_MULTI_SZ => {
            let u: Vec<u16> = v.bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            String::from_utf16_lossy(&u).split('\0').filter(|s| !s.is_empty()).map(str::to_string).collect()
        }
        _ => vec![],
    }
}
fn first(k: &RegKey, name: &str) -> String { k.get_raw_value(name).ok().and_then(|v| text(&v).into_iter().next()).unwrap_or_default() }
fn dword(k: &RegKey, name: &str) -> Option<u32> { k.get_value(name).ok() }

/// Windows knows Equalizer APO's effects and lets them run. Without either, a connected device plays as if nothing was there.
pub fn engine_registered() -> bool {
    let known = EAPO.iter().all(|c| RegKey::predef(HKEY_CLASSES_ROOT).open_subkey(format!(r"CLSID\{c}\InprocServer32")).is_ok() && RegKey::predef(HKEY_CLASSES_ROOT).open_subkey(format!(r"AudioEngine\AudioProcessingObjects\{c}")).is_ok());
    let allowed = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Audio").ok().and_then(|k| k.get_value::<u32, _>("DisableProtectedAudioDG").ok()) == Some(1);
    known && allowed
}

fn effect_name(clsid: &str) -> String {
    let raw: String = RegKey::predef(HKEY_CLASSES_ROOT).open_subkey(format!(r"CLSID\{{{clsid}}}")).and_then(|k| k.get_value("")).unwrap_or_default();
    let low = raw.to_lowercase();
    for (k, v) in [("rtk", "Realtek effects"), ("realtek", "Realtek effects"), ("nahimic", "Nahimic"), ("dax", "Dolby (built in)"), ("dolby", "Dolby (built in)"), ("dts", "DTS"), ("waves", "Waves MaxxAudio")] {
        if low.contains(k) { return v.into() }
    }
    "its own sound effects".into()
}

/// All playback devices that are connected or can come back (unplugged jacks), best first. Bluetooth call links are left out.
pub fn scan(en: &IMMDeviceEnumerator) -> Vec<Device> {
    let default = com::default_render(en).unwrap_or_default();
    let Ok(root) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(RENDER) else { return vec![] };
    let mut out: Vec<Device> = root.enum_keys().flatten().filter_map(|sub| {
        let k = root.open_subkey(&sub).ok()?;
        let state = dword(&k, "DeviceState")? & 0xF;
        if state != 1 && state != 8 && state != 4 { return None }
        let p = k.open_subkey("Properties").ok()?;
        let guid = sub.trim_matches(['{', '}']).to_lowercase();
        let (name, iface, bus) = (first(&p, NAME), first(&p, IFACE), first(&p, BUS).to_uppercase());
        if is_call_link(&name, &iface, &bus) { return None }
        let kind = kind(&name, &iface, dword(&p, FORM));
        if state == 4 && kind != Kind::Headphones { return None }
        let (mut attached, mut fx) = (false, vec![]);
        if let Ok(f) = k.open_subkey("FxProperties") {
            let off = dword(&f, "{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},5").or_else(|| dword(&p, "{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},5")) == Some(1);
            for slot in [1, 2, 5, 6, 7, 13, 14, 15] {
                for c in f.get_raw_value(format!("{FX},{slot}")).map(|v| text(&v)).unwrap_or_default() {
                    let c = c.to_lowercase();
                    if EAPO.iter().any(|e| e.eq_ignore_ascii_case(&c)) { attached = true }
                    else if !off && c.starts_with('{') && !WINDOWS_FX.contains(&c.trim_matches(['{', '}'])) { fx.push(effect_name(c.trim_matches(['{', '}']))) }
                }
            }
        }
        fx.sort_by_key(|n| n.starts_with("its own"));
        let channels = p.get_raw_value(FORMAT).ok().filter(|v| v.bytes.len() >= 12).map(|v| u16::from_le_bytes([v.bytes[10], v.bytes[11]])).unwrap_or(2);
        Some(Device { default: guid == default, guid, name: if kind == Kind::Cable { format!("{name} ({iface})") } else { friendly(&name, &iface) }, kind, connected: state == 1, channels, attached, maker_fx: fx.into_iter().next().unwrap_or_default() })
    }).collect();
    out.sort_by_key(|d| (!d.default, !d.connected, d.kind != Kind::Headphones, d.name.clone()));
    out
}

/// Windows Spatial sound (Dolby Atmos, DTS, Windows Sonic) is on for this device. Only ask for the default device.
pub fn spatial_on(en: &IMMDeviceEnumerator, guid: &str) -> bool {
    let Ok(d) = com::render_device(en, guid) else { return false };
    unsafe { d.Activate::<ISpatialAudioClient>(CLSCTX_ALL, None).and_then(|c| c.GetMaxDynamicObjectCount()).map(|n| n > 0).unwrap_or(false) }
}

pub fn is_call_link(name: &str, iface: &str, bus: &str) -> bool {
    let t = format!("{name} {iface}").to_lowercase();
    t.contains("hands-free") || t.contains("handsfree") || (bus.contains("BTH") && name.eq_ignore_ascii_case("headset"))
}

fn kind(name: &str, iface: &str, form: Option<u32>) -> Kind {
    let t = format!("{name} {iface}").to_lowercase();
    if t.contains("cable") || t.contains("vb-audio") || t.contains("virtual") || t.contains("voicemeeter") { return Kind::Cable }
    if ["headphone", "headset", "tai nghe", "earphone", "earbud", "airpods", "buds"].iter().any(|w| t.contains(w)) || matches!(form, Some(3 | 5)) { return Kind::Headphones }
    if form == Some(1) || ["speaker", "loa"].iter().any(|w| t.contains(w)) { return Kind::Speakers }
    Kind::Other
}

fn friendly(name: &str, iface: &str) -> String {
    // "2- UGREEN Studio Pro Stereo" -> "UGREEN Studio Pro"
    let mut s = iface.trim();
    if let Some((n, rest)) = s.split_once("- ") { if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) { s = rest } }
    let s = s.strip_suffix(" Stereo").unwrap_or(s).trim();
    let generic = ["realtek", "high definition audio", "usb audio", "intel", "amd", "nvidia", "bluetooth"].iter().any(|g| s.to_lowercase().contains(g));
    if s.is_empty() { name.into() } else if generic { format!("{name} ({s})") } else { s.into() }
}

/// The stereo side of VB-CABLE, which can be switched to 7.1. Newer versions add a second device, "CABLE In 16 Ch".
pub fn cable(devices: &[Device]) -> Option<&Device> {
    let all = || devices.iter().filter(|d| d.kind == Kind::Cable && d.name.contains("VB-Audio Virtual Cable"));
    all().find(|d| d.name.starts_with("CABLE Input")).or_else(|| all().find(|d| !d.name.to_lowercase().contains("16 ch")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_stereo_cable() {
        let d = |name: &str| Device { guid: name.into(), name: name.into(), kind: Kind::Cable, connected: true, default: false, channels: 2, attached: false, maker_fx: String::new() };
        let all = [d("CABLE In 16 Ch (VB-Audio Virtual Cable)"), d("CABLE Input (VB-Audio Virtual Cable)"), d("Hi-Fi Cable Input (VB-Audio Hi-Fi Cable)")];
        assert_eq!(cable(&all).unwrap().guid, all[1].guid);
        assert!(cable(&all[2..]).is_none());
    }

    #[test]
    fn names_people_recognise() {
        assert_eq!(friendly("Headphones", "2- UGREEN Studio Pro Stereo"), "UGREEN Studio Pro");
        assert_eq!(friendly("Speakers", "Realtek(R) Audio"), "Speakers (Realtek(R) Audio)");
    }

    #[test]
    fn call_links_are_recognised() {
        assert!(is_call_link("Headset", "UGREEN Studio Pro", "BTHHFENUM"));
        assert!(is_call_link("Headset", "UGREEN Hands-Free AG Audio", ""));
        assert!(!is_call_link("Headset", "HyperX Cloud", "USB"));
        assert!(!is_call_link("Headphones", "UGREEN Studio Pro", "BTHENUM"));
    }

    #[test]
    fn kinds() {
        assert_eq!(kind("CABLE Input", "VB-Audio Virtual Cable", Some(1)), Kind::Cable);
        assert_eq!(kind("Tai nghe", "UGREEN", None), Kind::Headphones);
        assert_eq!(kind("Speakers", "Realtek(R) Audio", Some(1)), Kind::Speakers);
    }
}
