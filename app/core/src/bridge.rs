//! 7.1 playback: whatever apps send to the virtual cable ("CABLE Input") is played on the headphones a moment later. The sound comes
//! from the sound engine itself (see `link`), so no device is recorded or listened to.
//!
//! Equalizer APO turns the 7.1 mix into headphone sound on channels 1 and 2 and leaves the others silent. While 7.1 is switched off
//! the other channels still carry sound and are mixed down to plain stereo, so nothing goes missing.

use crate::{com, devices, link};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{Error, Result, HSTRING};
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::WAVE_FORMAT_EXTENSIBLE;
use windows::Win32::Media::Multimedia::KSDATAFORMAT_SUBTYPE_IEEE_FLOAT;
use windows::Win32::System::Com::CLSCTX_ALL;
use windows::Win32::System::Threading::AvSetMmThreadCharacteristicsW;
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

/// -100 dBFS: below this counts as silence.
const QUIET: f32 = 1e-5;
/// The headphone stream stops after this much silence, so Bluetooth headphones can sleep.
const IDLE: Duration = Duration::from_secs(5);
/// Plain stereo mix-down: L R C LFE BL BR SL SR.
const MIX_L: [f32; 8] = [1.0, 0.0, 0.707, 0.0, 0.707, 0.0, 0.707, 0.0];
const MIX_R: [f32; 8] = [0.0, 1.0, 0.707, 0.0, 0.0, 0.707, 0.0, 0.707];

pub(crate) fn fail(text: &str) -> Error { Error::new(E_FAIL, text) }

fn open(en: &IMMDeviceEnumerator, guid: &str) -> Result<IAudioClient> { unsafe { com::render_device(en, guid)?.Activate(CLSCTX_ALL, None) } }

/// Names come from the registry, so no device is opened just to look at it.
pub(crate) fn is_call_device(guid: &str) -> bool {
    let Ok(p) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(format!(r"{}\{{{guid}}}\Properties", devices::RENDER)) else { return true };
    let get = |n: &str| p.get_value::<String, _>(n).unwrap_or_default();
    devices::is_call_link(&get(devices::NAME), &get(devices::IFACE), &get(devices::BUS).to_uppercase())
}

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
    let mut src = loop {
        if stop.load(Ordering::Relaxed) { return Ok(()) }
        match link::Reader::open() { Ok(r) => break r, Err(_) => std::thread::sleep(Duration::from_millis(200)) }    // nothing has played to the cable yet
    };
    let (mut sink, mut out, mut rate): (Option<Sink>, String, u32) = (None, String::new(), 0);
    let (mut buf, mut st): (Vec<f32>, Vec<f32>) = (vec![], vec![]);
    let (mut active, mut sound, mut checked) = (false, Instant::now(), None::<Instant>);
    while !stop.load(Ordering::Relaxed) {
        src.wait(if active { 10 } else { 200 });
        if src.read(&mut buf) > 0 {
            if mix(&buf, link::CHANNELS, &mut st) > QUIET { sound = Instant::now(); active = true }
            if active {
                if checked.map_or(true, |t| t.elapsed() > Duration::from_secs(1)) {    // follow the default device
                    checked = Some(Instant::now());
                    let d = com::default_render(en).ok_or_else(|| fail("no playback device"))?;
                    if d != out { sink = None; out = d }
                }
                if src.rate() != rate { sink = None; rate = src.rate() }
                if sink.is_none() {
                    // playing the cable into itself would feed back; a call device must never be opened
                    if out == cable { say("7.1 playback: the virtual cable is the default device, choose your headphones instead".into()); continue }
                    if is_call_device(&out) { say("7.1 playback: the default device is a call device, not used".into()); continue }
                    sink = Some(Sink::open(en, &out, rate)?);
                    say(format!("7.1 playback: playing at {rate} Hz"));
                }
                if let Some(s) = &mut sink { s.write(&st)? }
            }
        }
        if active && sound.elapsed() > IDLE { active = false; if let Some(s) = &mut sink { s.pause() } }
    }
    Ok(())
}

/// Folds `channels` into stereo; returns the peak.
fn mix(buf: &[f32], channels: usize, st: &mut Vec<f32>) -> f32 {
    st.clear();
    let mut peak = 0f32;
    if channels == 0 { return 0.0 }
    for f in buf.chunks_exact(channels) {
        let (mut l, mut r) = (f[0], if channels > 1 { f[1] } else { f[0] });
        for c in 2..channels.min(8) { l += f[c] * MIX_L[c]; r += f[c] * MIX_R[c] }
        st.push(l); st.push(r);
        peak = peak.max(l.abs()).max(r.abs());
    }
    peak
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mixes_down_what_is_not_processed() {
        let mut st = vec![];
        assert_eq!(mix(&[0.5, 0.25, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], 8, &mut st), 0.5);
        assert_eq!(st, [0.5, 0.25]);
        mix(&[0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0], 8, &mut st);
        assert_eq!(st, [0.707, 0.707]);
        mix(&[0.3], 1, &mut st);
        assert_eq!(st, [0.3, 0.3]);
    }
}
