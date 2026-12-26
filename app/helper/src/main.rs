//! vellotone-helper.exe - the only part of Vellotone that runs with administrator rights, and only while it has something to do.
//!
//!   setup    <device|none> <ticket>   Equalizer APO, plug-ins, configuration, the approved task below, then attach the device
//!   attach   <device> <ticket>        put Equalizer APO on a playback device
//!   detach   <device> <ticket>        give a playback device its own effects back
//!   surround <zip-folder-word> <ticket>  install VB-CABLE (downloaded by the app, checked here) and make it a 7.1 device
//!   cleanup  <ticket>                 undo everything (uninstall)
//!   task     "<attach|detach> <device> <ticket>"   from the scheduled task; see vellotone_core::protocol
//!
//! Progress and the result go to helper.json in Program Files\Vellotone, a folder only administrators can write to.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod attach;
#[cfg(windows)]
mod setup;
#[cfg(windows)]
mod sys;

#[cfg(windows)]
fn main() {
    use vellotone_core::{protocol::{parse_task, TaskRequest}, render::is_guid};
    vellotone_core::com::init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let num = |s: &str| s.parse::<u64>().ok();
    let ok = match a.as_slice() {
        ["setup", d, t] if (*d == "none" || is_guid(d)) && num(t).is_some() => sys::run(num(t).unwrap(), |r| setup::setup(r, (*d != "none").then_some(*d))),
        ["attach", d, t] if is_guid(d) && num(t).is_some() => sys::run(num(t).unwrap(), |r| setup::attach_device(r, d)),
        ["detach", d, t] if is_guid(d) && num(t).is_some() => sys::run(num(t).unwrap(), |r| setup::detach_device(r, d)),
        ["surround", t] if num(t).is_some() => sys::run(num(t).unwrap(), setup::surround),
        ["cleanup", t] if num(t).is_some() => sys::run(num(t).unwrap(), setup::cleanup),
        ["task", rest @ ..] => match parse_task(&rest.join(" ")) {
            Some((TaskRequest::Attach(d), t)) => sys::run(t, |r| setup::attach_device(r, &d)),
            Some((TaskRequest::Detach(d), t)) => sys::run(t, |r| setup::detach_device(r, &d)),
            None => false,
        },
        _ => false,
    };
    std::process::exit(if ok { 0 } else { 1 });
}

#[cfg(not(windows))]
fn main() {}
