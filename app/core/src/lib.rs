//! What Vellotone does with sound, without any UI: the mode library, the Equalizer APO configuration, playback devices, the 7.1
//! bridge and the calls to the elevated helper. `modes`, `render` and `protocol` are plain Rust and tested on every platform.

pub mod modes;
pub mod protocol;
pub mod render;

#[cfg(windows)]
pub mod bridge;
#[cfg(windows)]
pub mod check;
#[cfg(windows)]
pub mod com;
#[cfg(windows)]
pub mod devices;
#[cfg(windows)]
pub mod elevate;
#[cfg(windows)]
pub mod link;
#[cfg(windows)]
pub mod notify;
#[cfg(windows)]
pub mod paths;
#[cfg(windows)]
pub mod route;
