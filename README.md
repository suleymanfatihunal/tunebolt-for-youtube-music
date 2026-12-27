<div align="center">

<img src="docs/images/hero.webp" alt="TuneBolt, an unofficial YouTube Music desktop app for Windows, with its home page and miniplayer" width="100%">

# TuneBolt for YouTube Music

**A fast, unofficial YouTube Music desktop app for Windows, built with Rust and Tauri.**

[![Latest release](https://img.shields.io/github/v/release/suleymanfatihunal/tunebolt-for-youtube-music?style=flat-square&color=d90429&label=release)](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/suleymanfatihunal/tunebolt-for-youtube-music/total?style=flat-square&color=d90429)](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases)
[![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%7C%2011-1f1f23?style=flat-square)](#download)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-1f1f23?style=flat-square)](LICENSE)

### [⬇ Download for Windows](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest)

English | [Türkçe](README.tr.md)

</div>

TuneBolt gives YouTube Music its own window. It keeps the look you know, plays through the official YouTube Music player, and adds what a browser tab can't: a tray icon, a miniplayer, global shortcuts, song notifications and in-app updates.

- **Small.** The installer is about 5 MB, because it uses the WebView2 engine that ships with Windows instead of bundling a browser.
- **Quick.** It opens in about two seconds on a 2020 laptop (Core i5-10300H), and pages you have already visited appear right away.
- **Private.** You sign in on Google's own page. TuneBolt adds no ads, tracking or servers of its own. For lyrics that follow the song, it looks up the song's title, artist and length on [LRCLIB](https://lrclib.net); you can turn that off in Settings.

## Screenshots

| Player and queue | Playlist, light theme |
| --- | --- |
| <img src="docs/images/player.webp" alt="YouTube Music player page with the queue on the right, dark theme"> | <img src="docs/images/playlist-light.webp" alt="YouTube Music playlist page in the light theme"> |

| Home page with Speed dial | Miniplayer |
| --- | --- |
| <img src="docs/images/home.webp" alt="YouTube Music home page with Speed dial and Listen again"> | <img src="docs/images/mini.webp" alt="Always on top YouTube Music miniplayer" width="300"> |

<sub>The songs, artists and covers in the screenshots are made up.</sub>

## Features

**Music**
- Home, Explore, Library, search, albums, artists, playlists and podcasts
- Queue, shuffle, repeat, lyrics that follow the song, related songs, and switching between song and video
- Like songs; create, edit, reorder and sort playlists

**Windows**
- System tray, always-on-top miniplayer and start with Windows
- Media keys and the Windows media controls, including seeking
- Global shortcuts and song notifications
- Dark, light or the same theme as Windows, plus four designs with their own layout and motion: Glass, Vinyl, Magazine and Stereo
- Updates from inside the app, each one checked against a signature before it is installed

## Download

1. Open the [latest release](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/releases/latest) and download the file that ends with `setup.exe`.
2. Run it. It needs no administrator rights.
3. Sign in with your Google account, or listen without one.

Windows may show **"Windows protected your PC"**, because the installer has no paid code signing certificate yet. Choose **More info**, then **Run anyway**. You can also [build it yourself](docs/DEVELOPMENT.md).

You need Windows 10 or 11 and an internet connection. TuneBolt has been tested on Windows 11 so far; if you use Windows 10, tell us how it goes. The app opens in Turkish on a Turkish Windows and in English everywhere else.

## Keyboard shortcuts

| Keys | Action | Works |
| --- | --- | --- |
| <kbd>Space</kbd> | Play or pause | In the app |
| <kbd>/</kbd> | Search | In the app |
| <kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>↓</kbd> | Play or pause | Everywhere |
| <kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>→</kbd> or <kbd>←</kbd> | Next or previous song | Everywhere |
| <kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>Home</kbd> | Show the window | Everywhere |

The shortcuts that work everywhere are off at first. Turn them on in Settings.

## FAQ

<details>
<summary><b>Is this the official YouTube Music app for Windows?</b></summary>

No. TuneBolt is an independent open source project. It is not made, approved or supported by Google or YouTube.
</details>

<details>
<summary><b>Do I need YouTube Premium?</b></summary>

No. What you can play depends on your account, as it does on the website. So far TuneBolt has been tested mostly with a Premium account, so reports from free accounts are especially helpful.
</details>

<details>
<summary><b>Does it block ads or download songs?</b></summary>

No. Ads play as they do on the website, and there are no downloads or offline playback. DRM is left alone.
</details>

<details>
<summary><b>Is my Google account safe?</b></summary>

You sign in on Google's own page, so the app never sees your password. Your session stays in the WebView2 profile on your computer. The app talks to YouTube and Google, to LRCLIB for lyrics that follow the song (you can turn this off), and to GitHub when you check for updates.
</details>

<details>
<summary><b>How does it work?</b></summary>

The window holds two web views: TuneBolt's own interface and the official music.youtube.com player. The official player always plays the music. It appears when there is a video, an ad or Google's sign-in page to show, and stays out of sight the rest of the time.
</details>

<details>
<summary><b>What are the limits?</b></summary>

- YouTube Music has no public API. TuneBolt uses the website's own data requests, so a change on the site can break a page until it is fixed here, and this use may be seen as against YouTube's terms.
- You can't switch between accounts without signing out.
- It is an early version. If something goes wrong, please [open an issue](https://github.com/suleymanfatihunal/tunebolt-for-youtube-music/issues/new/choose).
</details>

<details>
<summary><b>Is there a macOS or Linux version?</b></summary>

Not yet. TuneBolt is made and tested for Windows.
</details>

## Contributing

Bug reports, ideas and pull requests are welcome. [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) explains how to build the app and where things are.

If TuneBolt is useful to you, a star helps other people find it.

## License

[GPL-3.0](LICENSE) © unalsoftware

<sub>YouTube and YouTube Music are trademarks of Google LLC. TuneBolt is not affiliated with Google LLC.</sub>
