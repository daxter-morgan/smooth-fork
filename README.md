<p align="center"><img src="docs/images/banner.webp" width="100%" alt="The bar over three wallpapers: its glass takes their colours while the pill shows music, a message and the volume"></p>
<h1 align="center">Smooth</h1>
<p align="center">A shell for Windows 11: a floating bar of glass islands, and one pill that grows into whatever you need.</p>

![Dark theme: quick settings, home panel and Start above the bar](docs/images/dark.jpg)

Smooth takes the place of the taskbar, the Start menu, Alt+Tab and the quick settings. It is one native program
written in Rust, drawn by the compositor that Windows itself uses. No browser engine, no background service, no account.

> **This is a fork** of [Smooth](https://github.com/fursonek/smooth) by fursonek and contributors, with changes of its own since
> version 0.4.1. It runs, and it is careful with your taskbar, but it has been used on very few computers so far. `smooth --try` starts it next to the normal taskbar and changes nothing.

## What it does

**The bar** has one island per thing: apps, date and weather, a system monitor, audio and video, wellness, events, a journal, a language to learn, meditation, bookmarks, GIFs, a randomizer, a pet, cameras, Twitch, YouTube, a VPN switch, Docker, AI plan limits, GitHub
activity, screen time, wallpaper, and a link to the apps that start with Windows. Open apps come first. After a line
and an arrow come the pinned ones, hidden until you press the arrow; one that runs is always there. Drag islands and apps to reorder them. *Settings → Islands* sets how much each island
shows, only its icon, the usual, or all details, and which parts it has in which order. Icons grow under the pointer, windows show live
previews that can be dragged to where the window should go, a program that wants you turns amber. It appears on every
screen, at the bottom or at the top, and on the left, in the middle or on the right. It can hide by itself, always or only
while a window reaches it: touch the edge of the screen and it comes out from under the pointer, spreading to both
sides.

A click on the time copies it, just as it stands there. *Settings → General* has a dozen ways to write time and date, and takes a format string of
your own with the letters Microsoft uses in .NET and PowerShell, such as `dddd, MMMM d, yyyy h:mm tt`. The time can stand on the main island too.

Containers keep the bar tidy: *Settings → Islands* makes as many as you like, each with its own name and the islands you choose. They stay open until you close them, or close by themselves when you go on to another island.
Click one on the bar to see its islands side by side, and again to hide them. If they do not all fit, the last
part of it goes on to the next ones.

The wellness island counts how long you have been sitting, how long a video has been playing and how long you have looked at the
screen, and reminds you of water and of anything else you add. It cannot see you: every now and then it asks whether you still
sit, and five minutes away from the computer count as having got up.

The events island is for what comes round: an oil change, a check-up, a filter. Write *oil change in 3 months* and it is in the
calendar every three months, and says so when it is near, until you switch it off. Both lists are encrypted on the disk.

The language island shows a sentence in the language you choose, and another one after a while. Pointing at it tells what it means;
the speaker button reads it aloud, and nothing else does, if Windows has a voice for that language (*Settings → Time & language → Speech → Manage voices*).

The bookmarks island lists what is saved in Brave, Chrome, Edge, Vivaldi, Opera, Arc, Firefox and their kin, with the same folders. Type to
search all of them at once; a link opens in your default browser. They are only read, each time the panel opens. Only pages of the web are listed.

The GIFs island looks for GIFs, stickers and pictures at KLIPY, GIPHY or Wikimedia Commons. Click one to copy it: a GIF is copied as a file, so that it keeps
moving where you paste it, a still picture as a picture. Its other buttons copy the link or put it on the screen, above everything else, where clicks go through it. *Move*
in the panel lets you drag it, turn the wheel to change its size, and double-click to fix it again. You can also paste the `https://` address of a picture or the path of a file. KLIPY and GIPHY need
a free key of your own (*Settings → Services*), Wikimedia Commons does not; what you find there has an author and a licence, which are shown when you point at it.

The randomizer leaves it to chance: a wheel with the options you type in, one to twelve dice with four to twenty sides, a coin, one
to three cards, and passwords. Every option has the same chance; the numbers come from Windows' own source for
cryptography. Only the cards are chosen by you: draw or write something on the canvas, and the number and lengths of your strokes, the size,
place and slant of it all, its turns and corners and the time it took become one number, which says which of all possible orders of cards
you pull. That works the same with any deck. *Introspection* calls the cards 1st, 2nd and 3rd pull, *Prediction* past, present and future. A password is made of what you allow, without look-alikes such as `1 l I |` and `0 O o` if you like. Copying it marks it so
that clipboard histories leave it out, and Smooth forgets it when the panel closes. It is animated even if
animations are off in Windows, unless you switch that off under *Settings → Islands*.

The pet is a dog, a cat, a bird or a pony: Chewy, Luca, Mango or Miles. Only their shadows are there until you buy them. A pet gets hungry, bored and lonely with time, and says so in a
bubble above the bar, or just makes a noise; nothing worse ever happens to it. All that you have are out on the meadow and need you, and the one you choose is seen on the bar.
A pet can go to the stable, where it needs nothing; it stays for a week, and coming back costs half its price. Clicks
earn Wuwabucks, which buy pets and food; rub it from side to side, and play its own game by clicking at the right moment, which pays well but makes it hungry. If you allow it, typing in any program earns too:
Smooth then counts how many keys are pressed, and neither looks at which ones nor keeps anything but the number. It can be told to be
quiet or to keep still under *Settings → Islands*.

Services have islands of their own, and a page in the settings, *Services*:

- **Cameras** opens the live view of Ring, or any page of your own, in a small window above the bar. Pages have to be https, unless they are in your
  own network. Blink has no live view for browsers. This needs WebView2, which is part of Windows 11.
- **Twitch** shows who is live among those you follow. It takes a free Client ID: register a *Public* program at
  [dev.twitch.tv](https://dev.twitch.tv/console/apps/create), paste the ID, and confirm the code. The key to the account is kept encrypted.
- **YouTube** shows new videos and broadcasts of the channels you add, without an account or a key. News may take a quarter of an hour or so.
- **ExpressVPN** shows whether it is on, switches it, and starts it if need be, through the `expressvpnctl` that comes with it.
  ExpressVPN's own notifications are hidden meanwhile, also in Windows; *Settings → Services* brings them back.
- **Docker** lists the containers of Docker Desktop, running and idle, and starts, stops and restarts them, or opens their page. It talks to
  the engine on this PC only, over its local pipe, and never deletes anything unasked: a container made with `--rm` takes a second click to stop.

The meditation island plays white, pink and brown noise, waves, rain and tones from 40 to 963 Hz, all made on the spot, and any
recording in *Smooth Sounds* in your user folder, over and over until the time you set is up.

The journal has a page for every day. It saves itself while you write, as a Markdown file in *Documents\Smooth Journal*,
in a folder for each day such as `2026.12.25`,
which any program can open; it is not encrypted, and it stays when you remove Smooth. If your Documents are in OneDrive, so is the journal;
the settings can put it elsewhere. A voice note is recorded next to it and then
written down on this PC: by Windows, or much better by [Whisper](https://github.com/ggml-org/whisper.cpp), which the journal
offers to download once (200 MB, checked against a fixed SHA-256). Above the page are a word for the day, a tarot card, the sign and
season of the sun and the phase of the moon; *Settings → Islands* chooses which, their order, and the folder.

*Settings → General → Cards* decides about the cards in the journal and the randomizer: the tarot, with the star signs and the moon, a deck of
fifty Christian saints without them, or none of it all. The tarot is the [deck of 1909](assets/tarot), and the saints are
[old paintings](assets/saints), all in the public domain or given to it. For your own cards, put pictures into *Smooth Tarot* or *Smooth Saints* in your user folder.

The audio and video island shows the output, the microphone, the camera and the screens. One click turns off every microphone, or
the camera, for all programs and until you turn it on again. For the camera Windows asks permission the first time; then a copy of Smooth in
*Program Files*, which other programs cannot change, and a task named *Smooth camera* do it without asking. Any program of yours could start that task, but
all it does is turn cameras on and off. Removing Smooth removes both. A helper in the background that holds on
to it is ended; a program with a window is left alone, and you are told its name; the panel changes devices, the sample rate and bit depth of the output, how the screens
share the picture, and how fast they refresh.

The system monitor holds the processor, memory, disks and network in one island. A click
on a part opens more about it. For the processor and memory that includes the programs that take the most, and a click on one offers to quit it, or to end it if it no longer answers.

**It answers to the touch.** Icons give way when pressed and hop when they open something, until its window is there. Buttons
light up from the point of the click, islands rise to meet the pointer. There is a calm style without the bounces, and
three speeds.

**The pill** in the middle shows what matters now: the music with a live sound wave, a running timer, the next event, a
notification, a few words such as “Copied”, a volume change, a microphone or camera in use, a login code to copy. Click it and it becomes the home panel:

- player with seeking, timer and focus mode;
- stash: the last things you copied, and files you dropped on the pill, ready to be dragged out again into any program;
- to-do list, notifications, calendar. “Dentist at 3 pm tomorrow” is enough to add an event.

**Notifications** follow your rules. *Settings → Notifications* decides for each kind, and for each program, whether it shows on
the bar, whether it makes a sound, and whether it may do so during quiet hours.

**What you copied** opens with <kbd>Win</kbd>+<kbd>V</kbd>: texts, links, colours, files, and pictures you can actually see.
Type to search, arrows to choose, and <kbd>Enter</kbd> puts it right where you were typing. What you use often can be kept for good.

**A screenshot** flies into the pill and waits there for a few seconds. Drag it straight into a chat or a folder, or point at it for a
closer look and draw on it. If you do nothing, it goes away by itself, and is in the list if you need it later.

![The clipboard list and a screenshot in the pill](docs/images/clipboard.jpg)

**Start and search** open with the Windows key: apps, Steam games, settings, files, sums, a few words with a meaning
of their own (`timer 10`, `yt lo-fi`, `gh rust`), and the web. A right click on an app pins it, runs it as administrator, shows where
its file is, or uninstalls it.

**Alt+Tab** shows live windows. Type to filter, press a number to jump, Delete to close.

**AI plan limits** of all your accounts are one small mark on the bar, a ring for each that empties as the plan is used,
quiet until little is left. A click shows how much of every limit is left, when it starts over, and whether it will last at
this pace. The numbers come from what other programs keep on your computer: [T3 Code](https://github.com/pingdotgg/t3code)
(every account you use in it), Claude Code, Codex, or [any file or address of your own](#limits-from-anywhere).

**Agents.** If you let several of them work in T3 Code, the pill can tell you when one is done, has a question or needs your
permission, and a click opens that thread. Off until you switch it on under *Notifications*.

**Quick settings** hold Wi-Fi, Bluetooth, sound output, a volume for every app, brightness (external monitors too), power
mode, colour picker, night light, and the icons other programs keep in the notification area.

![Light theme: weather, home panel and Start](docs/images/light.jpg)

Colours follow the wallpaper. There is a dark and a light theme, English and Polish, keyboard control everywhere, names
and values for screen readers, and no movement when Windows is told to show no animations.

| Keys | |
|---|---|
| <kbd>Win</kbd> | Start and search |
| <kbd>Win</kbd>+<kbd>1</kbd>…<kbd>9</kbd> | that app on the bar; with <kbd>Shift</kbd> a new window |
| <kbd>Win</kbd>+<kbd>A</kbd> | quick settings |
| <kbd>Win</kbd>+<kbd>B</kbd> | focus the first notification-area icon in quick settings. Use the arrows to choose one and <kbd>Shift</kbd>+<kbd>F10</kbd> or the Menu key to open its menu |
| <kbd>Win</kbd>+<kbd>V</kbd> | what you copied; <kbd>Ctrl</kbd>+<kbd>Enter</kbd> copies it without pasting, <kbd>Ctrl</kbd>+<kbd>P</kbd> keeps it, <kbd>Ctrl</kbd>+<kbd>Tab</kbd> shows only pictures, texts or files |
| <kbd>Alt</kbd>+<kbd>Tab</kbd> | windows |
| middle click on an app | new window |
| drag a window's preview | move the window there, also to another screen; <kbd>Esc</kbd> puts it back |
| right click | menu; <kbd>Shift</kbd>+right click on a notification-area icon ends its program |

Each of these can be handed back to Windows in the settings.

To show the bar on the main monitor alone, turn off *Settings → Bar → On every screen*.

## Your taskbar always comes back

Replacing a part of the system is only acceptable if it can never leave you without one.

- What the taskbar was like is written down **before** it is hidden.
- A second, tiny process waits for the first. When Smooth quits, crashes or is killed, even together with its process tree, that one
  puts the taskbar back. After a crash it also starts Smooth again, unless it had been running for less than a minute.
- No system file is touched, nothing is injected into other programs, no administrator rights are needed.
- If all else fails: `smooth --restore`.

## Getting it

Download `Smooth-Setup-….exe` from the [latest release](https://github.com/daxter-morgan/smooth-fork/releases/latest) and open it.
It installs Smooth for your account, without administrator rights, and starts it. The first time it asks which islands you want,
with a line about each; without a choice of your own you get the system monitor, audio and video, wellness, the journal, meditation and
the randomizer. All of them can be switched on, off and set up later under *Settings → Islands*.

**To update,** download the newest installer and open it. It replaces the older version, keeps your settings, and never puts an older version
over a newer one.

**What it checks.** Before it changes anything, the installer compares the SHA-256 of the program it carries with the one from when it was
packed, and its own with the one GitHub keeps for the release. If either is different it stops; without a connection it says so and asks.
To check the file yourself before you open it, compare this with `SHA256SUMS.txt` of the release:

```
Get-FileHash .\Smooth-Setup-V1.8.exe
```

`smooth.exe` alone is there too, for trying it without installing:

```
smooth.exe --try        beside the Windows taskbar, no keys taken
smooth.exe              the real thing
smooth.exe --install    copies it to your programs, with a shortcut
```

The file is not signed, so Windows may warn about it the first time. To build it yourself, get [Rust](https://rustup.rs) and the
Visual Studio C++ build tools, and run `cargo build --release`; the program is then in `target\release`.

`--quit` ends it, and `--uninstall` (or *Installed apps* in Windows) removes it. Settings, to-dos and the rest live in
`%LOCALAPPDATA%\Smooth`; `config.toml` can be edited by hand.

Needs Windows 11 on x64. So far it has run on one build of Windows, 26300.

Smooth does not look for new versions by itself in this fork. `UPDATES` in `crates/core/src/release.rs` is the switch.

## What it costs

Release build, Ryzen 7 9800X3D, Radeon RX 7900 XTX, Windows 11 build 26300, December 2026:

| | |
|---|---|
| Program file | 3.1 MB, nothing beside it |
| From starting it to seeing the bar | 120–150 ms |
| Private memory, one 1080p screen | 25 MB; 36 MB after Start has shown its apps |
| Private memory, three screens | 37 MB |
| Processor while nothing is touched | 0.4–0.9 % of one core (of sixteen), with the processor, memory and disks in the system monitor |
| The guard process | under 1 MB |

The interface sleeps between events, and the compositor moves things at the refresh rate of each screen without it. Processor
time at rest comes from reading the load for the system monitor every two seconds, and from the sound wave while music plays.

## Privacy

There is no telemetry and no account. Smooth talks to the network only for what you switch on:

| | |
|---|---|
| Weather | what you type to find your town, then its coordinates, to [Open-Meteo](https://open-meteo.com) |
| GitHub activity | your public contributions page, once you enter a user name |
| Calendars | the `.ics` addresses you add |
| AI plan limits | the `https://` addresses you add, if any |
| GIFs | what you type, to the service you search, and the pictures it finds; those on your screen are fetched again at the start |

Login codes are found by looking at notifications on your computer, and stay there. The clipboard list, pictures included, is
a folder on your computer and nothing else. The list, the codes, the pictures and the addresses of your calendars are encrypted with a key that Windows keeps
for your account, so other accounts and whoever finds the disk or a backup cannot read them; programs you run yourself could. It can be switched off, and leaves out what password managers mark as private. AI plan limits come from files T3 Code and Codex keep on your computer and from the
status line of Claude Code, which you can connect in the settings; Smooth never signs in anywhere for them. The pictures of
people in notifications come from the list of notifications Windows keeps.

## Limits from anywhere

*Settings → AI limits → Something else* takes the path of a JSON file or an `https://` address. Whatever can write this
can put a limit on the bar:

```json
{
  "name": "Budget",
  "windows": [{ "label": "Tokens", "used": 40, "of": 200, "resets_at": "2027-02-01", "minutes": 43200 }]
}
```

`used` is a percentage unless there is an `of`. `resets_at` is a date or Unix seconds, `minutes` is how long the limit runs; both
may be left out. For several accounts, give a list of these, or `{"accounts": [...]}`. The file is read again every few minutes.

## Known limits

- Virtual desktops and Win+Tab stay with Windows.
- GIFs on the screen are covered by games that take the whole screen for themselves (*exclusive full screen*); borderless ones are fine.
- Night light and casting have no public interface, so those tiles open the page Windows has for them.
- While a program that runs as administrator is in front, Windows keeps its keys from normal programs, so the Windows key and
  Alt+Tab behave as usual there.
- Some parts have only been tested with made-up data, because the computer they were written on does not have the hardware:
  battery, laptop brightness, joining a Wi-Fi network.
- Not tried at all: touch screens, input method editors, games in exclusive full screen, ARM64.

## The code

| | |
|---|---|
| [`crates/motion`](crates/motion) | springs that can be interrupted at any moment |
| [`crates/shapes`](crates/shapes) | colours, palettes from a wallpaper, rectangles |
| [`crates/compose`](crates/compose) | glass, shadows, text and springs on the Windows compositor |
| [`crates/core`](crates/core) | everything decided without asking Windows; fully unit-tested |
| [`crates/platform`](crates/platform) | windows, sound, media, notifications, network, taskbar |
| [`crates/setup`](crates/setup) | the installer: checks the sums, then installs or updates |
| [`crates/shell`](crates/shell) | the program |

[docs/DESIGN.md](docs/DESIGN.md) explains how it works and why. [CONTRIBUTING.md](CONTRIBUTING.md) says how to change it.
The film and the banner above are code too: see [`film`](film).

## Licence

The program is free software under the [GNU GPL, version 3](LICENSE). `motion`, `shapes` and `compose` can be used in anything, under
MIT or Apache 2.0. Weather data by [Open-Meteo](https://open-meteo.com), CC BY 4.0.

Smooth is an independent project, not affiliated with or endorsed by Microsoft. Windows is a trademark of Microsoft.
