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
| Hot Corner | Resting the mouse here starts the screen saver |
| Cold Corner | Resting the mouse here keeps Windows from starting it |
| Corner Wait | How long the mouse rests before the hot corner acts |
| Not while something is full screen | The hot corner waits during full screen programs and presentations |
| Dim and slow down on battery | Dimmer, and half as much work, while unplugged |

<img alt="The Settings window" src="docs/images/settings.png" width="304">

## Switches

| Switch | Does |
| --- | --- |
| `/s` | Run full screen on every monitor |
| `/p <handle>` | Draw in the preview box |
| `/c` or none | Show the settings |
| `/w` | Watch the hot corner |
| `/x` | Remove the Run key entry, for the uninstaller |

## Hot corner

Choose a corner in Settings and press OK. A small background process (`/w`) then watches the mouse,
and is added to your Run key so that it starts when you sign in. Choosing "Off" for both corners
removes it, and so does uninstalling, for the person who uninstalls. Starting the screen saver this
way does not lock the computer.

Only one CodeGator screen saver runs at a time, so two hot corners on the same spot start just one.
If Windows then starts its own screen saver, the one from the hot corner makes way for it.

## Battery

With **Dim and slow down on battery**, the screen saver is dimmer and takes half as many steps,
each twice as long, while the computer is unplugged. If it starts that way, it also uses Low
quality.

## Where things are

| Path | Holds |
| --- | --- |
| `src/ink.rs` | Where and when ink enters the water, and its colors |
| `src/sim.rs`, `src/fluid.wgsl` | The water and the ink in it |
| `src/render.wgsl` | Drawing |
| `src/gpu.rs` | The graphics device |
| `src/saver.rs` | Windows, timer and input |
| `src/solo.rs` | Keeps CodeGator screen savers from running on top of one another |
| `src/hotspot.rs` | The hot corner watcher |
| `src/host.rs` | Whether the computer is on its battery |
| `src/settings.rs` | The Settings dialog |
| `src/options.rs` | Settings stored in the registry |
| `src/about.rs` | The About window |
| `src/picture.rs` | Saves a picture at each quality: `cargo test --release -- --ignored` |

## License

MIT; see [LICENSE](LICENSE).

Copyright (c) 2026 CodeGator
