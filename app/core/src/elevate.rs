//! Asks the elevated helper to do something and follows its progress.

use crate::protocol::{Report, TASK_NAME};
use crate::{com, paths};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::core::{Interface, BSTR, HSTRING};
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::TaskScheduler::{ITaskService, TaskScheduler, TASK_STATE_DISABLED};
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

pub fn ticket() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(1) }

fn read(ticket: u64) -> Option<Report> {
    let r: Report = serde_json::from_slice(&std::fs::read(paths::report()).ok()?).ok()?;
    (r.ticket == ticket).then_some(r)
}

#[derive(Debug)]
pub enum Failure { Declined, Message(String) }

/// Runs the helper through the Windows permission prompt. `args` are plain words without spaces or quotes.
pub fn prompt(helper: &Path, args: &[&str], ticket: u64, mut progress: impl FnMut(&Report)) -> Result<Report, Failure> {
    com::init();
    let params = HSTRING::from(args.join(" ") + &format!(" {ticket}"));
    let (verb, file) = (HSTRING::from("runas"), HSTRING::from(helper.as_os_str()));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: windows::core::PCWSTR(verb.as_ptr()), lpFile: windows::core::PCWSTR(file.as_ptr()), lpParameters: windows::core::PCWSTR(params.as_ptr()),
        nShow: SW_HIDE.0, ..Default::default()
    };
    if let Err(e) = unsafe { ShellExecuteExW(&mut info) } {
        return Err(if e.code() == ERROR_CANCELLED.to_hresult() { Failure::Declined } else { Failure::Message(e.message()) });
    }
    let process = info.hProcess;
    let mut last = String::new();
    loop {
        let ended = unsafe { WaitForSingleObject(process, 200) }.0 == 0;
        if let Some(r) = read(ticket) {
            if r.step != last { last = r.step.clone(); progress(&r) }
            if r.done { unsafe { let _ = CloseHandle(process); } return finish(r) }
        }
        if ended {
            let mut code = 0;
            unsafe { let _ = GetExitCodeProcess(process, &mut code); let _ = CloseHandle(process); }
            return Err(Failure::Message(format!("The setup helper stopped early (code {code}).")));
        }
    }
}

/// Runs "attach" or "detach" through the scheduled task set up earlier: no prompt. None when that task is not there.
pub fn silent(action: &str, guid: &str) -> Option<Result<Report, Failure>> {
    com::init();
    let t = ticket();
    unsafe {
        let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_ALL).ok()?;
        s.Connect(&VARIANT::default(), &VARIANT::default(), &VARIANT::default(), &VARIANT::default()).ok()?;
        let task = s.GetFolder(&BSTR::from("\\")).ok()?.GetTask(&BSTR::from(TASK_NAME)).ok()?;
        if task.State().ok()? == TASK_STATE_DISABLED { return None }
        task.Run(&VARIANT::from(BSTR::from(format!("{action} {guid} {t}")))).ok()?.cast::<windows::core::IUnknown>().ok()?;
    }
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(150));
        if let Some(r) = read(t) { if r.done { return Some(finish(r)) } }
        else if t0.elapsed() > Duration::from_secs(15) { return None }
    }
    Some(Err(Failure::Message("Windows took too long to answer.".into())))
}

fn finish(r: Report) -> Result<Report, Failure> { if r.ok { Ok(r) } else { Err(Failure::Message(r.error)) } }
