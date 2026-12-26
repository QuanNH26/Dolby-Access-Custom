# Contributing

Thanks for helping. For a bug report, *Settings › Advanced › Copy technical details* is the most useful thing to include.

## Build

```powershell
# once: Rust (https://rustup.rs), Node.js and the Tauri command line
npm install -g @tauri-apps/cli@2.13.1
powershell -ExecutionPolicy Bypass -File app\build.ps1      # -> dist\Vellotone-Setup-<version>.exe
```

The pages can be worked on without Windows: `node app/tests/ui.cjs` opens them with a stand-in for the app and saves pictures of every state.

## Project layout

| Path | What |
|---|---|
| `app/ui/` | the window (`index.html`, `main.js`) and the tray panel (`panel.html`, `panel.js`); plain HTML, CSS and JavaScript |
| `app/src-tauri/` | the app: `engine.rs` (what happens when), `shell.rs` (windows, tray, commands), `update.rs`, `settings.rs`, `installer/` |
| `app/core/` | sound: mode library, Equalizer APO configuration, devices, 7.1 playback, per-app output. No UI |
| `app/helper/` | `vellotone-helper.exe`, the only part that runs as administrator |
| `app/link/` | `VellotoneLink.dll`, a plug-in that hands the virtual cable's sound from Equalizer APO to the app |
| `app/sound/` | plug-ins and impulse responses that ship with the app |
| `app/tests/` | `ui.cjs` (pictures of the pages), `windows.ps1` (installs and uses the app on a clean Windows machine) |
| `modes/` | one folder per sound mode: `mode.json` + `mode.txt` (Equalizer APO filters). `app/core/src/modes.rs` lists the ones the app offers |
| `lab/` | the Python tools that measured and fitted the modes, with their notes. Not part of the app |
| `tools/` | makes the icons and the 7.1 impulse responses |

## Ground rules

- **Never open a Bluetooth Hands-Free endpoint**: that switches the headset to call quality and silences music. `devices.rs` leaves them out by name,
  from the registry, without opening anything.
- **Never record, not even a playback device (WASAPI loopback).** Security tools such as Kaspersky report both as microphone use. `app/tests/windows.ps1`
  looks for the recording interface in everything that ships.
- Everything that needs administrator rights goes through `vellotone-helper.exe`, checks its input, and is undone by its `cleanup`.
- One sound effect per device. Vellotone replaces the maker's effect while it is on and pauses itself for Windows Spatial sound.
- The app's text is in English, short and about what people hear, not about how it works inside.

## Releasing

1. Set the version in `app/Cargo.toml` and move the *Unreleased* notes in `CHANGELOG.md` to a section with that version.
2. Commit, then `git tag v<version>` and `git push --tags`.
3. GitHub Actions builds and signs the Setup and publishes it with `latest.json`. Installed copies find it within a few hours.

Updates are signed with a key that only the maintainer has. To make it, once, double-click `tools/make-update-key.cmd` on your own PC (needs Node.js and
the GitHub command line). It keeps the private half in `%USERPROFILE%\.vellotone`, stores it as the repository secret `TAURI_SIGNING_PRIVATE_KEY`, and
writes the public half to `updater.key.pub` next to the script; put that text into `app/src-tauri/tauri.conf.json` (`pubkey`).

Never commit or send the private half, and **keep a backup of it outside GitHub**: without it, installed copies cannot be updated any more. Copies built
with another `pubkey` do not accept the update and need the new Setup once. The release build stops when the secret and `pubkey` do not belong together.
