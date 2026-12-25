# InkInWaterScreenSaver

A screen saver for Windows, written in Rust: drops of ink fall into dark water, then billow and
curl. The water is simulated as it runs, so it never looks the same twice. Each monitor has a tank
of its own.

<p align="center">
  <a href="https://github.com/CodeGator/InkInWaterScreenSaver/actions/workflows/check.yml?query=branch%3Amain"><img alt="Check status" src="https://img.shields.io/github/actions/workflow/status/CodeGator/InkInWaterScreenSaver/check.yml?branch=main&style=flat-square&label=check&labelColor=16222c&logo=github&logoColor=white"></a>
  <a href="https://github.com/CodeGator/InkInWaterScreenSaver/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/CodeGator/InkInWaterScreenSaver?style=flat-square&label=release&labelColor=16222c&color=fad21e"></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-fad21e?style=flat-square&labelColor=16222c"></a>
  <br>
  <img alt="Runs on Windows x64" src="https://img.shields.io/badge/runs%20on-Windows%20x64-fad21e?style=flat-square&labelColor=16222c">
  <img alt="Written in Rust" src="https://img.shields.io/badge/written%20in-Rust-fad21e?style=flat-square&labelColor=16222c&logo=rust&logoColor=white">
</p>

<p align="center">
  <a href="https://github.com/CodeGator/InkInWaterScreenSaver/releases/latest"><img alt="Download InkInWaterScreenSaver for Windows" height="40" src="https://img.shields.io/badge/Download%20for%20Windows-16222c?style=for-the-badge"></a>
</p>

![Ink curling through dark water](docs/images/ink.png)

## Install

Download the `.msi` from the
[latest release](https://github.com/CodeGator/InkInWaterScreenSaver/releases/latest) and run it,
then choose **InkInWaterScreenSaver** in Windows' screen saver settings. The
installer is not code-signed, so Windows may warn before running it.

## Build

```powershell
cargo build --release
Copy-Item target\release\InkInWaterScreenSaver.exe target\release\InkInWaterScreenSaver.scr
```

Copy `InkInWaterScreenSaver.scr` somewhere permanent, then right click it and choose
**Install**. Windows runs the file from where it is.

To build the installer (`.msi`), run `tools\build-installer.ps1`. It needs the WiX Toolset v5.
The installer is not code-signed, so Windows may warn before running it.

## Switches

| Switch | Does |
| --- | --- |
| `/s` | Run full screen on every monitor |
| `/p <handle>` | Draw in the preview box |
| `/c` or none | Show the settings |
| `/x` or `/w` | Remove the Run key entry that older versions added |

## Where things are

| Path | Holds |
| --- | --- |
| `src/ink.rs` | Where and when ink enters the water, and its colors |
| `src/sim.rs`, `src/fluid.wgsl` | The water and the ink in it |
| `src/render.wgsl` | Drawing |
| `src/gpu.rs` | The graphics device |
| `src/saver.rs` | Windows, timer and input |
| `src/solo.rs` | Keeps CodeGator screen savers from running on top of one another |
| `src/startup.rs` | Clears up after the hot corner of older versions |
| `src/host.rs` | Whether the computer is on its battery |
| `src/settings.rs` | The Settings dialog |
| `src/options.rs` | Settings stored in the registry |
| `src/about.rs` | The About window |
| `src/picture.rs` | Saves a picture at each quality: `cargo test --release -- --ignored` |
| `assets/` | The About icon |

## Settings

| Setting | Does |
| --- | --- |
| Quality | Low, Medium or High. Choose a lower one if the ink stutters or the computer runs hot |
| Colors | Take turns through the four sets, or keep to one |
| Change colors every | How long each set stays, when they take turns |
| Swirl | From 1, calm, to 5, lively |
| Dim and slow down on battery | Dimmer, and half as much work, while unplugged |

<img alt="The Settings window" src="docs/images/settings.png" width="304">

## Battery

With **Dim and slow down on battery**, the screen saver is dimmer and takes half as many steps,
each twice as long, while the computer is unplugged. If it starts that way, it also uses Low
quality.

## License

MIT; see [LICENSE](LICENSE).

Copyright (c) 2026 CodeGator
