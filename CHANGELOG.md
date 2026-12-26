# Changes

What is under a version here becomes the text of its release. Everything up to 0.4.0 is the history of
[Smooth](https://github.com/fursonek/smooth), from which Rancor was made.

## 0.6.0

### New

- **An island in the menu bar.** It is part of the upper edge, like the notch of a MacBook, and shows what goes on: the song, a timer, a
  download, the next appointment, your AI agents. A second thing gets a small island of its own. Point at it and it opens, with a room for
  what goes on, a shelf for files you drop on it, and a mirror. The charger, Caps Lock, the volume and whoever listens or looks show up in it
  for a moment. Black or glass, notch or pill, under *Settings → Island*.
- **Your iPhone next to the computer** (first version, off at first). Over Bluetooth, with nothing installed on the phone: its
  notifications, calls to accept or decline, its music, its battery, and messages to read and to write. Turn it on and pair it under
  *Settings → iPhone*. The sound of a call stays on the phone. It has not met a real iPhone yet, so
  [tell us](https://github.com/VanitasCaesar1/rancor/issues) how it goes with yours.
- **Files over Wi-Fi, with any phone** (off at first). Scan the square code and a page opens in the browser of the phone: photos, files and
  texts, both ways, inside your own network. Hold files over the island and drop them on *Send to the phone*.
- **Files instead of the Windows dialog** when a program wants to open or save something.
- **Windows side by side.** Pull a window to an edge, a corner or the bottom, or use Win and the arrow keys. Keep a set of windows under a name and
  bring it back later. A line around the window in front, other corners and matching title bars are there if you want them.
- **Red, yellow and green** over the buttons of the window in front, in the colour of its title bar. Off at first.
- **Three fingers on the touchpad:** up for all windows, down for those of the app, sideways for the desktops, and a pinch with four for Start.
- **Keys and wheel:** smooth scrolling in every program and Alt as the command key, both off at first, short words that become long texts, and emoji on Win+.
- **A desktop of its own**, off at first: icons that stay where they are, stacks, a quick look on Space, a glass menu, and a video as the wallpaper that
  rests while windows cover it. **Widgets** go on the desktop with or without it.
- **A lock screen**, off at first: the time, what plays and what comes next. When you move the mouse, Windows asks for the PIN as always.
- **Themes** keep the wallpaper, colours, pointer and sounds under a name, and can change at sunrise and sunset.
- **Activity Monitor**, and it can answer to Ctrl+Shift+Esc.
- **Clean-up** for the ads, suggestions and background things of Windows. Every switch goes back to exactly how it was.
- **Default apps** in one place, and folders from every program can open in Files.

### Better

- The dock leaves as soon as the pointer does, comes only when you go all the way to the edge, and its ends hold still while it grows.
- What needs an administrator asks once instead of every time.

All of this has its own switch, and quitting Rancor puts Windows back the way it was.

## 0.5.1

### New

- **A first minute worth having.** Three claws tear the old desktop open, the name falls into the gap, and the bar arrives on top. Then
  five short steps: the shape, the glass, what it may take over, and six keys to remember. Whatever you choose is on the screen at
  once. The claws close again when you are done. You can see it all again under *Settings → About → Welcome*.
- **One line to install it.** In PowerShell or Terminal: `irm https://vanitascaesar1.github.io/rancor/install.ps1 | iex`. It fetches the latest
  release from GitHub, checks it against its SHA-256 and sets it up for you only. The setup file is still there for everybody else.

### Better

- With *Reduce motion* in Windows the first minute fades instead of tearing.

## 0.5.0

The first version of Rancor.

### New

- A slim bar in one row along the top of the screen: short meters instead of rings, a battery you can read, and a wide pill with the
  song on one line, in the colour of its cover.
- A second style for the bar, under *Settings → Bar → Style*: **Mac**. A menu bar along the top with the app in front and menus for
  it, and a dock at the bottom that grows under the pointer, with a dot under what is open, badges, Downloads and the Recycle Bin.
  Its icons all have one shape, in colour or as clear glass. *Pill* stays as it was.
- **The menus of the app in front** in the menu bar. Classic programs show their own, with everything that is in them: submenus,
  ticks, and what cannot be chosen just now. Chrome, Edge, Firefox, VS Code, Terminal, Office, Discord, Spotify and more have
  menus made for them; anything else gets File, Edit and View. Left and right go from one to the next.
- **Notification Centre**, under the clock of the menu bar or with Win+N. What programs had to say lies in one pile per program, and
  below are widgets: music, calendar, weather, batteries, a world clock, screen time, to-dos, what you copied and the timer. *Edit
  widgets* puts them in your order.
- **Screenshots**, with Win+Shift+S or Print Screen. The screen stands still, menus and all, while you pull a box, point at a window
  or take all of it. Hold Space to carry the box along and Shift for a square; Enter takes the same box again. A window is taken whole even
  when something lies on it, and *In 5 s* leaves time to open something first. *Copy text* reads what is written there, on your own
  computer. The picture is copied, kept in *Pictures › Screenshots*, and waits in the bar to be dragged where it is wanted.
- **Drawing on pictures** in Preview: pen, highlighter, arrow, line, rectangle, oval, text, crop, and a blur for what is nobody's
  business. Everything drawn can still be moved, changed or undone. The original goes to the Recycle Bin when you save.
- A dock with all that belongs to it. Folders and files stand in it, and what is in a folder comes out as a fan, a grid or a list;
  its papers look out when it is pointed at. A minimised window flies into the dock and stays there as a small live picture, or goes
  into its app. The dock stands at the bottom, on the left or on the right. Pull its divider to resize it, pull things out to remove
  them, and drop files on an app, a folder, the bin or in between, where a gap opens for them. Recent apps stay for a while, a pale
  dot is for what runs without a window, and Win+T gives the dock the keyboard.
- *Settings* has become an app: Wi-Fi, Bluetooth, displays, sound, power, startup apps and more of Windows next to Rancor's own.
- **Files** and **Preview**, two apps in the same program. Files has icons, a list and columns next to each other, tabs,
  coloured tags that stay with a file when it is renamed or moved, search, undo, zip, drag and drop, and the space bar for a quick look. Preview shows pictures, film, sound, PDF, Markdown, code and text.
- **All windows at once**, with Win+Tab, from a corner of the screen, or for one app from its menu in the dock. The windows lift off
  from where they are and find a place next to each other, live. Click one, or use the arrows and Enter; Space takes a closer look,
  and the button on its corner closes it. At the top are the desktops: go to one, add one, drag a window onto one.
- The words of a song in the pill as they are sung. They come from [LRCLIB](https://lrclib.net), which is asked by title and artist,
  so this is off until you turn it on.
- The battery of headphones when they connect.
- Glass of three kinds: *Liquid Glass*, blurred as things move behind it; *Frosted*, which costs next to nothing; and one plain colour.
  *Automatic* goes by what the computer can do.
- Corners of the screen can do something: all windows, the desktop, search, the home panel, quick settings, or lock.
- A world clock. Name a city under *Settings → Weather and accounts*; the time comes from Windows, nobody is asked.
- Search has two sides: what was found, and next to it everything that can be done with the chosen one, with the keys for it.
  Ctrl+Shift+Enter runs as administrator, Ctrl+Enter shows the file in its folder, Shift+Enter opens another window and
  Ctrl+Shift+C copies the path. Pointing at a result chooses it, and an app that is open comes forward instead of starting again.
  Files that programs keep for themselves, such as `node_modules`, are left out, and searching the web is always within reach.
- Home is made of cards: the song, timer and focus, the latest of what was copied, to-dos and notifications, and the day. A card
  opens its list in place, Esc goes back, and the panel always fits the screen.
- A new kind of glass: a dark line outside, light gathered along the edge, and highlights that follow the light.
- The tint slider goes from nearly clear to nearly solid, and text stays readable all the way.
- Capsule tiles, light sliders and wide switches. The corners of panels follow what is in them.
- A name, an icon and a settings folder of its own.
- The first start asks which of the two styles you would like.
- `rancor-setup.exe` installs itself when it is opened. Copies from the release page look there for newer ones, and *Settings → About* has a switch
  for it.

### Lighter and faster

- When nothing moves, the screen rests. A long title used to go round for ever and the bars of the song never stood still, so
  Windows drew every frame of the screen for them. A title now passes by once, and again when pointed at.
- Far fewer wake-ups while idle, and about a fifth less memory after start.
- Menus are there as soon as the button is down. Keep it down, go on to a line and let go to choose it.
- Changing the style or the edge of the bar shows at once, and maximised windows no longer jump there and back.
- What is scrolled follows a finger on the touchpad at once, and gives a little at its ends.
- The icons of Start are there before it is opened, and panels open a little quicker.

### Better, from Smooth after 0.4.0

- Maximised windows no longer go under the bar.
- Icons in the notification area are kept, and can be used from the keyboard with Win+B.
- Pinned programs that did not open, now do. Monthly events show every date.

## 0.4.0

### New

- Win+V opens what you copied: texts, links, colours, files, and pictures large enough to see. Type to search, and Enter puts it
  right where you were typing. What you need often can be kept for good.
- A screenshot flies into the pill and waits there for a few seconds. Drag it into a chat or a folder, or point at it for a closer
  look and draw on it. It goes away by itself and stays in the list. If you would rather not see it, there is a switch under
  *Settings → Notifications*.
- Everything in the list can be dragged out into any program.

### Better

- The bar no longer comes out over a game or a video in full screen when the pointer gets to the edge of the screen.

## 0.3.1

### Better

- A program started from Start, from search or from the bar has the keyboard at once. Before, you often had to click into it first,
  most of all with browsers.

## 0.3.0

### New

- The menu of an app in Start and in search opens the location of its file, and uninstalls it after a question. Apps from the Store
  also have a way to their settings there.
- The menu of an app on the bar opens the location of its file too.

### Better

- Menus over a panel are frosted, so that the text under them no longer shines through.

## 0.2.0

The first version to download, and the first that can replace itself with the next one.

### New

- Smooth looks for new versions. The pill says when there is one, a click shows what is new, and one more click brings it. If the
  new version does not start, the old one takes its place again.
- Windows can be moved by dragging their preview out of the bar, also to another screen.
- The agents of T3 Code can speak up in the pill when they need an answer. It is off until you switch it on under Notifications.
- Apps found by searching can be pinned to Start.

### Better

- Alt+Tab lays windows out wider than tall, so two or three of them are next to each other.
- A bar that hides comes back faster, and spreads out from where the pointer is.
- AI limits take less room: small rings on the bar, everything else after a click.
