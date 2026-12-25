# Rancor

A glass shell for Windows 11: a floating bar of islands, and one pill that grows into whatever you need. It takes the place
of the taskbar, the Start menu, Alt+Tab and the quick settings. One native program written in Rust, drawn by the compositor
Windows itself uses.

**Rancor is a modified version of [Smooth](https://github.com/fursonek/smooth) by fursonek and contributors**, forked on
25 December 2026 from commit `b814982`. What has changed since is in [CHANGELOG.md](CHANGELOG.md) and in the history of this
repository. It is not endorsed by the authors of Smooth.

## What is different

- Glass with depth: a dark line outside, light gathered in the edge, highlights where the light comes in and goes out.
- Two styles: *Pill*, one row of islands around the pill, and *Mac*, a menu bar with a dock. The menus of the
  program in front stand in the bar. Classic programs have theirs read as they are; for browsers, editors and others that draw
  their own, Rancor knows the menus and presses the keys for them.
- Mission Control, a Notification Centre with widgets, corners of the screen that do something, and screenshots of an area, a window or
  the text on the screen.
- Files, with columns, tabs and coloured tags, and Preview, which also draws on pictures.
- One slider from clear to tinted. However clear the glass, text on it keeps a contrast of at least 4.5 : 1; a test makes sure.
- Round controls: capsule tiles, light sliders, wide switches, panels whose corners follow what is in them.
- Its own name, icon, settings folder and shortcuts, so it can be installed next to Smooth. Only one of them should replace
  the taskbar at a time.
- It never looks for updates, because it has no releases yet.

## Using it

```
rancor.exe --try        beside the Windows taskbar, no keys taken
rancor.exe              the real thing
rancor.exe --install    copies it to your programs, with a shortcut
rancor.exe --quit       ends it, the taskbar comes back
rancor.exe --restore    brings the taskbar back if all else fails
rancor.exe --files      a window of Files; a folder can follow
rancor.exe --preview    a file in Preview
rancor.exe --draw       draw on a picture
```

In the dock: Win+T for the keyboard, Ctrl+click shows an app in its folder, Alt+click hides the app in front, Ctrl+Alt+click all
others, Shift+click opens another window, and the wheel shows its windows.

Settings live in `%LOCALAPPDATA%\Rancor`. Needs Windows 11 on x64.

## Building

Rust and the Visual Studio C++ build tools. `cargo build --release -p rancor-shell`, then look in `target\release`.
[docs/DESIGN.md](docs/DESIGN.md) explains how it works, [CONTRIBUTING.md](CONTRIBUTING.md) how to change it.

## Licence

[GNU GPL, version 3](LICENSE), like Smooth. `motion`, `shapes` and `compose` are under MIT or Apache 2.0. Weather data by
[Open-Meteo](https://open-meteo.com), CC BY 4.0. Not affiliated with Microsoft or Apple.
