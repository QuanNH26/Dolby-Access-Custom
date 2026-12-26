# Third-party parts of Vellotone

| Part | Where it is used | Licence and source |
|---|---|---|
| [Equalizer APO](https://sourceforge.net/projects/equalizerapo/) 1.4.2 | The sound engine. Its unchanged installer is included and runs when you set up your first headphones. | GPL-2.0, by Jonas Thedering. Source code: <https://sourceforge.net/p/equalizerapo/code/> |
| [TDR Nova](https://www.tokyodawn.net/tdr-nova/) 2.2.3 | Dynamics and peak limiter in some sound modes (`TDR Nova.dll`) | Freeware by Tokyo Dawn Labs |
| [VB-CABLE](https://vb-audio.com/Cable/) | The virtual 7.1 sound card. Not included: downloaded from VB-Audio when you turn on 7.1 surround. | Donationware by VB-Audio (V. Burel). If you use it, consider supporting it. |
| MIT KEMAR HRTF | 7.1 surround impulse responses (`kemar_44.wav`, `kemar_48.wav`), made with `tools/make-hrir.py` | Bill Gardner and Keith Martin, MIT Media Lab, 1994; free use with this credit |
| [Be Vietnam Pro](https://github.com/bettergui/BeVietnamPro) | Headings | SIL Open Font License 1.1 (`app/ui/fonts/OFL.txt`) |
| [Tauri](https://tauri.app), windows-rs and other Rust crates | App shell | MIT or Apache-2.0 |

`MemLeveler.dll` and `VellotoneLink.dll` are part of this project (source: `lab/soundmode/native/leveler.c` and `app/link`).

Vellotone is not made by, connected to or endorsed by Dolby Laboratories. It contains no Dolby code.
