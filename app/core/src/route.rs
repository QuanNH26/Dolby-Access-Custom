//! Which apps play in 7.1: the same per-app output choice as Windows' own "Volume mixer" page. Windows has no documented call for
//! it; if this one ever stops working the app sends people to that page instead.

use crate::com;
use serde::Serialize;
use std::collections::BTreeMap;
use windows::core::{interface, IUnknown, IUnknown_Vtbl, Interface, HRESULT, HSTRING, PWSTR};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Media::Audio::{eConsole, eMultimedia, eRender, AudioSessionStateExpired, EDataFlow, ERole, IAudioSessionControl2, IAudioSessionManager2};
use windows::Win32::System::Com::CLSCTX_ALL;
use windows::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::System::WinRT::RoGetActivationFactory;

macro_rules! policy {
    ($name:ident, $iid:literal) => {
        #[interface($iid)]
        unsafe trait $name: IUnknown {
            fn iids(&self) -> HRESULT; fn class_name(&self) -> HRESULT; fn trust(&self) -> HRESULT;   // IInspectable
            fn r01(&self) -> HRESULT; fn r02(&self) -> HRESULT; fn r03(&self) -> HRESULT; fn r04(&self) -> HRESULT; fn r05(&self) -> HRESULT;
            fn r06(&self) -> HRESULT; fn r07(&self) -> HRESULT; fn r08(&self) -> HRESULT; fn r09(&self) -> HRESULT; fn r10(&self) -> HRESULT;
            fn r11(&self) -> HRESULT; fn r12(&self) -> HRESULT; fn r13(&self) -> HRESULT; fn r14(&self) -> HRESULT; fn r15(&self) -> HRESULT;
            fn r16(&self) -> HRESULT; fn r17(&self) -> HRESULT; fn r18(&self) -> HRESULT; fn r19(&self) -> HRESULT;
            fn set_endpoint(&self, pid: u32, flow: EDataFlow, role: ERole, id: *mut core::ffi::c_void) -> HRESULT;
            fn get_endpoint(&self, pid: u32, flow: EDataFlow, role: ERole, id: *mut *mut core::ffi::c_void) -> HRESULT;
        }
    };
}
policy!(IPolicyNew, "ab3d4648-e242-459f-b02f-541c70306324");   // Windows 10 21H2 and later
policy!(IPolicyOld, "2a59116d-6c4f-45e0-a74f-707e3fef9258");

enum Policy { New(IPolicyNew), Old(IPolicyOld) }

impl Policy {
    fn get() -> Option<Self> {
        let class = HSTRING::from("Windows.Media.Internal.AudioPolicyConfig");
        unsafe {
            if let Ok(p) = RoGetActivationFactory::<IPolicyNew>(&class) { return Some(Policy::New(p)) }
            RoGetActivationFactory::<IPolicyOld>(&class).ok().map(Policy::Old)
        }
    }
    fn set(&self, pid: u32, id: &HSTRING) -> HRESULT {
        // an empty HSTRING is a null pointer, which means "follow the default device"
        let raw: *mut core::ffi::c_void = unsafe { std::mem::transmute_copy(id) };
        let mut hr = HRESULT(0);
        for role in [eConsole, eMultimedia] {
            let r = unsafe { match self { Policy::New(p) => p.set_endpoint(pid, eRender, role, raw), Policy::Old(p) => p.set_endpoint(pid, eRender, role, raw) } };
            if r.is_err() { hr = r }
        }
        hr
    }
    fn current(&self, pid: u32) -> String {
        let mut raw = std::ptr::null_mut();
        let r = unsafe { match self { Policy::New(p) => p.get_endpoint(pid, eRender, eMultimedia, &mut raw), Policy::Old(p) => p.get_endpoint(pid, eRender, eMultimedia, &mut raw) } };
        if r.is_err() { return String::new() }
        let h: HSTRING = unsafe { std::mem::transmute(raw) };
        h.to_string().to_lowercase()
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct App {
    pub exe: String,
    pub name: String,
    pub surround: bool,
    #[serde(skip)]
    pub pids: Vec<u32>,
}

fn exe_of(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut buf, mut n) = ([0u16; 1024], 1024u32);
        let mut code = 0;
        let running = GetExitCodeProcess(h, &mut code).is_ok() && code == 259;       // Windows keeps the name of closed programs for a while
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n);
        let _ = CloseHandle(h);
        ok.ok()?;
        if !running { return None }
        Some(String::from_utf16_lossy(&buf[..n as usize]))
    }
}

fn title(exe: &str) -> String {
    let stem = exe.rsplit('\\').next().unwrap_or(exe).trim_end_matches(".exe").trim_end_matches(".EXE");
    let known = [("chrome", "Chrome"), ("msedge", "Edge"), ("firefox", "Firefox"), ("vlc", "VLC"), ("mpc-hc64", "MPC-HC"), ("mpc-be64", "MPC-BE"),
        ("potplayermini64", "PotPlayer"), ("spotify", "Spotify"), ("steam", "Steam"), ("discord", "Discord")];
    if let Some((_, n)) = known.iter().find(|(k, _)| k.eq_ignore_ascii_case(stem)) { return n.to_string() }
    let mut c = stem.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// Apps that have sound open right now, on any connected playback device except call links (`devices` comes from `devices::scan`).
pub fn apps(devices: &[String], cable: &str) -> Vec<App> {
    let mut found: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    let Ok(en) = com::enumerator() else { return vec![] };
    for guid in devices {
        let _ = (|| -> windows::core::Result<()> {
            unsafe {
                let list = com::render_device(&en, guid)?.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?.GetSessionEnumerator()?;
                for i in 0..list.GetCount()? {
                    let s: IAudioSessionControl2 = list.GetSession(i)?.cast()?;
                    let pid = s.GetProcessId().unwrap_or(0);
                    if pid == 0 || pid == std::process::id() || s.IsSystemSoundsSession() == HRESULT(0) || s.GetState().is_ok_and(|s| s == AudioSessionStateExpired) { continue }
                    if let Some(exe) = exe_of(pid) { let v = found.entry(exe).or_default(); if !v.contains(&pid) { v.push(pid) } }
                }
            }
            Ok(())
        })();
    }
    let policy = Policy::get();
    found.into_iter().filter(|(exe, _)| !exe.to_lowercase().contains(r"\windows\")).map(|(exe, pids)| App {
        name: title(&exe), surround: policy.as_ref().is_some_and(|p| pids.iter().any(|pid| p.current(*pid).contains(cable))), exe, pids,
    }).collect()
}

/// Sends an app to the cable, or back to the default device with `None`. Windows remembers it per app.
pub fn send(app: &App, cable: Option<&str>) -> bool {
    let Some(p) = Policy::get() else { return false };
    let id = cable.map(|g| HSTRING::from(format!(r"\\?\SWD#MMDEVAPI#{{0.0.0.00000000}}.{{{g}}}#{{e6327cad-dcec-4949-ae8a-991e976a79d2}}"))).unwrap_or_default();
    let mut ok = false;
    for pid in &app.pids { ok |= p.set(*pid, &id).is_ok() }
    ok
}
