//! Where things live on the PC.

use std::path::PathBuf;

fn env(name: &str, fallback: &str) -> PathBuf { std::env::var_os(name).map(PathBuf::from).unwrap_or_else(|| fallback.into()) }

pub fn eapo() -> PathBuf { env("ProgramW6432", r"C:\Program Files").join("EqualizerAPO") }
pub fn eapo_config() -> PathBuf { eapo().join("config") }
/// Our part of the Equalizer APO configuration. The app writes here without administrator rights.
pub fn ours() -> PathBuf { eapo_config().join("Vellotone") }
pub fn config_file() -> PathBuf { ours().join("vellotone.txt") }
/// Plug-ins stay outside `ours`, in a folder only administrators can write to: they are loaded into the audio service.
pub fn vst() -> PathBuf { eapo_config().join("VST") }
pub fn helper_dir() -> PathBuf { env("ProgramW6432", r"C:\Program Files").join("Vellotone") }
pub fn helper_exe() -> PathBuf { helper_dir().join("vellotone-helper.exe") }
/// In a folder only administrators can write to, so no other program can answer in the helper's name.
pub fn report() -> PathBuf { helper_dir().join("helper.json") }
/// Settings and activity log of this user. (The app itself is in %LOCALAPPDATA%\Vellotone.)
pub fn data() -> PathBuf { env("APPDATA", r"C:\").join("Vellotone") }

pub fn eapo_installed() -> bool { eapo().join("EqualizerAPO.dll").exists() }

/// Equalizer APO reads our file (setup has run).
pub fn configured() -> bool {
    let text = std::fs::read(eapo_config().join("config.txt")).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    text.lines().any(|l| l.trim().eq_ignore_ascii_case(r"Include: Vellotone\vellotone.txt")) && ours().is_dir()
}

/// 7.1 impulse responses: the user's own measurement when there is one, else the set that ships with the app.
/// Returns (44.1 kHz file, 48 kHz file, level correction in dB).
pub fn hrir() -> (String, String, f32) {
    let own = eapo_config().join("soundmode");
    let (a, b) = (own.join("sur_dolby_movie_44.wav"), own.join("sur_dolby_movie_48.wav"));
    if a.exists() && b.exists() { return (a.display().to_string(), b.display().to_string(), 12.0) }
    ("kemar_44.wav".into(), "kemar_48.wav".into(), 0.0)
}
