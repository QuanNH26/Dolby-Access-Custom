//! Text of `config\Vellotone\vellotone.txt`, the only Equalizer APO file the app writes while it runs. Equalizer APO reloads it by itself.
//! Every device that has sound modes on gets its own block, so plugging in other headphones needs no rewrite.

use crate::modes::find;

pub struct Target<'a> {
    pub guid: &'a str,
    pub profile: &'a str,
    pub tone: &'a str,
}

/// 7.1: the virtual cable that apps play to, and the two impulse response files (44.1 and 48 kHz, 14 channels).
pub struct Surround<'a> {
    pub cable: &'a str,
    pub hrir44: &'a str,
    pub hrir48: &'a str,
    pub gain_db: f32,
}

/// The plug-in made by `app/link`.
pub const LINK: &str = "VellotoneLink.dll";
const SURROUND: &str = include_str!("surround71.txt");

fn block(out: &mut String, guid: &str, lines: impl IntoIterator<Item = String>) {
    out.push_str(&format!("If: sizeof(regexSearch(\"{guid}\", tolower(deviceGuid))) > 0\n"));
    for l in lines {
        out.push_str("  ");
        out.push_str(&l);
        out.push('\n');
    }
    out.push_str("EndIf:\n");
}

/// `targets` is empty while sound modes are off or the original sound is being compared.
/// `link`: the virtual cable, whenever it is ready. What it plays is handed to the app there, with or without 7.1.
pub fn config(targets: &[Target], surround: Option<&Surround>, link: Option<&str>, vst_dir: &str) -> String {
    let mut out = String::from("# Written by Vellotone. Changes made here are lost; use the app.\n");
    for t in targets {
        let guid = t.guid.to_lowercase();
        if !is_guid(&guid) { continue }
        let m = find(t.profile, t.tone);
        out.push_str(&format!("# {} {}\n", m.profile, m.tone));
        block(&mut out, &guid, std::iter::once("Channel: L R".to_string()).chain(m.lines(vst_dir)));
    }
    if let Some(s) = surround.filter(|s| is_guid(&s.cable.to_lowercase())) {
        out.push_str("# 7.1 surround\n");
        block(&mut out, &s.cable.to_lowercase(), SURROUND.lines().map(str::trim_end).filter(|l| !l.is_empty() && !l.trim_start().starts_with('#')).map(|l| {
            l.replace("sur_dolby_movie_48.wav", s.hrir48).replace("sur_dolby_movie_44.wav", s.hrir44)
                .replace("Preamp: 12 dB", &format!("Preamp: {} dB", s.gain_db))
                .replace("C:\\Program Files\\EqualizerAPO\\config\\VST", vst_dir)
        }));
    }
    // by name: "all" would include the channels the surround part adds for itself
    if let Some(g) = link.map(str::to_lowercase).filter(|g| is_guid(g)) {
        out.push_str("# to the app, which plays it on the headphones\n");
        block(&mut out, &g, ["Channel: L R C SUB RL RR SL SR".to_string(), format!("VSTPlugin: Library \"{vst_dir}\\{LINK}\"")]);
    }
    out
}

pub fn is_guid(s: &str) -> bool {
    s.len() == 36 && s.bytes().enumerate().all(|(i, b)| if matches!(i, 8 | 13 | 18 | 23) { b == b'-' } else { b.is_ascii_digit() || (b'a'..=b'f').contains(&b) })
}

#[cfg(test)]
mod tests {
    use super::*;
    const G: &str = "15bf11d1-a811-48d1-af75-65c106b07f8d";

    #[test]
    fn one_block_per_device() {
        let t = |tone| Target { guid: G, profile: "music", tone };
        let s = config(&[t("Warm"), t("Balanced")], None, None, "V:");
        assert_eq!(s.matches("If: sizeof").count(), 2);
        assert_eq!(s.matches("EndIf:").count(), 2);
        assert!(s.contains("Library \"V:\\TDR Nova.dll\""));
        assert!(!config(&[], None, None, "V:").contains("If:"));
    }

    #[test]
    fn surround_uses_the_given_files() {
        let s = config(&[], Some(&Surround { cable: G, hrir44: "a44.wav", hrir48: "a48.wav", gain_db: 0.0 }), None, "V:");
        assert!(s.contains("Convolution: a48.wav") && s.contains("Convolution: a44.wav") && s.contains("Preamp: 0 dB"));
        assert!(!s.contains("sur_dolby") && !s.contains("Program Files"));
        assert_eq!(s.matches("If:").count() - s.matches("EndIf:").count(), 3);
    }

    #[test]
    fn the_cable_always_ends_in_the_link() {
        let sur = Surround { cable: G, hrir44: "a44.wav", hrir48: "a48.wav", gain_db: 0.0 };
        for s in [config(&[], None, Some(G), "V:"), config(&[], Some(&sur), Some(G), "V:")] { assert!(s.trim_end().ends_with("Channel: L R C SUB RL RR SL SR\n  VSTPlugin: Library \"V:\\VellotoneLink.dll\"\nEndIf:")) }
        assert!(!config(&[], None, Some("no guid"), "V:").contains("If:"));
    }

    #[test]
    fn text_that_is_not_a_guid_never_reaches_the_config() {
        assert!(!is_guid("15bf11d1-a811-48d1-af75-65c106b07f8\""));
        assert!(!config(&[Target { guid: "x\") > 0", profile: "music", tone: "Warm" }], None, None, "V:").contains("If:"));
    }
}
