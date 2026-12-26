# Development

TuneBolt is a [Tauri 2](https://tauri.app) app: a Rust core and a Svelte 5 interface. Code comments and commit messages are in Turkish. Issues and pull requests are welcome in English or Turkish.

## Build

You need Rust 1.92 or newer (MSVC), Visual Studio Build Tools (C++), Node.js and WebView2, which Windows 11 already has.

```powershell
npm install
npm run tauri dev     # run
npm run tauri build   # installer in src-tauri\target\release\bundle\nsis
```

Before a pull request, run `npm run check`, and in `src-tauri` run `cargo test` and `cargo clippy --all-targets -- -D warnings`.

## Where things are

| Folder | Contents |
| --- | --- |
| `src` | Interface (Svelte) |
| `src/locales` | Translations; the key is the English text |
| `src-tauri/bridge/bridge.js` | Bridge that runs in the official player page |
| `src-tauri/src/engine` | Player engine, sign-in, hidden self-tests |
| `src-tauri/src/ytm` | Content requests and parsing |
| `src-tauri/src/desktop` | Windows features and updates |
| `src-tauri/src/storage` | SQLite: settings, cache, search history |

The window holds two web views: the interface and the official music.youtube.com player. The interface sends commands to Rust, Rust passes them to the bridge, and the bridge reports the player's state back. The official player waits off screen and moves into the interface when there is a video, an ad or a sign-in page to show.

Ground rules: ads are not blocked or skipped, DRM is not touched, the app does not pretend to be another browser, and it never sees the password.

## Data and logs

Settings, the search history and recently opened pages are in `%LOCALAPPDATA%\io.github.suleymanfatihunal.tunebolt`, logs in its `logs` folder. `YTM_LOG` sets the log level.

A debug build can run without showing its window by setting `YTM_TEST_HIDDEN`. The other `YTM_TEST_*` variables are listed at the top of `src-tauri/src/engine/check.rs`. Build tests with a different identifier, so that they don't touch your own data.

When dependencies change, run `npm run licenses` to refresh `src-tauri/licenses.txt`, which is installed with the app.

## Releasing

"Check for updates" in Settings looks at the latest GitHub release of this repository, downloads the installer, verifies its signature and runs it.

Once:

1. Create a signing key with `npx tauri signer generate`. Keep the `.key` file secret and back it up. If it is lost, installed apps can't accept new versions.
2. Put the contents of the `.key.pub` file in `pubkey` in `src-tauri/tauri.conf.json`.
3. Save the contents of the `.key` file on GitHub, under Settings > Secrets and variables > Actions, as `TAURI_SIGNING_PRIVATE_KEY`. If the key has a password, save it as `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.

For each version:

1. Raise the version in `src-tauri/Cargo.toml` (the only place) and write its notes in `CHANGELOG.md`.
2. Push to `main`. GitHub Actions builds and signs the installer and opens a draft release. The signing key is used in a job of its own, not while the dependencies are being compiled.
3. Check the draft on the Releases page and press "Publish release". Users see the update only after that. If something changes before that, run the "Sürüm" workflow by hand to rebuild the draft.
