//! 7.1 playback: whatever apps send to the virtual cable ("CABLE Input") is played on the headphones, about 30 ms later.
//!
//! It reads the *playback* side of the cable (WASAPI loopback) and never opens a recording device. The recording side counts as a
//! microphone for Windows and for security tools, so reading that one would be reported as microphone use.
//!
//! Equalizer APO turns the 7.1 mix into headphone sound on channels 1 and 2 and leaves the others silent. Loopback is taken after
//! the SFX and MFX effect slots but before EFX, so on the cable Equalizer APO has to sit in MFX (the helper does that). While 7.1
//! is switched off the other channels still carry sound and are mixed down to plain stereo, so nothing goes missing.

use crate::{com, devices};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{Error, Result, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, E_FAIL, HANDLE};
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::WAVE_FORMAT_EXTENSIBLE;
use windows::Win32::Media::Multimedia::KSDATAFORMAT_SUBTYPE_IEEE_FLOAT;
use windows::Win32::System::Com::{CoTaskMemFree, CLSCTX_ALL};
use windows::Win32::System::Threading::{AvSetMmThreadCharacteristicsW, CreateEventW, WaitForSingleObject};
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

/// -100 dBFS: below this counts as silence.
const QUIET: f32 = 1e-5;
/// The headphone stream stops after this much silence, so Bluetooth headphones can sleep.
const IDLE: Duration = Duration::from_secs(5);
/// Plain stereo mix-down: L R C LFE BL BR SL SR.
const MIX_L: [f32; 8] = [1.0, 0.0, 0.707, 0.0, 0.707, 0.0, 0.707, 0.0];
const MIX_R: [f32; 8] = [0.0, 1.0, 0.707, 0.0, 0.0, 0.707, 0.0, 0.707];

fn fail(text: &str) -> Error { Error::new(E_FAIL, text) }

fn open(en: &IMMDeviceEnumerator, guid: &str) -> Result<IAudioClient> { unsafe { com::render_device(en, guid)?.Activate(CLSCTX_ALL, None) } }

/// Names come from the registry, so no device is opened just to look at it.
fn is_call_device(guid: &str) -> bool {
    let Ok(p) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(format!(r"{}\{{{guid}}}\Properties", devices::RENDER)) else { return true };
    let get = |n: &str| p.get_value::<String, _>(n).unwrap_or_default();
    devices::is_call_link(&get(devices::NAME), &get(devices::IFACE), &get(devices::BUS).to_uppercase())
}

struct Event(HANDLE);
impl Drop for Event { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.0); } } }

/// The cable: everything apps play to it, as float32 frames.
struct Source { client: IAudioClient, capture: IAudioCaptureClient, ready: Event, channels: usize, rate: u32, buf: Vec<f32> }

impl Source {
    fn open(en: &IMMDeviceEnumerator, guid: &str) -> Result<Self> {
        unsafe {
            let client = open(en, guid)?;
            let pf = client.GetMixFormat()?;
            let (channels, rate, bits) = ((*pf).nChannels as usize, (*pf).nSamplesPerSec, (*pf).wBitsPerSample);
            // 500 ms buffer, so nothing is lost when this thread is held up; it does not add latency
            let init = if bits == 32 { client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK, 5_000_000, 0, pf, None) } else { Err(fail("unexpected mix format")) };
            CoTaskMemFree(Some(pf as *const c_void));
            init?;
            let ready = Event(CreateEventW(None, false, false, PCWSTR::null())?);
            client.SetEventHandle(ready.0)?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Self { client, capture, ready, channels, rate, buf: vec![] })
        }
    }

    fn wait(&self, ms: u32) { unsafe { WaitForSingleObject(self.ready.0, ms); } }

    /// Fills `buf` with the next packet; None when there is none.
    fn read(&mut self) -> Result<Option<usize>> {
        unsafe {
            if self.capture.GetNextPacketSize()? == 0 { return Ok(None) }
            let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
            self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
            let n = frames as usize * self.channels;
            self.buf.clear();
            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() { self.buf.resize(n, 0.0) }
            else { self.buf.extend_from_slice(std::slice::from_raw_parts(data as *const f32, n)) }
            self.capture.ReleaseBuffer(frames)?;
            Ok(Some(frames as usize))
        }
    }
}
impl Drop for Source { fn drop(&mut self) { unsafe { let _ = self.client.Stop(); } } }

/// The headphones: opened at the first sound, stopped when the cable goes quiet.
struct Sink { client: IAudioClient, render: IAudioRenderClient, size: u32, lead: u32, running: bool }

