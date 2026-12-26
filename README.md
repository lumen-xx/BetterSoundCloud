# BetterSoundCloud

A minimal desktop player for SoundCloud, written entirely in Rust with [iced](https://iced.rs). No browser engine inside.

![Now playing, with synced lyrics](docs/images/now-playing.png)

> The pictures show the built-in demo: the artists, songs and covers are made up.

## What it does

- **Plays without stuttering.** Each song is loaded into memory before it starts, and the next one is fetched while the current one plays. Songs join without a gap, or with a crossfade. If your headphones disconnect, playback picks up where it was.
- **Library.** Liked songs, playlists, downloads and recently played, in one place.
- **Discover.** New music from people you follow, songs like the ones you liked, and genres.
- **Search** for songs, or paste a soundcloud.com link.
- **Now playing.** Colours from the cover drift behind it, the cover moves with the bass, and a live spectrum runs below.
- **Lyrics** that follow the song. Click a line to jump to it.
- **Profile**, with a shortcut to edit it on SoundCloud.
- Playlist editing, queue, shuffle, repeat, equalizer presets, media keys, and updates from GitHub.

| | |
|---|---|
| ![Discover](docs/images/discover.png) | ![Liked songs](docs/images/library.png) |
| ![Playlist](docs/images/playlist.png) | ![Search](docs/images/search.png) |
| ![Downloads](docs/images/downloads.png) | ![Queue](docs/images/queue.png) |
| ![Profile](docs/images/profile.png) | ![Settings](docs/images/settings.png) |

## Install

Download the file for your computer from the [latest release](https://github.com/lumen-xx/BetterSoundCloud/releases/latest):

| System | File |
|---|---|
| macOS, Apple silicon | `BetterSoundCloud-macos-arm64.zip` |
| macOS, Intel | `BetterSoundCloud-macos-x64.zip` |
| Windows | `BetterSoundCloud-windows-x64.exe` |
| Linux | `BetterSoundCloud-linux-x64` (run `chmod +x` on it first) |

The builds are not signed with a paid developer certificate. On macOS, move the app to Applications, open it once, then allow it under **System Settings → Privacy & Security → Open Anyway**. On Windows, choose **More info → Run anyway**.

After that the app updates itself: **Settings → Updates**.

## Connect SoundCloud

The app uses [SoundCloud's official API](https://developers.soundcloud.com), which needs an API key of your own. SoundCloud currently gives these to **Artist Pro** members only.

1. Open [your SoundCloud apps](https://soundcloud.com/you/apps) and create one.
2. Set its redirect URI to `http://localhost:8976/callback`.
3. Paste the client ID and client secret into the app and choose **Connect with SoundCloud**. You sign in in your own browser.

The key and the sign-in are stored in your system's keychain and are only sent to SoundCloud.

Without a key you can still play your own audio files, or look around with `--demo`.

## What it can't do

These are limits of SoundCloud's API and its [terms](https://developers.soundcloud.com/docs/api/terms-of-use):

- **Saving songs from SoundCloud.** Apps may not store them. Downloads is for audio files you own; when an artist offers a download, the song's menu opens it on SoundCloud.
- **Editing your profile inside the app.** The API has no way to do it, so **Edit profile** opens SoundCloud.
- **Playing every song.** Some are only available on SoundCloud itself, and some only as a preview. They are marked.

## Privacy

There is no tracking and no server in between. The app talks to SoundCloud, to [LRCLIB](https://lrclib.net) for lyrics (it receives the song's title and artist; you can turn this off), and to GitHub for updates (this too).

## Shortcuts

| Key | Action |
|---|---|
| Space | Play or pause |
| ← → | Jump 5 seconds |
| ⌘/Ctrl + ← → | Previous or next song |
| ⌘/Ctrl + K | Search |
| ⌘/Ctrl + L | Now playing |
| ⌘/Ctrl + , | Settings |

## Build it

You need [Rust](https://rustup.rs) 1.92 or newer. On Linux, also `libasound2-dev`, `libdbus-1-dev` and `pkg-config`.

```sh
cargo run --release              # the app
cargo run --release -- --demo    # with made-up music, no account needed
cargo test --workspace
```

To redo the pictures above: `cargo run --release -- --shots docs/images`

To publish a version, raise `version` in `Cargo.toml`, commit, and push a matching tag such as `v0.2.0`. GitHub Actions builds every system and the app offers the update.

## Credits

- The audio engine in [`crates/sc-audio`](crates/sc-audio) and the lyrics timing approach come from [SoundCloud Desktop](https://github.com/zxcloli666/SoundCloud-Desktop) and its [core crates](https://github.com/zxcloli666/SoundCloud-Core) by zxcloli666, under the MIT license.
- Icons by [Lucide](https://lucide.dev). Lyrics by [LRCLIB](https://lrclib.net).

## License

[MIT](LICENSE). Not affiliated with or endorsed by SoundCloud. SoundCloud is a trademark of its owner; music and artwork belong to their creators.
