# Changelog

The notes of each version appear in the GitHub release.

## 1.0.4

- Sing mode, the equalizer, the speed and the other sound settings change while the song keeps playing. Before, every change closed the sound device and downloaded the song again
- Moving within the part of a song that has already arrived doesn't download it again
- TuneBolt now renews your sign-in by itself, as YouTube's own page does, and no longer loses the renewed one. This should end being signed out after not using it for a while
- If YouTube doesn't recognise your sign-in, TuneBolt keeps it and tries again later instead of deleting it right away
- Windows setup asks whether to install only for you or for all users of the computer, and whether to add a desktop shortcut. When it is installed for all users, Windows asks for administrator permission before an update

## 1.0.3

- Songs no longer freeze partway. YouTube sometimes stops sending a song before it ends; TuneBolt kept asking for it until YouTube refused every song for a while. It now carries on from another address without a break
- When you are signed in on Windows, YouTube's own player takes over the songs YouTube doesn't give any other way, from the second they stopped at
- If a song really can't go on, it plays what has already arrived, stays at that second and tells you why instead of skipping through the queue
- A connection that goes quiet is replaced after six seconds, before the sound runs out

## 1.0.2

- Age-restricted songs play when you are signed in on Windows. YouTube's own player plays them out of sight, so YouTube decides by your account. If it asks you to confirm first, its page opens and you answer there. The equalizer and the video don't work with these songs, and accounts without Premium may hear ads
- TuneBolt.dmg for Macs with Apple or Intel processors, macOS 11 or newer. macOS blocks the first launch: try to open it once, then choose Open Anyway in System Settings › Privacy & Security

## 1.0.1

- The search box now suggests songs, artists and albums with their covers while you type. Click a song to play it right away
- The search box, Home and the other pages stay in reach while the player page is open
- YouTube sometimes asks for a check before it opens a song. TuneBolt now tries again by itself instead of telling you to sign in
- A single odd answer from YouTube no longer signs you out
- Songs YouTube limits by age still can't be played, and TuneBolt now says so
- Sound has priority over drawing on Windows, so changing the theme shouldn't make a song stutter on slower computers
- Covers stay on screen while the theme changes
- Keyboard shortcuts work again right after a search

## 1.0.0

TuneBolt is a new program. It is written from scratch in Rust and no longer runs the YouTube Music website in the background: it draws the pages and plays the sound itself, so it needs far less memory.

- Home, Explore, Library, search, artists, albums and playlists; sign in to see and edit your own
- Lyrics that follow the song, with translation and reading in Latin letters
- Ten-band equalizer, even loudness, speed and pitch, Sing mode, looping a part of a song, sleep timer
- Seven layouts, your own themes, and a background that takes the colours of the cover
- Switching between a song and its video, and a miniplayer that stays on top
- Spotify playlist import, ListenBrainz, and listening together with others
- Media keys, the system's media controls, global shortcuts, tray icon, Ctrl+K palette
- 23 languages
- Updates from inside the app, checked against a signature

**Coming from 0.1?** Sign in once more and choose your settings again. The old version's data stays in `%LOCALAPPDATA%\io.github.suleymanfatihunal.tunebolt`; you can delete that folder.

**Windows says "Windows protected your PC"?** The files have no paid code signing certificate. Choose **More info**, then **Run anyway**.

TuneBolt is not affiliated with YouTube or Google.

## 0.1.2

- After you quit the app, it opens on Home, which appears right away, instead of the page you left
- Long playlists use less processor time while a song plays, and memory no longer grows as you browse
- Fixed: the progress bar and synced lyrics could be off after one song flowed into the next
- Security: stricter limits on which pages the app can open, and updates must carry their version number inside the signature
- Signing out also clears the search history on this computer
- Texts that stayed in Turkish in the English version are translated

## 0.1.1

First public version of TuneBolt, an unofficial YouTube Music desktop app for Windows.

- Home, Explore, Library, search, albums, artists, playlists and podcasts
- Lyrics that follow the song: click a line to jump to it. Timings come from lrclib.net and can be turned off in Settings
- Queue, related songs, and switching between song and video
- Miniplayer, system tray, media keys, global shortcuts and song notifications
- Uses less memory while music plays in the background
- Dark and light themes, English and Turkish
- Updates from inside the app
