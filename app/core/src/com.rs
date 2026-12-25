//! Small helpers around COM and the Windows default-device setting.

use windows::core::{interface, IUnknown, IUnknown_Vtbl, Interface, GUID, HRESULT, PCWSTR, PWSTR};
use windows::Win32::Media::Audio::{eCapture, eConsole, eMultimedia, eCommunications, eRender, EDataFlow, ERole, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED};

/// Every thread that touches audio devices calls this once. Harmless when COM is already running there.
pub fn init() { unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); } }

pub fn enumerator() -> windows::core::Result<IMMDeviceEnumerator> { unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) } }

pub fn take(p: PWSTR) -> String {
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

/// "{0.0.0.00000000}.{guid}" -> "guid"
pub fn short_id(id: &str) -> String { id.rsplit('{').next().unwrap_or("").trim_end_matches('}').to_lowercase() }

pub fn device_id(d: &IMMDevice) -> String { unsafe { d.GetId().map(take).unwrap_or_default() } }

pub fn default_device(en: &IMMDeviceEnumerator, flow: EDataFlow, role: ERole) -> Option<IMMDevice> { unsafe { en.GetDefaultAudioEndpoint(flow, role).ok() } }

/// Default playback device (the one music goes to), without opening it.
pub fn default_render(en: &IMMDeviceEnumerator) -> Option<String> { default_device(en, eRender, eMultimedia).map(|d| short_id(&device_id(&d))) }

pub fn render_device(en: &IMMDeviceEnumerator, guid: &str) -> windows::core::Result<IMMDevice> {
    let id: Vec<u16> = format!("{{0.0.0.00000000}}.{{{guid}}}").encode_utf16().chain([0]).collect();
    unsafe { en.GetDevice(PCWSTR(id.as_ptr())) }
}

// The interface behind "Set as default device". Windows has no documented call for it; this one has been the same since Windows 7.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn unused1(&self) -> HRESULT;
    fn unused2(&self) -> HRESULT;
    fn unused3(&self) -> HRESULT;
    fn unused4(&self) -> HRESULT;
    fn unused5(&self) -> HRESULT;
    fn unused6(&self) -> HRESULT;
    fn unused7(&self) -> HRESULT;
    fn unused8(&self) -> HRESULT;
    fn unused9(&self) -> HRESULT;
    fn unused10(&self) -> HRESULT;
    fn set_default_endpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
}
const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

/// The default devices of both directions. Installing the virtual cable makes Windows pick it as default; this puts things back.
pub struct Defaults(Vec<(ERole, String)>);

impl Defaults {
    pub fn remember() -> Self {
        let mut v = vec![];
        if let Ok(en) = enumerator() {
            for flow in [eRender, eCapture] {
                for role in [eConsole, eMultimedia, eCommunications] {
                    if let Some(d) = default_device(&en, flow, role) { v.push((role, device_id(&d))) }
                }
            }
        }
        Defaults(v)
    }

    pub fn restore(&self) {
        let Ok(p) = (unsafe { CoCreateInstance::<_, IUnknown>(&POLICY_CONFIG, None, CLSCTX_ALL) }).and_then(|u| u.cast::<IPolicyConfig>()) else { return };
        for (role, id) in &self.0 {
            let id: Vec<u16> = id.encode_utf16().chain([0]).collect();
            unsafe { let _ = p.set_default_endpoint(PCWSTR(id.as_ptr()), *role); }
        }
    }
}
