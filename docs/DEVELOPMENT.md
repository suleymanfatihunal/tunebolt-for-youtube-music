# Building TuneBolt

Install [Rust](https://rustup.rs) 1.92 or newer, then:

```
cargo run              # debug build
cargo build --release  # target/release/tunebolt
cargo test
```

**Linux** also needs the development files of ALSA, OpenSSL, Fontconfig and xkbcommon: `libasound2-dev libssl-dev libfontconfig-dev libxkbcommon-dev`.

**The released Windows files** are built on Linux:

```
sudo apt install g++-mingw-w64-x86-64 nsis
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
makensis -DVERSION=1.0.0 -DPROGRAM="$PWD/target/x86_64-pc-windows-gnu/release/tunebolt.exe" \
         -DOUT="$PWD/TuneBolt-setup.exe" packaging/windows.nsi
```

A normal build with Visual Studio's tools works too.

`packaging/linux.sh` makes the `.deb` and the `.tar.gz`.

**The Mac file** is made on a Mac. Two builds, for Apple and Intel processors, become one app:

```
rustup target add aarch64-apple-darwin x86_64-apple-darwin
MACOSX_DEPLOYMENT_TARGET=11.0 cargo build --release --target aarch64-apple-darwin --target x86_64-apple-darwin
packaging/macos.sh out target/{aarch64,x86_64}-apple-darwin/release/tunebolt   # out/TuneBolt.dmg
```

`packaging/try-mac.sh TuneBolt.dmg pictures` installs it and goes through opening, closing, the Dock and quitting. The "Mac" workflow does all of this on GitHub's Macs, and the "Release" workflow adds the result to the release. If no Mac was free at that time, run "Release" again by hand; it only adds the missing file.

Discord and Last.fm need keys of your own at build time. Without them the two services stay hidden: `TUNEBOLT_DISCORD_APP`, `TUNEBOLT_LASTFM_KEY`, `TUNEBOLT_LASTFM_SECRET`.

## Where things are

| Place | What it does |
| --- | --- |
| `ui/` | The interface, in [Slint](https://slint.dev) |
| `src/app/` | Joins the interface to everything else; one file per area |
| `src/audio/` | Decoding, equalizer, speed and pitch, output, on its own thread |
| `src/youtube/` | Client for the YouTube Music service: pages, playlists, streams |
| `src/system/` | Media controls, notifications, sign-in window, start with the system |
| `src/system/site*` | YouTube's own page for age-restricted songs and songs YouTube won't give otherwise, in a separate process; `src/app/speaker.rs` chooses between it and `src/audio/` |
| `src/room.rs` | Listening together |
| `src/services/` | ListenBrainz, Last.fm, Discord |
| `src/update.rs` | Finding, checking and installing a new version |
| `lang/` | Translations; the key is the English text |
| `packaging/` | Setup files and the release scripts |

Comments and log messages are in Turkish.

A few things to keep in mind:

- The window is drawn by the processor by default, so memory stays low. Every frame walks the visible interface. Avoid `animation-tick()` and properties that change many times a second; see how `Now.word` and `Now.sung` are kept apart from `Now.position`.
- The audio callback never waits for a lock and never allocates.
- A new text goes into every file in `lang/`; a test finds the missing ones.
- When a dependency changes, `python3 tools/notices.py` renews `THIRD_PARTY.txt`.

## Trying it without your own data

`TUNEBOLT_DATA=<folder>` keeps settings, queue and session in another folder. Debug builds can also be pointed at local servers with `TUNEBOLT_API`, `TUNEBOLT_LYRICS`, `TUNEBOLT_UPDATES` and similar variables (`net::service`).

`packaging/site-trial/try.py <debug tunebolt.exe>` tries the page for age-restricted songs on Windows, with the installed WebView2 and an imitation of the site (`page.py`).

On Windows, `tools/sessiz-deneme.ps1` runs the app for about a minute off the screen, without sound, and leaves a log and pictures in a folder.

## Releasing

1. Raise the version in `Cargo.toml` and add its section to `CHANGELOG.md`.
2. Merge to `main`. The Release workflow builds, tries the setup file on Windows, signs and publishes. Running apps see the new version within hours.

The private signing key lives only in the repository's secrets (`TAURI_SIGNING_PRIVATE_KEY`, in the format of the Tauri signer, because the 0.1 versions check updates with it). Its public half is in `src/update.rs`.
