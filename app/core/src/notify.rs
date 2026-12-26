//! Tells the app when a playback device is connected, removed or made default. Windows calls from its own threads, so the
//! callback only wakes the app's worker.

use crate::com;
use windows::core::{implement, Result, PCWSTR};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::{EDataFlow, ERole, IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl, DEVICE_STATE};

#[implement(IMMNotificationClient)]
struct Client { wake: Box<dyn Fn() + Send + Sync> }

#[allow(non_snake_case)]
impl IMMNotificationClient_Impl for Client_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> { (self.wake)(); Ok(()) }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> { (self.wake)(); Ok(()) }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> { (self.wake)(); Ok(()) }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> { (self.wake)(); Ok(()) }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> { Ok(()) }
}

pub struct Watch { en: IMMDeviceEnumerator, client: IMMNotificationClient }

/// Notifications arrive for as long as the returned value lives.
pub fn watch(wake: impl Fn() + Send + Sync + 'static) -> Result<Watch> {
    let (en, client) = (com::enumerator()?, Client { wake: Box::new(wake) }.into());
    unsafe { en.RegisterEndpointNotificationCallback(&client)? };
    Ok(Watch { en, client })
}
impl Drop for Watch { fn drop(&mut self) { unsafe { let _ = self.en.UnregisterEndpointNotificationCallback(&self.client); } } }