impl Sink {
    fn open(en: &IMMDeviceEnumerator, guid: &str, rate: u32) -> Result<Self> {
        unsafe {
            let client = open(en, guid)?;
            let f = WAVEFORMATEXTENSIBLE {
                Format: WAVEFORMATEX { wFormatTag: WAVE_FORMAT_EXTENSIBLE as u16, nChannels: 2, nSamplesPerSec: rate, nAvgBytesPerSec: rate * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 22 },
                Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: 32 }, dwChannelMask: 3, SubFormat: KSDATAFORMAT_SUBTYPE_IEEE_FLOAT,
            };
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, 500_000, 0, &f as *const _ as *const WAVEFORMATEX, None)?;
            let size = client.GetBufferSize()?;
            Ok(Self { render: client.GetService()?, client, size, lead: (size / 2).min(rate / 50), running: false })
        }
    }

    fn put(&self, st: Option<&[f32]>, frames: u32) -> Result<()> {
        unsafe {
            let p = self.render.GetBuffer(frames)?;
            if let Some(st) = st { std::ptr::copy_nonoverlapping(st.as_ptr(), p as *mut f32, frames as usize * 2) }
            self.render.ReleaseBuffer(frames, if st.is_none() { AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 } else { 0 })
        }
    }

    fn write(&mut self, st: &[f32]) -> Result<()> {
        unsafe {
            let mut pad = self.client.GetCurrentPadding()?;
            if pad == 0 { self.put(None, self.lead)?; pad = self.lead }              // first packet or ran dry: build the lead up again
            let w = (st.len() as u32 / 2).min(self.size - pad);                       // drop what does not fit (the two clocks drift)
            if w > 0 { self.put(Some(&st[..w as usize * 2]), w)? }
            if !self.running { self.client.Start()?; self.running = true }
        }
        Ok(())
    }

    fn pause(&mut self) { if self.running { unsafe { let _ = self.client.Stop(); let _ = self.client.Reset(); } self.running = false } }
}
impl Drop for Sink { fn drop(&mut self) { unsafe { let _ = self.client.Stop(); } } }

/// Plays the cable until it is dropped.
pub struct Bridge { stop: Arc<AtomicBool>, thread: Option<std::thread::JoinHandle<()>>, status: Arc<Mutex<String>> }

impl Bridge {
    pub fn start(cable: String, log: impl Fn(&str) + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new(String::new()));
        let (s, st) = (stop.clone(), status.clone());
        let thread = std::thread::Builder::new().name("7.1 playback".into()).spawn(move || {
            com::init();
            unsafe { let mut i = 0; let _ = AvSetMmThreadCharacteristicsW(&HSTRING::from("Audio"), &mut i); }
            let say = |m: String| {
                let mut last = st.lock().unwrap();
                if *last != m { log(&m); *last = m }     // a retry loop must not fill the log
            };
            while !s.load(Ordering::Relaxed) {
                if let Err(e) = com::enumerator().and_then(|en| run(&en, &cable, &s, &say)) { say(format!("7.1 playback: {} (0x{:08X}), trying again", e.message(), e.code().0)) }
                for _ in 0..30 { if s.load(Ordering::Relaxed) { break } std::thread::sleep(Duration::from_millis(100)) }   // device lost or restarting
            }
        }).ok();
        Self { stop, thread, status }
    }
    pub fn status(&self) -> String { self.status.lock().unwrap().clone() }
}
impl Drop for Bridge {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() { let _ = t.join(); }
    }
}

fn run(en: &IMMDeviceEnumerator, cable: &str, stop: &AtomicBool, say: &dyn Fn(String)) -> Result<()> {
    let mut src = Source::open(en, cable)?;
    say(format!("7.1 playback ready, {} channels at {} Hz", src.channels, src.rate));
    let (mut sink, mut out): (Option<Sink>, String) = (None, String::new());
    let mut st: Vec<f32> = vec![];
    let (mut active, mut sound, mut checked) = (false, Instant::now(), None::<Instant>);
    while !stop.load(Ordering::Relaxed) {
        src.wait(if active { 10 } else { 200 });
        while let Some(frames) = src.read()? {
            let peak = mix(&src.buf, src.channels, frames, &mut st);
            if peak > QUIET { sound = Instant::now(); active = true }
            if !active { continue }
            if checked.map_or(true, |t| t.elapsed() > Duration::from_secs(1)) {    // follow the default device
                checked = Some(Instant::now());
                let d = com::default_render(en).ok_or_else(|| fail("no playback device"))?;
                if d != out { sink = None; out = d }
            }
            if sink.is_none() {
                // playing the cable into itself would feed back; a call device must never be opened
                if out == cable { say("7.1 playback: the virtual cable is the default device, choose your headphones instead".into()); continue }
                if is_call_device(&out) { say("7.1 playback: the default device is a call device, not used".into()); continue }
                sink = Some(Sink::open(en, &out, src.rate)?);
                say("7.1 playback: playing".into());
            }
            if let Some(s) = &mut sink { s.write(&st)? }
        }
        if active && sound.elapsed() > IDLE { active = false; if let Some(s) = &mut sink { s.pause() } }
    }
    Ok(())
}

