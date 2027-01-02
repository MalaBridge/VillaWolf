<p align="center"><img src="docs/pictures/banner.svg" alt="VillaWolf: music notation, guitar and new music" width="100%"></p>

A music-notation editor for Linux and Windows. It brings traditional notation, guitar notation and new music together
in one place. It works offline and needs no account.

**[Download the latest version](https://github.com/MalaBridge/VillaWolf/releases/latest)** for Windows
(`setup.exe`), Debian and Ubuntu (`.deb`) or any other Linux (`.tar.gz`).

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/pictures/app-day.png">
  <img src="docs/pictures/app-night.png" alt="The VillaWolf window with the sample score Night March: clarinet, drums, and guitar with tablature">
</picture>

It opens Finale, MuseScore, MusicXML, Guitar Pro and MIDI files, and exports PDF, PNG, SVG, MusicXML, Guitar Pro, MIDI
and WAV.

## Build it yourself

You need a current Rust toolchain (https://rustup.rs). In this folder:

    cargo run --release

Linux also needs these packages to build:

| System | Packages |
| --- | --- |
| Debian, Ubuntu | build-essential pkg-config libasound2-dev |
| Fedora | gcc pkgconf-pkg-config alsa-lib-devel |
| Arch, Omarchy | base-devel alsa-lib |

File windows on Linux use the desktop portal (`xdg-desktop-portal`), which most desktops already run.
To build without ALSA, add `--no-default-features`: everything works except live sound and MIDI keyboards.

`sh packaging/install.sh` builds VillaWolf and adds it to your Linux application menu.

On Windows, `tools\denigma\build.cmd` and then `packaging\windows\build.cmd` make one file, `villawolf-setup.exe`,
that installs everything for the person who runs it.

## First steps

- The comma key finds any command by name. The shortcuts follow Sibelius; **Customise keyboard shortcuts** in the File menu changes any of them.
- Click a bar, press `N`, choose a length on the number pad (`4` is a quarter note), then type letters A to G.
- The digits above the letters add intervals: `3` a third above, `Shift+3` a third below.
- The keypad has the six Sibelius pages on `F7` to `F12`, in the places of the number pad.
- The mixer (`M`) plays with **MIDI sounds** or **Lobo Sounds**, VillaWolf's own players made from recorded notes, or
  with **Loba Cero** from the VillaWolf Suite, when it is installed.
- `F1` opens the searchable help. **Feature status** separates what works, what is basic and what is planned.

## From a terminal

    villawolf score.vwolf
    villawolf --export score.pdf score.vwolf        (pdf png svg musicxml gp mid wav vwolf)
    villawolf --screenshot out.png
    villawolf --self-test out.json

## Where your things are

Settings, recovery copies and backups are in `~/.local/share/villawolf` on Linux (or `$XDG_DATA_HOME/villawolf`)
and in `%APPDATA%\VillaWolf` on Windows. Set `VILLAWOLF_DATA` to use another folder.

## What has been tested

- **Windows 10:** the automatic tests (`cargo test`), the scripted self-test, every export, and the PDF in Windows' own
  reader.
- **Linux:** every version is built, installed and opened on Ubuntu by the release build. Used on Q4OS (Debian 13).
- **Not tried with real equipment:** MIDI keyboards, screen readers, printers.

More: [FORMAT.md](FORMAT.md) (project files), [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) (how the code is arranged),
[MECHANICS.md](MECHANICS.md) (every value that shapes behaviour), [CREDITS.md](CREDITS.md).
