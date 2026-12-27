<img src="assets/icon.png" width="96" alt="">

# BetterSoundCloud

A minimal desktop player for SoundCloud, written entirely in Rust with [iced](https://iced.rs). No browser engine inside.

![Now playing, with synced lyrics](docs/images/now-playing.png)

> The pictures show the built-in demo: the artists, songs and covers are made up.

## What it does

- **Plays without stuttering.** A song starts within moments, while the rest of it is still loading into memory, and the next ones are fetched while it plays. Songs join without a gap, or with a crossfade. If your headphones disconnect, playback picks up where it was.
- **Library.** Liked songs, playlists, downloads and recently played, behind a glass sidebar you can collapse.
- **Discover.** New music from people you follow, songs like the ones you liked, and genres.
- **Search** for songs, or paste a soundcloud.com link.
- **Now playing.** Twelve backgrounds move with the music in the colours of the cover: Lava, Halo, Aurora, Ripple, Bloom, Skyline, Bubbles, Spiral, Prism, Silk, Contour and Halftone. Pick one, or get the next with every song. Click the cover to go back.
- **The song is the seek bar.** Its waveform shows the loud and quiet parts; hover for the time, click or drag to jump.
- **Lyrics** that follow the song. Click a line to jump to it.
- **Profile.** Change your name and picture in the app (when signed in without an API key of your own).
- **Backgrounds** for the whole app: Glow, Paper, Silk, Contour, Waves, Dots or Plain, in your accent colour or the colours of the song. Icons and buttons can follow the song, too.
- **Shuffle covers all your likes**, not just the ones already on screen, and long lists load as you scroll.
- **Queue** beside every page: drag songs in, drag them into another order, or take them out. The next songs load ahead of time.
- **A page for every song**: its numbers, the artist's text, similar songs and the comments. Click a cover to play, or the title to open the page.
- **Shuffle** any section on Discover.
- **Search inside** your likes, playlists, library, recently played and downloads, even with typing mistakes.
- **Search** for songs, playlists and albums.
- **Sync you can check**: Settings shows whether your likes and playlist changes have reached SoundCloud or still wait on the sync server, which can take hours.
- Right-click any song, or use its three dots, to play it next, like it or add it to a playlist.
- On macOS, closing the window keeps the music playing. Click the Dock icon to get it back, or press ⌘Q to quit.
- Playlist editing, queue, shuffle, repeat, equalizer presets, media keys, and updates from GitHub.

| | |
|---|---|
| ![Bloom background](docs/images/bloom.png) | ![Skyline background](docs/images/skyline.png) |
| ![Spiral background](docs/images/spiral.png) | ![Contour background](docs/images/contour.png) |
| ![Discover](docs/images/discover.png) | ![Liked songs](docs/images/likes.png) |
| ![Library](docs/images/library.png) | ![Playlist](docs/images/playlist.png) |
| ![Search](docs/images/search.png) | ![Queue](docs/images/queue.png) |
| ![The queue beside your likes](docs/images/queue-side.png) | ![Backgrounds to choose from](docs/images/settings.png) |
| ![Paper background with an orange accent](docs/images/page-paper.png) | ![Albums in the search](docs/images/albums.png) |
| ![A song with its comments](docs/images/song.png) | |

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

There are two ways.

**Sign in with SoundCloud.** Needs nothing but your account. You enter your password on soundcloud.com, in your own browser. The connection then runs through the servers of [SoundCloud Desktop](https://github.com/zxcloli666/SoundCloud-Desktop), an independent open source project. Know what that means: those servers hold the access to your account while you are connected, and they see what you search, like and play. They are not run by this project or by SoundCloud, and can change or stop at any time. **Disconnect** in Settings ends the session.

**Your own API key.** The app then talks to [SoundCloud's official API](https://developers.soundcloud.com) directly. SoundCloud currently gives keys to **Artist Pro** members only.

1. Open [your SoundCloud apps](https://soundcloud.com/you/apps) and create one.
2. Set its redirect URI to `http://localhost:8976/callback`.
3. In the app choose **Use my own API key instead**, paste the client ID and client secret, and connect.

Either way, the sign-in is stored in your system's keychain. Without an account you can play your own audio files, or look around with `--demo`.

## What it can't do

These are limits of SoundCloud's API and its [terms](https://developers.soundcloud.com/docs/api/terms-of-use):

- **Saving songs from SoundCloud.** Apps may not store them. Downloads is for audio files you own; when an artist offers a download, the song's menu opens it on SoundCloud.
- **Editing your profile with your own API key.** The official API has no way to do it, so **Edit profile** opens SoundCloud.
- **Playing every song.** Some are only available on SoundCloud itself, and some only as a preview. They are marked.

## Privacy

There is no tracking. The app talks to SoundCloud (through SoundCloud Desktop's servers, unless you use your own API key), to [LRCLIB](https://lrclib.net) for lyrics (it receives the song's title and artist; you can turn this off), and to GitHub for updates (this too).

## Shortcuts

| Key | Action |
|---|---|
| Space | Play or pause |
| ← → | Jump 5 seconds |
| ⌘/Ctrl + ← → | Previous or next song |
| ⌘/Ctrl + K | Search |
| ⌘/Ctrl + F | Search in the open list |
| ⌘/Ctrl + L | Now playing |
| B | Next background, while now playing is open |
| Esc | Close now playing |
| ⌘/Ctrl + , | Settings |
| M | Mute |
| ⌘W | Hide the window (macOS) |

## Build it

You need [Rust](https://rustup.rs) 1.92 or newer. On Linux, also `libasound2-dev`, `libdbus-1-dev` and `pkg-config`.

```sh
cargo run --release              # the app
cargo run --release -- --demo    # with made-up music, no account needed
cargo test --workspace
```

To take the pictures above again: `cargo run --release -- --shots <folder>`

To publish a version, raise `version` in `Cargo.toml`, commit, and push a matching tag such as `v0.2.0`. GitHub Actions builds every system and the app offers the update.

## Credits

- The sign-in service, the audio engine in [`crates/sc-audio`](crates/sc-audio) and the lyrics timing approach come from [SoundCloud Desktop](https://github.com/zxcloli666/SoundCloud-Desktop) and its [core crates](https://github.com/zxcloli666/SoundCloud-Core) by zxcloli666, under the MIT license.
- Icons by [Lucide](https://lucide.dev). Lyrics by [LRCLIB](https://lrclib.net).

## License

[MIT](LICENSE). Not affiliated with or endorsed by SoundCloud. SoundCloud is a trademark of its owner; music and artwork belong to their creators.
