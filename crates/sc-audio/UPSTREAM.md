# Vendored crate

`sc-audio` comes from [zxcloli666/SoundCloud-Core](https://github.com/zxcloli666/SoundCloud-Core)
at commit `637d517a607e610081e26277d25ed09a95274349`, MIT licensed (see `LICENSE`).

Local change: Ogg Opus support is removed, so the build does not need libopus.
SoundCloud's API streams AAC and MP3 only.
