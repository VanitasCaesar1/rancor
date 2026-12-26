# Rancor

A glass shell for Windows 11. It takes the place of the taskbar, the Start menu, Alt+Tab, the quick settings and the notification centre,
and brings its own files, preview and screenshots. One small native program written in Rust, drawn by the compositor Windows itself uses.

**[Have a look at it](https://vanitascaesar1.github.io/rancor/)** · [Trailer](https://vanitascaesar1.github.io/rancor/#film) · [Download](../../releases/latest) · [What has changed](CHANGELOG.md)

[![The trailer, 40 seconds](site/img/film.jpg)](https://vanitascaesar1.github.io/rancor/#film)

![A menu bar, a dock and the Notification Centre](docs/images/desk.jpg)

<sup>The pictures of the desktop are drawn by Rancor itself with made-up data (`rancor --render desk`).</sup>

## Install

Open *Terminal* or *PowerShell* and paste this line:

```powershell
irm https://vanitascaesar1.github.io/rancor/install.ps1 | iex
```

It fetches the latest release, compares it with its SHA-256 and installs it. [Read it first](site/install.ps1) if you like; it is short.

Or do it by hand:

1. Get `rancor-setup.exe` from the [latest release](../../releases/latest) and open it.
2. Windows may say that it does not know the publisher, because the file is not signed. Choose *More info*, then *Run anyway*. If you would rather
   check first, compare the SHA-256 shown next to the file on the release page with `Get-FileHash rancor-setup.exe`.

Either way it installs for you only and needs no administrator. To remove it, use *Installed apps* in Windows; the taskbar comes back. Just curious? Download
`rancor.exe` instead and start it with `--try`: it then stands next to the taskbar and takes no keys.

Needs Windows 11 on x64.

## What it does

- **Two styles.** *Mac* has a menu bar along the top, with the menus of the app in front, and a dock with magnification, folders that fan out, live
  minimised windows and drag and drop. *Pill* is one row of floating islands around a pill that grows into whatever you need.
- **An island** in the middle of the menu bar for what goes on: the song, a timer, a download, the next appointment. It opens into a shelf for
  files and a mirror.
- **Your phone.** An iPhone brings its notifications, calls, music and messages over Bluetooth (first version). Any phone sends and fetches files, photos
  and texts over your own Wi-Fi, in its browser. Both are off at first.
- **Windows side by side**, by the mouse or with Win and the arrow keys, and whole layouts under a name. Three fingers on the touchpad for all windows,
  those of an app, and the desktops.
- **Search** on Win: apps, files, windows, settings, sums and the web, and next to each result everything that can be done with it.
- **All windows at once** on Win+Tab, live, with your desktops at the top.
- **Notification Centre** on Win+N: one pile per program, and widgets for music, calendar, weather, batteries, world clock, screen time, to-dos and more.
- **Screenshots** on Win+Shift+S: an area, a window, the screen, or the text on it.
- **Files** with icons, list, columns, tabs, coloured tags and a quick look on Space. **Preview** for pictures, film, sound, PDF, Markdown and code,
  with a pen, arrows, text, crop and blur.
- **What you copied** on Win+V, a home panel, a timer with focus, lyrics, headphone batteries, and a settings app for Rancor and Windows alike.
- **More of Windows, if you want it:** a desktop with stacks, widgets and moving wallpapers, a lock screen, themes that change with the sun, an activity
  monitor, red, yellow and green window buttons, Alt as the command key, and a clean-up of ads that can be undone.
- **Glass to your taste**, from liquid to frosted to one plain colour, and from clear to tinted. However clear, text on it keeps a contrast of at least
  4.5 : 1; a test makes sure.

| | |
|---|---|
| ![Search in the light look](docs/images/find.jpg) | ![Drawing on a picture in Preview](docs/images/draw.png) |
| ![Files](docs/images/files.png) | When nothing moves, nothing is drawn. *Automatic* picks the glass by what the computer can do, so an older laptop gets the frosted kind. |

## What goes online

Copies from the release page ask GitHub a few times a day whether there is a new version; nothing installs by itself, and there is a switch for it. A copy
you built yourself never asks. Everything else is off until you turn it on: weather, lyrics, calendars, GitHub contributions, and
pictures of the apps on your iPhone, which come from Apple. The page for the phone is reachable only in your own network, under a secret address, and is not encrypted. There is no
account and nothing is measured or reported. Settings and lists stay in `%LOCALAPPDATA%\Rancor`.

## Known limits

- It works with parts of Windows that Microsoft does not document, so a large update of Windows can break something. `rancor --restore` always brings the
  taskbar back, and if Rancor ends by itself, that happens on its own.
- Browsers, editors and many others draw their own menus, which nobody else can read. For those Rancor knows the usual menus and presses the keys.
- A few things stay with Windows: Win+L, the sign-in with its PIN, and the prompts of the administrator.
- The sound of a call on the iPhone cannot come to the computer, and AirDrop only speaks to Apple devices.
- Only one program should replace the taskbar at a time.

## Options

```
rancor.exe              start, or open the settings of the running copy
rancor.exe --try        beside the Windows taskbar, no keys taken
rancor.exe --install    copy it to your programs, with a shortcut
rancor.exe --quit       end it, the taskbar comes back
rancor.exe --restore    bring the taskbar back if all else fails
rancor.exe --files      a window of Files; a folder can follow
rancor.exe --preview    a file in Preview
rancor.exe --draw       draw on a picture
```

In the dock: Win+T for the keyboard, Ctrl+click shows an app in its folder, Alt+click hides the app in front, Ctrl+Alt+click all
others, Shift+click opens another window, and the wheel shows its windows.

## Building

Rust and the Visual Studio C++ build tools. `cargo build --release -p rancor-shell`, then look in `target\release`.
[docs/DESIGN.md](docs/DESIGN.md) explains how it works, [CONTRIBUTING.md](CONTRIBUTING.md) how to change it.

## Where it comes from

**Rancor is a modified version of [Smooth](https://github.com/fursonek/smooth) by fursonek and contributors**, forked on
25 December 2026 from commit `b814982`. What has changed since is in [CHANGELOG.md](CHANGELOG.md) and in the history of this
repository. It is not endorsed by the authors of Smooth. It has its own name, icon, settings folder and shortcuts, so both can be installed.

[GNU GPL, version 3](LICENSE), like Smooth. `motion`, `shapes` and `compose` are under MIT or Apache 2.0. What else is inside, and under which licence,
is in [docs/THIRD-PARTY.txt](docs/THIRD-PARTY.txt). Weather data by [Open-Meteo](https://open-meteo.com), CC BY 4.0. Not affiliated with Microsoft or Apple.
