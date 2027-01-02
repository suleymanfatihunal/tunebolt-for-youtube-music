<div align="center">

<img src="docs/images/hero.webp" alt="TuneBolt, an unofficial YouTube Music desktop app: home page, lyrics that follow the song, and the miniplayer" width="100%">

# TuneBolt for YouTube Music

**A light, native YouTube Music player for your desktop. Written in Rust, with no browser inside.**

[![Latest release](https://img.shields.io/github/v/release/suleymanfatihunal/tunebolt-for-youtube-music?style=flat-square&color=d90429&label=release)](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/suleymanfatihunal/tunebolt-for-youtube-music/total?style=flat-square&color=d90429)](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases)
[![Tests](https://img.shields.io/github/actions/workflow/status/suleymanfatihunal/tunebolt-for-youtube-music/test.yml?branch=main&style=flat-square&label=tests)](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/actions/workflows/test.yml)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-1f1f23?style=flat-square)](LICENSE)

### [⬇ Download for Windows](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest/download/TuneBolt-setup.exe)

[Portable .exe](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest/download/TuneBolt.exe) · [Mac (.dmg)](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest/download/TuneBolt.dmg) · [Linux and all files](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest)

English | [Türkçe](README.tr.md)

</div>

Most YouTube Music desktop apps are the website in a browser window. TuneBolt isn't. One small program draws the pages, plays the sound and talks to YouTube Music itself.

- **Light.** About 20 MB of memory on the home page and 22 MB while a song plays, with around 2% of one processor core.<sup>1</sup>
- **Familiar.** Home, Explore, Library, search, artists, albums and playlists sit where you expect them.
- **Yours.** Seven layouts, your own themes, a ten-band equalizer and 23 languages.

<sub><sup>1</sup> Private working set, Windows, Xeon E-2244G, 1280×820 window, signed out, measured on 28 December 2026 with the last build before 1.0. Lyrics and music videos use more processor time.</sub>

## Screenshots

| Showcase layout | Poster layout |
| --- | --- |
| <img src="docs/images/showcase.webp" alt="Showcase layout: the cover fills the player, lyrics on the left"> | <img src="docs/images/poster.webp" alt="Poster layout: large song title and the queue"> |

| Light mode | Equalizer |
| --- | --- |
| <img src="docs/images/light.webp" alt="YouTube Music home page in light mode"> | <img src="docs/images/equalizer.webp" alt="Sound settings with a ten-band equalizer and presets"> |

<sub>The songs, artists, covers and lyrics in the pictures are made up.</sub>

## Features

**Listening**
- Queue, shuffle, repeat, similar songs when the queue ends, and switching between a song and its video
- Lyrics that follow the song, word by word where the timing exists; click a line to jump to it
- Translation of the lyrics and their reading in Latin letters
- Ten-band equalizer with presets, even loudness, speed and pitch, Sing mode, looping a part of a song, sleep timer
- Listening together with up to 16 people (early: so far tried only between copies on one computer)

**Your music**
- Your library, likes and history after you sign in; create, edit, sort and reorder playlists
- Import of public Spotify playlists and albums, ListenBrainz scrobbling

**On your desktop**
- Miniplayer that stays on top, tray icon, start with the system
- Media keys, the system's media controls with seeking, song notifications, global shortcuts
- <kbd>Ctrl</kbd> <kbd>K</kbd> to find songs, pages and settings
- Dark, light or the same as the system, and a background that takes the colours of the cover
- Updates from inside the app, each one checked against a signature before it is installed

## Install

**Windows 10 and 11.** Run [TuneBolt-setup.exe](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest/download/TuneBolt-setup.exe). You choose whether it is installed only for you, which needs no administrator rights, or for all users of the computer, and whether it adds a desktop shortcut. If you would rather not install anything, [TuneBolt.exe](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest/download/TuneBolt.exe) is the whole app in one file.

Windows may say **"Windows protected your PC"**, because the files have no paid code signing certificate. Choose **More info**, then **Run anyway**.

**Linux (x86-64).** Download the `.deb` or the `.tar.gz` from the [latest release](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest). It is built on Ubuntu 22.04. Updates are announced in the app, but you install them yourself.

**macOS 11 and newer.** Open [TuneBolt.dmg](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest/download/TuneBolt.dmg) and drag TuneBolt onto Applications. The same file is for Apple and Intel Macs.

macOS blocks the first launch, because the app isn't registered with Apple, which costs a yearly fee. Try to open it once, then go to **System Settings › Privacy & Security** and choose **Open Anyway**. Updates are announced in the app, but you install them yourself. So far TuneBolt has been tried only on GitHub's test Macs (macOS 15 and 26), without an account. Please [report](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/issues) what doesn't work.

Coming from TuneBolt 0.1? The in-app update brings you here. Version 1.0 is a new program, so sign in once more and choose your settings again.

## Keyboard shortcuts

| Keys | Action |
| --- | --- |
| <kbd>Space</kbd> | Play or pause |
| <kbd>J</kbd> / <kbd>K</kbd> | Next or previous song |
| <kbd>←</kbd> / <kbd>→</kbd> | Skip 5 seconds |
| <kbd>/</kbd> | Search |
| <kbd>Ctrl</kbd> <kbd>K</kbd> | Find songs, pages and settings |
| <kbd>Ctrl</kbd> <kbd>F</kbd> | Filter the page |
| <kbd>B</kbd> | Loop a part of the song |

The rest are in Settings › Shortcuts. There you can also turn on the ones that work while TuneBolt is in the background.

## FAQ

<details>
<summary><b>Is this the official YouTube Music app?</b></summary>

No. TuneBolt is an independent open source project. It is not made, approved or supported by Google or YouTube.
</details>

<details>
<summary><b>Is my Google account safe?</b></summary>

You sign in on Google's own page, in Microsoft Edge WebView2 on Windows and in your own Chrome, Edge, Brave or Chromium on Linux and macOS. TuneBolt never sees your password. The session stays on your computer, encrypted with your Windows account on Windows.

TuneBolt uses the same undocumented service as the YouTube Music website. A change there can break something until it is fixed here, it may be seen as against YouTube's terms, and Google may restrict accounts used in unofficial apps. You can also listen without signing in.
</details>

<details>
<summary><b>What leaves my computer?</b></summary>

No ads, tracking or servers of ours. The app talks to:

- YouTube and Google for pages, sound and pictures
- [LRCLIB](https://lrclib.net) for timed lyrics: the title, artist and length of the song (you can turn this off)
- Google Translate, only when you ask for a translation of the lyrics
- GitHub to look for a new version (you can turn this off)
- the services you connect yourself, such as ListenBrainz
- the other people in a listening room, directly or through the public relays of [iroh](https://www.iroh.computer), so they may learn your IP address
</details>

<details>
<summary><b>Can it download songs?</b></summary>

No. There are no downloads and no offline playback, and protected (DRM) streams are never opened.
</details>

<details>
<summary><b>Do I need YouTube Premium?</b></summary>

No. Songs play in the quality that is available without an account, also when you are signed in.
</details>

## Contributing

Bug reports, ideas and pull requests are welcome. [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) explains how to build the app and where things are.

If TuneBolt is useful to you, a star helps other people find it.

## License

[GPL-3.0](LICENSE) © unalsoftware. The licenses of the libraries are in [THIRD_PARTY.txt](THIRD_PARTY.txt) and in Settings › About.

<sub>YouTube and YouTube Music are trademarks of Google LLC. TuneBolt is not affiliated with Google LLC.</sub>