/// Folds `channels` into stereo; returns the peak.
fn mix(buf: &[f32], channels: usize, frames: usize, st: &mut Vec<f32>) -> f32 {
    st.clear();
    let mut peak = 0f32;
    if channels == 0 { return 0.0 }
    for f in buf.chunks_exact(channels).take(frames) {
        let (mut l, mut r) = (f[0], if channels > 1 { f[1] } else { f[0] });
        for c in 2..channels.min(8) { l += f[c] * MIX_L[c]; r += f[c] * MIX_R[c] }
        st.push(l); st.push(r);
        peak = peak.max(l.abs()).max(r.abs());
    }
    peak
}

/// Level of every channel (dBFS) as read from a playback device for `seconds`. Used by "Check and repair" and the tests.
pub fn probe(guid: &str, seconds: f32) -> Result<Vec<f32>> {
    let en = com::enumerator()?;
    if is_call_device(guid) { return Err(fail("call device")) }
    let mut src = Source::open(&en, guid)?;
    let (mut sum, mut n, t0) = (vec![0f64; src.channels], 0usize, Instant::now());
    while t0.elapsed().as_secs_f32() < seconds {
        src.wait(100);
        while let Some(f) = src.read()? {
            n += f;
            for (i, v) in src.buf.iter().enumerate() { sum[i % src.channels] += (*v as f64) * (*v as f64) }
        }
    }
    Ok(sum.iter().map(|s| if n == 0 || *s <= 0.0 { -200.0 } else { (10.0 * (s / n as f64).log10()) as f32 }).collect())
}

/// Plays a quiet tone (or noise) on one channel of a device. Used by the tests.
pub fn play_test(guid: &str, channel: usize, freq: f32, level: f32, seconds: f32) -> Result<()> {
    let en = com::enumerator()?;
    if is_call_device(guid) { return Err(fail("call device")) }
    unsafe {
        let client = open(&en, guid)?;
        let pf = client.GetMixFormat()?;
        let (ch, rate) = ((*pf).nChannels as usize, (*pf).nSamplesPerSec);
        let init = client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 2_000_000, 0, pf, None);
        CoTaskMemFree(Some(pf as *const c_void));
        init?;
        let (size, render): (u32, IAudioRenderClient) = (client.GetBufferSize()?, client.GetService()?);
        let (mut t, t0) = (0u64, Instant::now());
        client.Start()?;
        while t0.elapsed().as_secs_f32() < seconds {
            let n = size - client.GetCurrentPadding()?;
            if n > 0 {
                let p = std::slice::from_raw_parts_mut(render.GetBuffer(n)? as *mut f32, n as usize * ch);
                for f in p.chunks_exact_mut(ch) {
                    let v = level * (t as f32 / rate as f32 * freq * std::f32::consts::TAU).sin();
                    for (i, s) in f.iter_mut().enumerate() { *s = if i == channel { v } else { 0.0 } }
                    t += 1;
                    if t >= rate as u64 * 1000 { t = 0 }
                }
                render.ReleaseBuffer(n, 0)?;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        client.Stop()
    }
}

/// Plays practically nothing (-120 dBFS) on a device and returns the average of its first channel, which is zero for every normal
/// sound. The helper lets the sound engine add a tiny constant there, to see whether the engine really works on this device.
pub fn offset(guid: &str) -> Result<f32> {
    if is_call_device(guid) { return Err(fail("call device")) }
    let en = com::enumerator()?;
    unsafe {
        let client = open(&en, guid)?;
        let pf = client.GetMixFormat()?;
        let (ch, bits) = ((*pf).nChannels as usize, (*pf).wBitsPerSample);
        let init = if bits == 32 { client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 20_000_000, 0, pf, None) } else { Err(fail("unexpected mix format")) };
        CoTaskMemFree(Some(pf as *const c_void));
        init?;
        let render: IAudioRenderClient = client.GetService()?;
        let n = client.GetBufferSize()?;
        for (i, v) in std::slice::from_raw_parts_mut(render.GetBuffer(n)? as *mut f32, n as usize * ch).iter_mut().enumerate() { *v = if i / ch % 2 == 0 { 1e-6 } else { -1e-6 } }
        render.ReleaseBuffer(n, 0)?;
        let mut src = Source::open(&en, guid)?;
        client.Start()?;
        let (mut sum, mut n, t0) = (0f64, 0usize, Instant::now());
        while t0.elapsed() < Duration::from_millis(1200) {
            src.wait(100);
            while let Some(f) = src.read()? {
                if t0.elapsed() < Duration::from_millis(400) { continue }
                n += f;
                sum += src.buf.iter().step_by(src.channels).map(|v| *v as f64).sum::<f64>();
            }
        }
        let _ = client.Stop();
        if n == 0 { Err(fail("nothing arrived")) } else { Ok((sum / n as f64) as f32) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mixes_down_what_is_not_processed() {
        let mut st = vec![];
        assert_eq!(mix(&[0.5, 0.25, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], 8, 1, &mut st), 0.5);
        assert_eq!(st, [0.5, 0.25]);
        mix(&[0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0], 8, 1, &mut st);
        assert_eq!(st, [0.707, 0.707]);
        mix(&[0.3], 1, 1, &mut st);
        assert_eq!(st, [0.3, 0.3]);
    }
}
