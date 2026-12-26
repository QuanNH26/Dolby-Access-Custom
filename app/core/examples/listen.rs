//! For tests/windows.ps1 only; not part of the app.
//!   listen play  <device> <channel> <hz> <dBFS> <seconds>
//!   listen loop  <device> <seconds>      level of every channel, read back from its playback side
//!   listen record <name part> <seconds>  level of every channel at a recording device (the far end of a virtual cable)
//!   listen devices
#[cfg(windows)]
fn main() {
    use vellotone_core::{com, devices};
    com::init();
    let a: Vec<String> = std::env::args().skip(1).collect();
    let num = |i: usize| a[i].parse::<f32>().unwrap();
    let line = |v: Vec<f32>| v.iter().map(|x| format!("{x:.1}")).collect::<Vec<_>>().join(" ");
    let r = match a[0].as_str() {
        "play" => play(&a[1], num(2) as usize, num(3), 10f32.powf(num(4) / 20.0), num(5)).map(|_| "played".into()),
        "loop" => levels(&a[1], num(2), true).map(line),
        "record" => levels(&a[1], num(2), false).map(line),
        _ => com::enumerator().map(|en| serde_json::to_string(&devices::scan(&en)).unwrap()),
    };
    match r { Ok(t) => println!("{t}"), Err(e) => { println!("error {e}"); std::process::exit(1) } }
}

#[cfg(windows)]
fn levels(which: &str, seconds: f32, loopback: bool) -> windows::core::Result<Vec<f32>> {
    use vellotone_core::{com, devices};
    use windows::Win32::Media::Audio::*;
    use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
    let id = if loopback { format!("{{0.0.0.00000000}}.{{{which}}}") } else {
        let root = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(devices::RENDER.replace("Render", "Capture")).unwrap();
        let k = root.enum_keys().flatten().find(|k| root.open_subkey(format!(r"{k}\Properties")).and_then(|p| p.get_value::<String, _>(devices::IFACE)).is_ok_and(|n| n.contains(which))).expect("recording device");
        format!("{{0.0.1.00000000}}.{k}")
    };
    unsafe {
        let d = com::enumerator()?.GetDevice(&windows::core::HSTRING::from(id))?;
        let c: IAudioClient = d.Activate(windows::Win32::System::Com::CLSCTX_ALL, None)?;
        let f = c.GetMixFormat()?;
        let ch = (*f).nChannels as usize;
        c.Initialize(AUDCLNT_SHAREMODE_SHARED, if loopback { AUDCLNT_STREAMFLAGS_LOOPBACK } else { 0 }, 5_000_000, 0, f, None)?;
        let cap: IAudioCaptureClient = c.GetService()?;
        c.Start()?;
        let (mut sum, mut n, t) = (vec![0f64; ch], 0usize, std::time::Instant::now());
        while t.elapsed().as_secs_f32() < seconds + 0.5 {
            std::thread::sleep(std::time::Duration::from_millis(20));
            while cap.GetNextPacketSize()? > 0 {
                let (mut p, mut k, mut fl) = (std::ptr::null_mut(), 0, 0);
                cap.GetBuffer(&mut p, &mut k, &mut fl, None, None)?;
                let new = t.elapsed().as_secs_f32() > 0.5;      // a virtual cable first gives out what was left in it
                if new && fl & 2 == 0 { for (i, v) in std::slice::from_raw_parts(p as *const f32, k as usize * ch).iter().enumerate() { sum[i % ch] += (*v as f64).powi(2) } }
                if new { n += k as usize }
                cap.ReleaseBuffer(k)?;
            }
        }
        Ok(sum.iter().map(|s| if n == 0 || *s <= 0.0 { -200.0 } else { (10.0 * (s / n as f64).log10()) as f32 }).collect())
    }
}

/// Plays a quiet tone (or noise) on one channel of a device.
#[cfg(windows)]
fn play(guid: &str, channel: usize, freq: f32, level: f32, seconds: f32) -> windows::core::Result<()> {
    use vellotone_core::com;
    use windows::Win32::{Media::Audio::*, System::Com::{CoTaskMemFree, CLSCTX_ALL}};
    unsafe {
        let client: IAudioClient = com::render_device(&com::enumerator()?, guid)?.Activate(CLSCTX_ALL, None)?;
        let pf = client.GetMixFormat()?;
        let (ch, rate) = ((*pf).nChannels as usize, (*pf).nSamplesPerSec);
        let init = client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 2_000_000, 0, pf, None);
        CoTaskMemFree(Some(pf as *const _));
        init?;
        let (size, render): (u32, IAudioRenderClient) = (client.GetBufferSize()?, client.GetService()?);
        let (mut t, t0) = (0u64, std::time::Instant::now());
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
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        client.Stop()
    }
}

#[cfg(not(windows))]
fn main() {}
