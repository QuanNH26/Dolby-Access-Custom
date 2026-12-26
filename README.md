<div align="center">

<img src="app/src-tauri/icons/icon.png" width="96" alt="">

# Vellotone

**Sound modes for any headphones on Windows.**

[![Release](https://img.shields.io/github/v/release/QuanNH26/Vellotone?label=download&color=E58BC2)](https://github.com/QuanNH26/Vellotone/releases/latest)
![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4)
[![License: MIT](https://img.shields.io/badge/license-MIT-green)](LICENSE)

<img src="docs/images/sound.png" width="860" alt="The Sound page: Music, Warm, with its tone curve">

</div>

Vellotone was called *Dolby Access Custom* up to version 1.1.

## What it does

- **Music, Movie, Game and Voice.** Music comes in four tones: Detailed, Balanced, Warm and Off. The modes are fitted to real measurements and also keep
  loudness steady.
- **Follows your headphones.** Connect other headphones and Vellotone asks once whether to use sound modes there. Each pair remembers its own mode.
- **One effect at a time.** Vellotone replaces the maker's own effect while it is on, and pauses itself when Windows Spatial sound is on.
- **7.1 surround** for films and games, for the apps you pick.
- **Updates itself** with one button. Every update is checked against the project's signature.

<p align="center">
  <img src="docs/images/devices.png" width="49%" alt="Devices page">
  <img src="docs/images/light.png" width="49%" alt="Light appearance">
</p>

## Install

1. Download **`Vellotone-Setup-<version>.exe`** from the [latest release](https://github.com/QuanNH26/Vellotone/releases/latest) and run it.
2. Press **Install**. Vellotone opens and finds your headphones.
3. Press **Use these headphones** and allow the change when Windows asks. That is all.

Windows 10 (1809 or later) or 11, 64-bit. To remove it, use *Windows Settings › Apps*: your devices get their own sound back.

## How it works

```
 apps ──► Windows audio ──► Equalizer APO on your headphones ◄── config\Vellotone\vellotone.txt, written by Vellotone
 apps you pick for 7.1 ──► virtual 7.1 sound card ──► headphone surround ──► Vellotone plays it on your headphones
```

- Vellotone writes the mode for each of your devices into one Equalizer APO file, so changing modes takes effect at once and keeps working when Vellotone is closed.
- Only a small helper runs as administrator, and only while it sets up a device. Everything it does is undone when you uninstall.
- Vellotone never opens a microphone. 7.1 sound is read from the playback side of the virtual sound card.

## Questions

**Is this Dolby software?** No. It is not made by, connected to or endorsed by Dolby Laboratories and contains no Dolby code. Some modes were fitted to measurements of
how Dolby Access changes sound.

**What does it cost?** Nothing. It is open source under the [MIT license](LICENSE). Its parts have their own licences: see [THIRD-PARTY.md](THIRD-PARTY.md).

**Something sounds wrong.** *Settings › Check and repair* looks at everything and fixes what is missing.

To build it or help, see [CONTRIBUTING.md](CONTRIBUTING.md).
