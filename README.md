<div align="center">

<img src="app/src-tauri/icons/icon.png" width="96" alt="Vellotone logo">

# Vellotone

**Sound modes for any headphones on Windows.**

[![Release](https://img.shields.io/github/v/release/QuanNH26/Vellotone?color=E58BC2)](https://github.com/QuanNH26/Vellotone/releases/latest)
[![Build](https://img.shields.io/github/actions/workflow/status/QuanNH26/Vellotone/check.yml?label=build)](https://github.com/QuanNH26/Vellotone/actions/workflows/check.yml)
[![Platform](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4)](#requirements)
[![License: MIT](https://img.shields.io/badge/license-MIT-green)](LICENSE)

[Download](https://github.com/QuanNH26/Vellotone/releases/latest) ·
[Features](#features) ·
[Installation](#installation) ·
[How it works](#how-it-works) ·
[FAQ](#faq) ·
[Contributing](CONTRIBUTING.md)

<img src="docs/images/sound.png" width="860" alt="The Sound page with the Music mode, its Warm tone and the tone curve">

</div>

Vellotone gives your headphones a sound mode for music, films, games and voice. It works with wired and Bluetooth headphones of any brand, remembers a mode
for each pair and keeps working from the system tray. Up to version 1.1 it was called *Dolby Access Custom*.

## Features

- **Sound modes based on measurements.** Tone curves and loudness control were fitted to measured data, not set by ear.
- **A mode for each pair of headphones.** When you connect new headphones, Vellotone asks once and remembers your choice.
- **No stacked effects.** Vellotone takes the place of the manufacturer's effect while it is on, and pauses itself while Windows Spatial sound is on.
- **7.1 surround on headphones** for the films and games you choose.
- **Instant comparison.** *Hear original* switches between the mode and the untouched sound.
- **Signed updates.** New versions download in the background and install with one button.

### Sound modes

| Mode | What you hear |
|---|---|
| **Music** · Warm | Fuller bass and softer treble |
| **Music** · Balanced | A gentle bass lift and relaxed treble |
| **Music** · Detailed | Close to the original, a little softer on top |
| **Music** · Off | Original tone with steadier loudness |
| **Movie** | Steadier loudness between quiet and loud scenes |
| **Game** · Footsteps | Steps and small details come forward, explosions step back |
| **Game** · Original | Stereo stays as it is; for use with 7.1 surround |
| **Voice** · Clear | Clearer speech with less rumble, boom and hiss |
| **Voice** · Original | Voices stay as they are; only loud peaks are caught |

<p align="center">
  <img src="docs/images/devices.png" width="49%" alt="The Devices page">
  <img src="docs/images/light.png" width="49%" alt="The Sound page in the light theme">
</p>

## Installation

1. Download `Vellotone-Setup-<version>.exe` from the [latest release](https://github.com/QuanNH26/Vellotone/releases/latest).
2. Run it and select **Install**. Vellotone opens and finds your headphones.
3. Select **Use these headphones** and approve the Windows permission prompt.

> [!NOTE]
> Setup is not code-signed yet, so Windows SmartScreen may show a warning. Download it only from this repository's Releases page.

To remove Vellotone, use **Windows Settings › Apps**. Uninstalling restores the audio settings your devices had before.

### Requirements

- Windows 10 version 1809 or later, or Windows 11 (64-bit)
- Administrator approval when you set up the first headphones
- An internet connection for updates, and once if you turn on 7.1 surround

## How it works

```mermaid
flowchart LR
  A[Apps] --> B[Windows audio] --> C[Equalizer APO<br>with the Vellotone mode] --> H[Headphones]
  G[Apps chosen for 7.1] --> V[Virtual 7.1 sound card] --> S[Headphone surround] --> H
```

- **Sound engine.** [Equalizer APO](https://sourceforge.net/projects/equalizerapo/) processes the sound inside Windows. Vellotone writes its configuration,
  so your mode keeps working while the app is closed.
- **7.1 surround.** The apps you choose play to a virtual sound card ([VB-CABLE](https://vb-audio.com/Cable/)), where the sound engine turns the eight channels
  into headphone sound. Vellotone plays the result on your headphones, so this part needs the app to be running.
- **Administrator rights.** Only a small helper uses them, and only while it changes a device.

### Privacy

Vellotone has no account, telemetry or ads. It never records anything, neither a microphone nor
what your PC plays: 7.1 sound comes straight from the sound engine. It connects to
the internet only to look for updates on GitHub and to download VB-CABLE when you turn on 7.1 surround. Setup also downloads Microsoft Edge WebView2 if
Windows does not have it.

## FAQ

<details>
<summary><b>Is this Dolby software?</b></summary>

No. Vellotone is an independent project and contains no Dolby code. Some modes were fitted to measurements of how Dolby Access changes sound.
</details>

<details>
<summary><b>Can I use it together with Dolby Atmos or Windows Sonic?</b></summary>

Not at the same time on the same headphones, because the sound would be processed twice. Vellotone pauses while Windows Spatial sound is on and continues when
you turn it off.
</details>

<details>
<summary><b>Something sounds wrong. What can I do?</b></summary>

Open **Settings › Check and repair**. If that does not help, [open an issue](https://github.com/QuanNH26/Vellotone/issues/new/choose) and include the text from
**Settings › Advanced › Copy technical details**.
</details>

## Contributing

Bug reports and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) explains how to build the app, how the code is organised and how releases are
made. Changes in each version are listed in the [changelog](CHANGELOG.md).

## License

Vellotone is released under the [MIT License](LICENSE). Equalizer APO, TDR Nova, VB-CABLE and the other components it uses have their own licenses, listed in
[THIRD-PARTY.md](THIRD-PARTY.md).

Vellotone is not affiliated with or endorsed by Dolby Laboratories. Dolby, Dolby Atmos and Dolby Access are trademarks of Dolby Laboratories.
