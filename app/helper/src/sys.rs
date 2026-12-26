//! Windows chores: progress report, running programs, services, checked copies.

use sha2::{Digest, Sha256};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use vellotone_core::{paths, protocol::Report};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::System::Services::*;

pub type Res<T = ()> = Result<T, String>;
pub const NO_WINDOW: u32 = 0x0800_0000;

pub fn say<E: std::fmt::Display>(what: &str) -> impl FnOnce(E) -> String + '_ { move |e| format!("{what}: {e}") }

pub struct Progress(Report);

impl Progress {
    /// What the user reads while this runs.
    pub fn step(&mut self, percent: u8, text: &str) { self.0.step = text.into(); self.0.percent = percent; self.note(text) }
    /// For the activity log only.
    pub fn note(&mut self, text: &str) { self.0.log.push(text.into()); self.save() }
    fn save(&self) {
        let (p, t) = (paths::report(), paths::report().with_extension("tmp"));
        if serde_json::to_vec(&self.0).is_ok_and(|b| std::fs::write(&t, b).is_ok()) {
            for _ in 0..20 { if std::fs::rename(&t, &p).is_ok() { break } std::thread::sleep(Duration::from_millis(25)) }   // the app may be reading it
        }
    }
}

pub fn run(ticket: u64, work: impl FnOnce(&mut Progress) -> Res) -> bool {
    let mut p = Progress(Report { ticket, ..Default::default() });
    if std::fs::create_dir_all(paths::helper_dir()).is_err() { return false }
    p.save();
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&mut p))).unwrap_or_else(|_| Err("The setup helper ran into a problem.".into()));
    p.0.done = true;
    p.0.ok = r.is_ok();
    if let Err(e) = r { p.0.error = e.clone(); p.0.log.push(e) } else { p.0.percent = 100 }
    p.save();
    p.0.ok
}

pub fn system(exe: &str) -> PathBuf { PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join("System32").join(exe) }

pub fn command(exe: impl AsRef<Path>, args: &[&str]) -> Command {
    let mut c = Command::new(exe.as_ref());
    c.args(args).creation_flags(NO_WINDOW);
    c
}
/// Runs a program to its end without a window; its output comes back for the log.
pub fn quiet(exe: impl AsRef<Path>, args: &[&str]) -> Res<String> {
    let name = exe.as_ref().file_name().unwrap_or_default().to_string_lossy().into_owned();
    let o = command(exe, args).output().map_err(say(&name))?;
    let text = String::from_utf8_lossy(&o.stdout).trim().to_string() + String::from_utf8_lossy(&o.stderr).trim();
    if o.status.success() { Ok(text) } else { Err(format!("{name} ended with code {}: {text}", o.status.code().unwrap_or(-1))) }
}

include!(concat!(env!("OUT_DIR"), "/files.rs"));

pub fn sha(p: &Path) -> Option<String> { std::fs::read(p).ok().map(|b| Sha256::digest(b).iter().map(|b| format!("{b:02x}")).collect()) }

/// Copies `from` to `to`, a place only administrators can write to, and only then compares it with the expected content.
pub fn checked_copy(from: &Path, to: &Path, hash: &str) -> Res {
    if let Some(d) = to.parent() { std::fs::create_dir_all(d).map_err(say("Could not create a folder"))? }
    let name = to.file_name().unwrap_or_default().to_string_lossy().into_owned();
    std::fs::copy(from, to).map_err(say(&format!("Could not copy {name}")))?;
    if sha(to).as_deref() == Some(hash) { return Ok(()) }
    let _ = std::fs::remove_file(to);
    Err(format!("{name} is damaged. Download Vellotone again and reinstall it."))
}

/// Copies a file that ships with the app; the ones next to this exe are looked up in `sound`.
pub fn shipped(name: &str, to: &Path) -> Res {
    let hash = FILES.iter().find(|f| f.0 == name).map(|f| f.1).ok_or(format!("{name} is not part of this version"))?;
    let from = std::env::current_exe().map_err(say("Own folder"))?.with_file_name("sound").join(name);
    checked_copy(&from, to, hash)
}
pub fn same_as_shipped(name: &str, at: &Path) -> bool { FILES.iter().find(|f| f.0 == name).is_some_and(|f| sha(at).as_deref() == Some(f.1)) }

struct Service(SC_HANDLE);
impl Drop for Service { fn drop(&mut self) { unsafe { let _ = CloseServiceHandle(self.0); } } }

impl Service {
    fn open(scm: &Service, name: &str) -> windows::core::Result<Self> {
        unsafe { OpenServiceW(scm.0, &HSTRING::from(name), SERVICE_QUERY_STATUS | SERVICE_START | SERVICE_STOP | SERVICE_ENUMERATE_DEPENDENTS).map(Service) }
    }
    fn state(&self) -> SERVICE_STATUS_CURRENT_STATE {
        let mut s = SERVICE_STATUS::default();
        unsafe { let _ = QueryServiceStatus(self.0, &mut s); }
        s.dwCurrentState
    }
    fn wait(&self, want: SERVICE_STATUS_CURRENT_STATE, secs: u64) -> bool {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(secs) { if self.state() == want { return true } std::thread::sleep(Duration::from_millis(100)) }
        false
    }
}

/// Stops Windows Audio, does `work`, starts it again: device changes and plug-ins that were in use take effect without a reboot.
pub fn with_audio_stopped<T>(work: impl FnOnce() -> Res<T>) -> Res<T> {
    let scm = Service(unsafe { OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT) }.map_err(say("Windows services"))?);
    let audio = Service::open(&scm, "Audiosrv").map_err(say("Windows Audio"))?;
    let mut dependents: Vec<String> = vec![];
    let mut s = SERVICE_STATUS::default();
    unsafe {
        let (mut need, mut count) = (0, 0);
        let _ = EnumDependentServicesW(audio.0, SERVICE_ACTIVE, None, 0, &mut need, &mut count);
        if need > 0 {
            let mut buf = vec![0u64; need as usize / 8 + 1];
            if EnumDependentServicesW(audio.0, SERVICE_ACTIVE, Some(buf.as_mut_ptr() as _), need, &mut need, &mut count).is_ok() {
                for e in std::slice::from_raw_parts(buf.as_ptr() as *const ENUM_SERVICE_STATUSW, count as usize) { dependents.push(e.lpServiceName.to_string().unwrap_or_default()) }
            }
        }
        for d in &dependents { if let Ok(d) = Service::open(&scm, d) { let _ = ControlService(d.0, SERVICE_CONTROL_STOP, &mut s); d.wait(SERVICE_STOPPED, 10); } }
        let _ = ControlService(audio.0, SERVICE_CONTROL_STOP, &mut s);
    }
    audio.wait(SERVICE_STOPPED, 15);
    // audiodg.exe outlives the service for a while and keeps plug-ins loaded; Windows starts a new one by itself
    let _ = quiet(system("taskkill.exe"), &["/f", "/im", "audiodg.exe"]);
    std::thread::sleep(Duration::from_millis(300));
    let r = work();
    let mut up = false;
    for _ in 0..3 {
        unsafe { let _ = StartServiceW(audio.0, None); }
        up = audio.wait(SERVICE_RUNNING, 10);
        if up { break }
    }
    for d in dependents.iter().rev() { if let Ok(d) = Service::open(&scm, d) { unsafe { let _ = StartServiceW(d.0, None); } } }
    if !up { return Err("Windows Audio did not start again. Restart the PC to get sound back.".into()) }
    r
}
