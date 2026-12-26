//! For tests/windows.ps1 only; not part of the app.
//!   listen play  <device> <channel> <hz> <dBFS> <seconds>
//!   listen loop  <device> <seconds>      level of every channel, as the 7.1 player hears it
//!   listen record <name part> <seconds>  level of every channel at a recording device (the far end of a virtual cable)
//!   listen devices
#[cfg(windows)]
fn main() {
    use vellotone_core::{bridge, com, devices};
    com::init();
    let a: Vec<String> = std::env::args().skip(1).collect();
    let num = |i: usize| a[i].parse::<f32>().unwrap();
    let line = |v: Vec<f32>| v.iter().map(|x| format!("{x:.1}")).collect::<Vec<_>>().join(" ");
    let r = match a[0].as_str() {
        "play" => bridge::play_test(&a[1], num(2) as usize, num(3), 10f32.powf(num(4) / 20.0), num(5)).map(|_| "played".into()),
        "loop" => bridge::probe(&a[1], num(2)).map(line),
        "record" => record(&a[1], num(2)).map(line),
        _ => com::enumerator().map(|en| serde_json::to_string(&devices::scan(&en)).unwrap()),
    };
    match r { Ok(t) => println!("{t}"), Err(e) => { println!("error {e}"); std::process::exit(1) } }
}

#[cfg(windows)]
fn record(name: &str, seconds: f32) -> windows::core::Result<Vec<f32>> {
    use vellotone_core::{com, devices};
    use windows::Win32::Media::Audio::*;
    use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
    let root = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(devices::RENDER.replace("Render", "Capture")).unwrap();
    let id = root.enum_keys().flatten().find(|k| root.open_subkey(format!(r"{k}\Properties")).and_then(|p| p.get_value::<String, _>(devices::IFACE)).is_ok_and(|n| n.contains(name))).expect("recording device");
    unsafe {
        let d = com::enumerator()?.GetDevice(&windows::core::HSTRING::from(format!("{{0.0.1.00000000}}.{id}")))?;
        let c: IAudioClient = d.Activate(windows::Win32::System::Com::CLSCTX_ALL, None)?;
        let f = c.GetMixFormat()?;
        let ch = (*f).nChannels as usize;
        c.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 5_000_000, 0, f, None)?;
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

#[cfg(not(windows))]
fn main() {}
