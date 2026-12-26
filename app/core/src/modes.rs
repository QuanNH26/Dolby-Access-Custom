//! The sound modes that ship with the app. Each body is a list of Equalizer APO lines from `modes/`: most are measured and matched there, Game's
//! Footsteps and Voice's Clear are Vellotone's own. The library keeps older attempts too, the app only offers one mode for each profile and tone.

use serde::Serialize;

pub struct Mode {
    pub profile: &'static str,
    pub tone: &'static str,
    body: &'static str,
}

macro_rules! mode {
    ($profile:literal, $tone:literal, $dir:literal) => {
        Mode { profile: $profile, tone: $tone, body: include_str!(concat!("../../../modes/", $dir, "/mode.txt")) }
    };
}

pub static MODES: &[Mode] = &[
    mode!("music", "Warm", "music-warm-dolby3"),
    mode!("music", "Balanced", "dolby-music-balanced"),
    mode!("music", "Detailed", "dolby-music-detailed"),
    mode!("music", "Off", "dolby-music-off"),
    mode!("movie", "Balanced", "movie-dolby2"),
    mode!("game", "Footsteps", "game-footsteps"),
    mode!("game", "Original", "dolby-game-performance"),
    mode!("voice", "Clear", "voice-clear"),
    mode!("voice", "Original", "dolby-voice-default"),
];

/// The mode for a profile and tone; an unknown tone falls back to the profile's first one, an unknown profile to Music, Warm.
pub fn find(profile: &str, tone: &str) -> &'static Mode {
    MODES.iter().find(|m| m.profile == profile && m.tone == tone)
        .or_else(|| MODES.iter().find(|m| m.profile == profile))
        .unwrap_or(&MODES[0])
}

#[derive(Serialize)]
pub struct Info {
    pub profile: &'static str,
    pub tone: &'static str,
    /// (frequency in Hz, gain in dB)
    pub curve: Vec<(f32, f32)>,
}

impl Mode {
    /// The Equalizer APO lines, with `%VST%` replaced by the plug-in folder of this PC.
    pub fn lines(&self, vst_dir: &str) -> Vec<String> {
        self.body.lines().map(|l| l.trim_end().replace("%VST%", vst_dir)).filter(|l| !l.is_empty() && !l.starts_with('#')).collect()
    }

    pub fn curve(&self) -> Vec<(f32, f32)> {
        let Some(line) = self.body.lines().find_map(|l| l.trim().strip_prefix("GraphicEQ:")) else { return vec![] };
        line.split(';').filter_map(|p| {
            let mut it = p.split_whitespace().map(|x| x.parse::<f32>().ok());
            Some((it.next()??, it.next()??))
        }).collect()
    }

    pub fn info(&self) -> Info {
        Info { profile: self.profile, tone: self.tone, curve: self.curve() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mode_has_a_curve_and_no_leftover_placeholder() {
        for m in MODES {
            assert!(m.curve().len() > 30, "{} {}", m.profile, m.tone);
            for l in m.lines("C:\\VST") {
                assert!(!l.contains('%') || l.contains("ChunkData"), "{l}");
                assert!(l.contains(':'), "{l}");
            }
        }
    }

    /// Someone who picks a profile has to hear a difference, unless the tone says that it leaves the sound alone.
    #[test]
    fn only_original_and_off_are_flat() {
        for m in MODES {
            let db: Vec<f32> = m.curve().iter().map(|p| p.1).collect();
            let range = db.iter().cloned().fold(f32::MIN, f32::max) - db.iter().cloned().fold(f32::MAX, f32::min);
            assert_eq!(range < 2.0, matches!(m.tone, "Original" | "Off"), "{} {} spans {range} dB", m.profile, m.tone);
        }
    }

    #[test]
    fn unknown_names_fall_back() {
        assert_eq!(find("movie", "Warm").tone, "Balanced");
        assert_eq!(find("nope", "nope").profile, "music");
        assert_eq!((find("game", "").tone, find("voice", "Warm").tone), ("Footsteps", "Clear"));
    }
}
