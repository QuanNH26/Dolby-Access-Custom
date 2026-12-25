//! The sound modes that ship with the app. Each body is a list of Equalizer APO lines measured and matched in `modes/`; the
//! library there keeps older attempts too, the app only offers the closest match for each profile and tone.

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
    mode!("game", "Original", "dolby-game-performance"),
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
    /// (frequency in Hz, gain in dB) as measured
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

    #[test]
    fn unknown_names_fall_back() {
        assert_eq!(find("movie", "Warm").tone, "Balanced");
        assert_eq!(find("nope", "nope").profile, "music");
    }
}
