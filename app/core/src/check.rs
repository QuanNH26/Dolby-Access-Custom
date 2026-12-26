//! Finds out whether the sound engine really works on a device, without listening to it: the device's level meter (the one Windows'
//! volume settings show) has to drop to nothing when the engine is told to mute.

use crate::{bridge, com};
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CoTaskMemFree, CLSCTX_ALL};

/// -70 dBFS at half the sample rate, far above hearing.
const TEST: f32 = 3e-4;

/// `mute` tells the engine to mute the device; undoing that is up to the caller. None: the meter does not show what is played.
pub fn obeys(guid: &str, mute: impl FnOnce()) -> Result<Option<bool>> {
    if bridge::is_call_device(guid) { return Err(bridge::fail("call device")) }
    let en = com::enumerator()?;
    unsafe {
        let d = com::render_device(&en, guid)?;
        let meter: IAudioMeterInformation = d.Activate(CLSCTX_ALL, None)?;
        let client: IAudioClient = d.Activate(CLSCTX_ALL, None)?;
        let pf = client.GetMixFormat()?;
        let (ch, bits) = ((*pf).nChannels as usize, (*pf).wBitsPerSample);
        let init = if bits == 32 { client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 5_000_000, 0, pf, None) } else { Err(bridge::fail("unexpected mix format")) };
        CoTaskMemFree(Some(pf as *const _));
        init?;
        let render: IAudioRenderClient = client.GetService()?;
        let size = client.GetBufferSize()?;
        let fill = || -> Result<()> {
            let n = (size - client.GetCurrentPadding()?) & !1;
            if n == 0 { return Ok(()) }
            for (i, v) in std::slice::from_raw_parts_mut(render.GetBuffer(n)? as *mut f32, n as usize * ch).iter_mut().enumerate() { *v = if i / ch % 2 == 0 { TEST } else { -TEST } }
            render.ReleaseBuffer(n, 0)
        };
        // looks at the meter until `enough` readings in a row are as wanted
        let settles = |loud: bool, enough: u32, within: Duration| -> Result<bool> {
            let (t, mut row) = (Instant::now(), 0);
            while t.elapsed() < within {
                fill()?;
                std::thread::sleep(Duration::from_millis(40));
                row = if (meter.GetPeakValue()? > TEST / 10.0) == loud { row + 1 } else { 0 };
                if row == enough { return Ok(true) }
            }
            Ok(false)
        };
        fill()?;
        client.Start()?;
        let r = settles(true, 3, Duration::from_millis(1500)).and_then(|seen| if !seen { Ok(None) } else { mute(); settles(false, 5, Duration::from_millis(1500)).map(Some) });
        let _ = client.Stop();
        r
    }
}
