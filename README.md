# InkInWaterScreenSaver

A screen saver for Windows, written in Rust: drops of ink fall into dark water, then billow and
curl. The water is simulated as it runs, so it never looks the same twice. Each monitor has a tank
of its own.

![Ink curling through dark water](docs/images/ink.png)

## Build

```powershell
cargo build --release
Copy-Item target\release\InkInWaterScreenSaver.exe target\release\InkInWaterScreenSaver.scr
```

Copy `InkInWaterScreenSaver.scr` somewhere permanent, then right click it and choose
**Install**. Windows runs the file from where it is.

To build the installer (`.msi`), run `tools\build-installer.ps1`. It needs the WiX Toolset v5.
The installer is not code-signed, so Windows may warn before running it.

## Settings

| Setting | Does |
| --- | --- |
| Quality | Low, Medium or High. Choose a lower one if the ink stutters or the computer runs hot |
| Colors | Take turns through the four sets, or keep to one |
| Change colors every | How long each set stays, when they take turns |
| Swirl | From 1, calm, to 5, lively |

<img alt="The Settings window" src="docs/images/settings.png" width="304">

## Switches

| Switch | Does |
| --- | --- |
| `/s` | Run full screen on every monitor |
| `/p <handle>` | Draw in the preview box |
| `/c` or none | Show the settings |

## Where things are

| Path | Holds |
| --- | --- |
| `src/ink.rs` | Where and when ink enters the water, and its colors |
| `src/sim.rs`, `src/fluid.wgsl` | The water and the ink in it |
| `src/render.wgsl` | Drawing |
| `src/gpu.rs` | The graphics device |
| `src/saver.rs` | Windows, timer and input |
| `src/settings.rs` | The Settings dialog |
| `src/options.rs` | Settings stored in the registry |
| `src/about.rs` | The About window |
| `src/picture.rs` | Saves a picture at each quality: `cargo test --release -- --ignored` |

## License

MIT; see [LICENSE](LICENSE).

Copyright (c) 2026 CodeGator
