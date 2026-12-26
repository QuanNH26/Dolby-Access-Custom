//! VellotoneLink.dll: a VST 2 plug-in without settings or window. Equalizer APO runs it on the virtual cable; it lets the sound pass
//! unchanged and hands a copy to the app (see `vellotone_core::link`). Outside Windows Audio it does nothing.
#![cfg(windows)]
#![allow(clippy::missing_safety_doc)]

use std::ffi::{c_char, c_void};
use vellotone_core::link::{Writer, CHANNELS};

type Dispatcher = unsafe extern "C" fn(*mut Effect, i32, i32, isize, *mut c_void, f32) -> isize;
type Process = unsafe extern "C" fn(*mut Effect, *const *const f32, *const *mut f32, i32);

/// AEffect of the VST 2 interface.
#[repr(C)]
pub struct Effect {
    magic: i32,
    dispatcher: Dispatcher,
    process: Process,
    set_parameter: unsafe extern "C" fn(*mut Effect, i32, f32),
    get_parameter: unsafe extern "C" fn(*mut Effect, i32) -> f32,
    programs: i32, parameters: i32, inputs: i32, outputs: i32, flags: i32,
    reserved: [isize; 2],
    delay: i32, qualities: [i32; 2], ratio: f32,
    object: *mut Plugin,
    user: *mut c_void,
    id: i32, version: i32,
    process_replacing: Process,
    process_double: Option<Process>,
    future: [c_char; 56],
}

struct Plugin { effect: Effect, writer: Option<Writer>, rate: u32 }

const CLOSE: i32 = 1;
const SET_RATE: i32 = 10;
const CATEGORY: i32 = 35;
const NAMES: [i32; 3] = [45, 47, 48];
const VERSION: i32 = 58;

unsafe extern "C" fn dispatcher(e: *mut Effect, op: i32, _: i32, _: isize, p: *mut c_void, value: f32) -> isize {
    match op {
        CLOSE => { drop(Box::from_raw((*e).object)); 1 }
        SET_RATE => { if value > 0.0 { (*(*e).object).rate = value as u32 } 1 }
        CATEGORY => 1,
        n if NAMES.contains(&n) && !p.is_null() => { let t = b"VellotoneLink\0"; std::ptr::copy_nonoverlapping(t.as_ptr(), p as *mut u8, t.len()); 1 }
        VERSION => 2400,
        _ => 0,
    }
}

unsafe extern "C" fn process(e: *mut Effect, input: *const *const f32, output: *const *mut f32, frames: i32) {
    let n = frames.max(0) as usize;
    let me = &*(*e).object;
    let ch: [&[f32]; CHANNELS] = std::array::from_fn(|c| std::slice::from_raw_parts(*input.add(c), n));
    if let Some(w) = &me.writer { w.write(&ch, n, me.rate) }
    for (c, s) in ch.iter().enumerate() { std::ptr::copy(s.as_ptr(), *output.add(c), n) }
}

unsafe extern "C" fn set_parameter(_: *mut Effect, _: i32, _: f32) {}
unsafe extern "C" fn get_parameter(_: *mut Effect, _: i32) -> f32 { 0.0 }

fn in_windows_audio() -> bool { std::env::current_exe().is_ok_and(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("audiodg.exe"))) }

#[no_mangle]
pub unsafe extern "C" fn VSTPluginMain(_host: *const c_void) -> *mut Effect {
    let effect = Effect {
        magic: 0x5673_7450, dispatcher, process, set_parameter, get_parameter,       // "VstP"
        programs: 1, parameters: 0, inputs: CHANNELS as i32, outputs: CHANNELS as i32, flags: 1 << 4,       // can replace
        reserved: [0; 2], delay: 0, qualities: [0; 2], ratio: 1.0, object: std::ptr::null_mut(), user: std::ptr::null_mut(),
        id: i32::from_be_bytes(*b"VlLk"), version: 100, process_replacing: process, process_double: None, future: [0; 56],
    };
    let p = Box::into_raw(Box::new(Plugin { effect, writer: if in_windows_audio() { Writer::open().ok() } else { None }, rate: 48000 }));
    (*p).effect.object = p;
    &mut (*p).effect
}
