//! What the user chose, in %APPDATA%\Vellotone\settings.json.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use vellotone_core::{modes, paths};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DeviceChoice {
    pub name: String,
    pub on: bool,
    pub profile: String,
    /// The tone Music uses.
    pub tone: String,
    /// The tones the other profiles use, when they are not the first one.
    pub tones: BTreeMap<String, String>,
}
impl Default for DeviceChoice {
    fn default() -> Self { Self { name: String::new(), on: false, profile: "music".into(), tone: "Warm".into(), tones: BTreeMap::new() } }
}
impl DeviceChoice {
    /// The tone a profile has on this device.
    pub fn tone_of(&self, profile: &str) -> &'static str {
        let t = if profile == "music" { Some(&self.tone) } else { self.tones.get(profile) };
        modes::find(profile, t.map(String::as_str).unwrap_or("")).tone
    }
    pub fn tone(&self) -> &'static str { self.tone_of(&self.profile) }
    /// Switches to a profile, and to one of its tones if given; every profile keeps the tone it had.
    pub fn pick(&mut self, profile: &str, tone: Option<&str>) {
        let m = modes::find(profile, tone.unwrap_or(self.tone_of(profile)));
        self.profile = m.profile.into();
        if m.profile == "music" { self.tone = m.tone.into() } else { self.tones.insert(m.profile.into(), m.tone.into()); }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub onboarded: bool,
    pub on: bool,
    pub devices: BTreeMap<String, DeviceChoice>,
    pub surround: bool,
    /// Programs that play in 7.1 (full paths).
    pub surround_apps: Vec<String>,
    pub start_with_windows: bool,
    pub ask_new: bool,
    pub auto_download: bool,
    /// "system", "dark" or "light"
    pub theme: String,
    /// Version that ran last, to say "Updated to ..." once.
    pub last_version: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self { onboarded: false, on: true, devices: BTreeMap::new(), surround: false, surround_apps: vec![], start_with_windows: true, ask_new: true,
            auto_download: true, theme: "system".into(), last_version: String::new() }
    }
}

impl Settings {
    pub fn load() -> Self {
        let f = paths::data().join("settings.json");
        let Ok(b) = std::fs::read(&f) else { return Self::default() };
        serde_json::from_slice(&b).unwrap_or_else(|_| { let _ = std::fs::rename(&f, f.with_extension("damaged.json")); Self::default() })
    }

    /// Written to a second file first, so a crash never leaves half a file.
    pub fn save(&self) {
        let f = paths::data().join("settings.json");
        let _ = std::fs::create_dir_all(paths::data());
        let t = f.with_extension("tmp");
        if serde_json::to_vec_pretty(self).is_ok_and(|b| std::fs::write(&t, b).is_ok()) { let _ = std::fs::rename(&t, &f); }
    }

    /// Headphones paired again get a new id in Windows: carry their settings over when the old id is gone.
    pub fn adopt(&mut self, guid: &str, name: &str, present: &[String]) -> bool {
        if self.devices.contains_key(guid) { return false }
        let Some(old) = self.devices.iter().find(|(g, d)| d.name == name && !present.contains(g)).map(|(g, _)| g.clone()) else { return false };
        let d = self.devices.remove(&old).unwrap();
        self.devices.insert(guid.into(), d);
        true
    }
}

/// The mode "Dolby Access Custom" was set to, for people who come from it.
pub fn earlier_mode() -> Option<(String, String)> {
    let t = std::fs::read_to_string(paths::eapo_config().join(r"HeSuVi\soundmode.txt")).ok()?;
    earlier(&t).map(|(p, t)| (p.into(), t.into()))
}
fn earlier(text: &str) -> Option<(&'static str, &'static str)> {
    let id = text.split("mode: ").nth(1)?.split_whitespace().next()?;
    Some(match id {
        "dolby-music-balanced" => ("music", "Balanced"),
        "dolby-music-detailed" => ("music", "Detailed"),
        "dolby-music-off" => ("music", "Off"),
        i if i.starts_with("movie") || i == "dolby-movie-balanced" => ("movie", "Balanced"),
        "dolby-game-performance" => ("game", "Footsteps"),
        "dolby-voice-default" => ("voice", "Clear"),
        i if i.starts_with("music-warm") => ("music", "Warm"),
        _ => return None,
    })
}

pub fn log(text: &str) {
    use std::io::Write;
    let f = paths::data().join("activity.log");
    let _ = std::fs::create_dir_all(paths::data());
    if std::fs::metadata(&f).is_ok_and(|m| m.len() > 300_000) { let _ = std::fs::rename(&f, f.with_extension("old.log")); }
    if let Ok(mut o) = std::fs::OpenOptions::new().create(true).append(true).open(&f) { let _ = writeln!(o, "{}  {text}", now()); }
}

#[cfg(windows)]
fn now() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn re_paired_headphones_keep_their_settings() {
        let mut s = Settings::default();
        s.devices.insert("a".into(), DeviceChoice { name: "Studio Pro".into(), on: true, tone: "Balanced".into(), ..Default::default() });
        assert!(!s.adopt("b", "Studio Pro", &["a".into(), "b".into()]), "two pairs of the same model are two devices");
        assert!(s.adopt("b", "Studio Pro", &["b".into()]));
        assert_eq!(s.devices["b"].tone, "Balanced");
        assert!(!s.devices.contains_key("a"));
    }

    #[test]
    fn every_profile_keeps_its_own_tone() {
        let mut d = DeviceChoice { tone: "Balanced".into(), ..Default::default() };
        d.pick("game", None);
        assert_eq!((d.profile.as_str(), d.tone()), ("game", "Footsteps"));
        d.pick("game", Some("Original"));
        d.pick("voice", None);
        assert_eq!(d.tone(), "Clear");
        d.pick("music", None);
        assert_eq!(d.tone(), "Balanced");
        d.pick("game", None);
        assert_eq!(d.tone(), "Original");
    }

    #[test]
    fn settings_from_other_versions_load() {
        let s: Settings = serde_json::from_str(r#"{"on":false,"unknown":1,"devices":{"a":{"on":true}}}"#).unwrap();
        assert!(!s.on && s.ask_new && s.devices["a"].profile == "music");
    }

    #[test]
    fn reads_the_mode_of_the_app_before() {
        assert_eq!(earlier("# generated by soundmode - mode: music-warm-dolby3 (Music). Do"), Some(("music", "Warm")));
        assert_eq!(earlier("nothing"), None);
    }
}
