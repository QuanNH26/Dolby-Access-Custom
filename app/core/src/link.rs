//! How 7.1 sound gets from the sound engine to the app. A small plug-in (`app/link`) at the end of the virtual cable's Equalizer APO
//! chain puts what it plays into shared memory; the app takes it from there and plays it on the headphones.
//!
//! Windows' own ways to read a device's sound (recording it, or "loopback" of its playback side) are microphone access for
//! security tools such as Kaspersky. Nothing in the app uses them.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::{Acquire, Relaxed, Release}};
use windows::core::{w, Error, Result, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::System::Memory::*;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::{CreateEventW, OpenEventW, SetEvent, WaitForSingleObject, SYNCHRONIZATION_SYNCHRONIZE};

/// L R C LFE BL BR SL SR
pub const CHANNELS: usize = 8;
/// About a third of a second.
const FRAMES: usize = 1 << 14;
const NAME: PCWSTR = w!("Global\\VellotoneLink");
const READY: PCWSTR = w!("Global\\VellotoneLinkReady");
/// Windows Audio writes, people on this PC may read and wait.
const WHO_MEMORY: PCWSTR = w!("D:(A;;GA;;;SY)(A;;GA;;;LS)(A;;GA;;;BA)(A;;GR;;;BU)");
const WHO_EVENT: PCWSTR = w!("D:(A;;GA;;;SY)(A;;GA;;;LS)(A;;GA;;;BA)(A;;0x00100000;;;BU)");

#[repr(C)]
struct Shared {
    rate: AtomicU32,
    _pad: AtomicU32,
    /// Number for the next plug-in instance, the instance that writes at the moment, and when it last did (ms).
    next: AtomicU64,
    owner: AtomicU64,
    beat: AtomicU64,
    /// Frames written since the beginning.
    written: AtomicU64,
    data: [AtomicU32; FRAMES * CHANNELS],
}

struct Link { memory: HANDLE, view: MEMORY_MAPPED_VIEW_ADDRESS, ready: HANDLE }
unsafe impl Send for Link {}
impl Link {
    fn map(memory: HANDLE, access: FILE_MAP, ready: Result<HANDLE>) -> Result<Self> {
        unsafe {
            let ready = ready.inspect_err(|_| { let _ = CloseHandle(memory); })?;
            let view = MapViewOfFile(memory, access, 0, 0, size_of::<Shared>());
            if view.Value.is_null() { let e = Error::from_thread(); let _ = CloseHandle(memory); let _ = CloseHandle(ready); return Err(e) }
            Ok(Self { memory, view, ready })
        }
    }
    fn shared(&self) -> &Shared { unsafe { &*(self.view.Value as *const Shared) } }
}
impl Drop for Link { fn drop(&mut self) { unsafe { let _ = UnmapViewOfFile(self.view); let _ = CloseHandle(self.memory); let _ = CloseHandle(self.ready); } } }

/// The plug-in's end, inside Windows Audio. `write` runs on its real-time thread: it never waits and never allocates.
pub struct Writer { link: Link, id: u64 }

impl Writer {
    pub fn open() -> Result<Self> {
        unsafe {
            let with = |sddl: PCWSTR| -> Result<SECURITY_ATTRIBUTES> {
                let mut sd = PSECURITY_DESCRIPTOR::default();
                ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl, SDDL_REVISION_1, &mut sd, None)?;
                Ok(SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.0, bInheritHandle: false.into() })
            };
            let (a, b) = (with(WHO_MEMORY)?, with(WHO_EVENT)?);
            let memory = CreateFileMappingW(INVALID_HANDLE_VALUE, Some(&a), PAGE_READWRITE, 0, size_of::<Shared>() as u32, NAME);
            let ready = CreateEventW(Some(&b), false, false, READY);
            for s in [a, b] { windows::Win32::Foundation::LocalFree(Some(windows::Win32::Foundation::HLOCAL(s.lpSecurityDescriptor))); }
            let memory = match memory { Ok(m) => m, Err(e) => { if let Ok(r) = ready { let _ = CloseHandle(r); } return Err(e) } };
            let link = Link::map(memory, FILE_MAP_ALL_ACCESS, ready)?;
            let id = link.shared().next.fetch_add(1, Relaxed) + 1;
            Ok(Self { link, id })
        }
    }

    /// `ch` are the channels of `frames` samples each.
    pub fn write(&self, ch: &[&[f32]; CHANNELS], frames: usize, rate: u32) {
        let (s, now) = (self.link.shared(), unsafe { GetTickCount64() });
        // after a change of mode the old and the new chain run side by side for a moment: only the newer one may write
        if s.owner.load(Relaxed) > self.id && now.saturating_sub(s.beat.load(Relaxed)) < 200 { return }
        s.owner.store(self.id, Relaxed);
        s.beat.store(now, Relaxed);
        s.rate.store(rate, Relaxed);
        let at = s.written.load(Relaxed);
        for (c, samples) in ch.iter().enumerate() {
            for (i, v) in samples.iter().take(frames).enumerate() { s.data[(at as usize + i) % FRAMES * CHANNELS + c].store(v.to_bits(), Relaxed) }
        }
        s.written.store(at + frames as u64, Release);
        unsafe { let _ = SetEvent(self.link.ready); }
    }
}

/// The app's end. It can only read.
pub struct Reader { link: Link, at: u64 }

impl Reader {
    /// Fails until something plays to the virtual cable for the first time.
    pub fn open() -> Result<Self> {
        unsafe {
            let memory = OpenFileMappingW(FILE_MAP_READ.0, false, NAME)?;
            let link = Link::map(memory, FILE_MAP_READ, OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, READY))?;
            let at = link.shared().written.load(Acquire);
            Ok(Self { link, at })
        }
    }

    pub fn rate(&self) -> u32 { self.link.shared().rate.load(Relaxed) }
    pub fn wait(&self, ms: u32) { unsafe { WaitForSingleObject(self.link.ready, ms); } }

    /// Fills `buf` with what is new, channel by channel for every frame; returns the number of frames.
    pub fn read(&mut self, buf: &mut Vec<f32>) -> usize {
        let s = self.link.shared();
        let end = s.written.load(Acquire);
        if end < self.at || end - self.at > FRAMES as u64 / 2 { self.at = end.saturating_sub(self.rate() as u64 / 50) }     // held up for too long: go on with the newest
        let n = (end - self.at) as usize;
        buf.clear();
        for i in 0..n { let f = (self.at as usize + i) % FRAMES * CHANNELS; buf.extend(s.data[f..f + CHANNELS].iter().map(|v| f32::from_bits(v.load(Relaxed)))) }
        self.at = end;
        n
    }
}
