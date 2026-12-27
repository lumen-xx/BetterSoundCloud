//! Fetches a track into memory. It can be listened to while the rest is still coming.
//!
//! Nothing is written to disk, as SoundCloud's API terms require.

use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use reqwest::header::AUTHORIZATION;
use sc_audio::Stream;
use url::Url;

use super::{Client, Error, model::Streams};

const PARALLEL_SEGMENTS: usize = 6;
const ATTEMPTS: u32 = 5;
/// About 6 hours of 160 kbit/s audio.
const MAX_BYTES: usize = 450 * 1024 * 1024;

pub type Audio = Arc<[u8]>;

struct Manifest {
    init: Option<Url>,
    segments: Vec<Url>,
}

fn parse_manifest(text: &str, base: &Url) -> Result<Manifest, Error> {
    let mut init = None;
    let mut segments = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(attributes) = line.strip_prefix("#EXT-X-KEY:") {
            if !attributes.contains("METHOD=NONE") {
                return Err(Error::Protected);
            }
        } else if let Some(attributes) = line.strip_prefix("#EXT-X-MAP:") {
            init = attributes
                .split_once("URI=\"")
                .and_then(|(_, rest)| rest.split_once('"'))
                .and_then(|(uri, _)| base.join(uri).ok());
        } else if !line.is_empty() && !line.starts_with('#') {
            segments.push(base.join(line).map_err(|_| Error::BadStream)?);
        }
    }
    if segments.is_empty() {
        return Err(Error::BadStream);
    }
    Ok(Manifest { init, segments })
}

impl Client {
    /// Downloads a track into `stream`.
    pub async fn audio(&self, urn: &str, stream: &Stream) -> Result<Audio, Error> {
        let streams: Streams = self.get(&format!("/tracks/{urn}/streams"), &[]).await?;
        let mut last = Error::BadStream;
        for url in [streams.hls_aac_160_url, streams.hls_mp3_128_url]
            .into_iter()
            .flatten()
        {
            match self.hls(&url, stream).await {
                Ok(()) => return Ok(stream.finish()),
                Err(error) => {
                    tracing::warn!("stream format failed: {error}");
                    last = error;
                    if !stream.restart() {
                        return Err(last);
                    }
                }
            }
        }
        match streams.preview_mp3_128_url {
            Some(url) => {
                let audio = self
                    .chunk(Url::parse(&url).map_err(|_| Error::BadStream)?)
                    .await?;
                Ok(stream.finish_with(audio.into()))
            }
            None => Err(last),
        }
    }

    async fn hls(&self, url: &str, stream: &Stream) -> Result<(), Error> {
        let response = self
            .media(Url::parse(url).map_err(|_| Error::BadStream)?)
            .await?;
        // The API redirects to a CDN; segments are relative to where we ended up.
        let base = response.url().clone();
        let manifest = parse_manifest(&response.text().await?, &base)?;
        let init = match manifest.init {
            Some(init) => self.chunk(init).await?,
            None => Vec::new(),
        };
        if init.windows(4).any(|kind| kind == b"enca") {
            return Err(Error::Protected);
        }
        stream.push(&init);
        let mut size = init.len();
        let total = manifest.segments.len();
        let mut chunks = futures::stream::iter(manifest.segments)
            .map(|segment| self.chunk(segment))
            .buffered(PARALLEL_SEGMENTS);
        let mut done = 0;
        while let Some(chunk) = chunks.next().await {
            let chunk = chunk?;
            size += chunk.len();
            if size > MAX_BYTES {
                return Err(Error::TooLong);
            }
            stream.push(&chunk);
            done += 1;
            stream.set_progress(done as f32 / total as f32);
        }
        Ok(())
    }

    /// One piece of audio, retried with growing pauses so a network blip does not lose the track.
    async fn chunk(&self, url: Url) -> Result<Vec<u8>, Error> {
        let mut pause = Duration::from_millis(250);
        for attempt in 1.. {
            let result = async { Ok(self.media(url.clone()).await?.bytes().await?.to_vec()) }.await;
            match result {
                Err(error @ Error::Network(_)) if attempt < ATTEMPTS => {
                    tracing::debug!("audio chunk retry {attempt}: {error}");
                    tokio::time::sleep(pause).await;
                    pause *= 2;
                }
                result => return result,
            }
        }
        unreachable!()
    }

    /// Sends the token only to SoundCloud's API host, never to the CDN.
    async fn media(&self, url: Url) -> Result<reqwest::Response, Error> {
        let mut request = self.http().get(url.clone());
        if self.is_api(&url) {
            request = request.header(AUTHORIZATION, self.authorization().await?);
        }
        let response = request.send().await?;
        match response.status() {
            status if status.is_success() => Ok(response),
            status if status.is_server_error() => Err(Error::Network(format!("HTTP {status}"))),
            status => Err(Error::Status(status.as_u16())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Url {
        Url::parse("https://cdn.test/a/list.m3u8?sig=1").unwrap()
    }

    #[test]
    fn segments_and_init_resolve_against_the_manifest() {
        let text = "#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4?x=1\"\n#EXTINF:10,\n0.m4s\n#EXTINF:10,\nhttps://other.test/1.m4s\n#EXT-X-ENDLIST";
        let manifest = parse_manifest(text, &base()).unwrap();
        assert_eq!(
            manifest.init.unwrap().as_str(),
            "https://cdn.test/a/init.mp4?x=1"
        );
        assert_eq!(manifest.segments[0].as_str(), "https://cdn.test/a/0.m4s");
        assert_eq!(manifest.segments[1].as_str(), "https://other.test/1.m4s");
    }

    #[test]
    fn encrypted_streams_are_refused() {
        let text = "#EXTM3U\n#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://x\"\n0.m4s";
        assert!(matches!(
            parse_manifest(text, &base()),
            Err(Error::Protected)
        ));
        assert!(parse_manifest("#EXT-X-KEY:METHOD=NONE\n0.ts", &base()).is_ok());
    }

    #[test]
    fn an_empty_manifest_is_an_error() {
        assert!(matches!(
            parse_manifest("#EXTM3U", &base()),
            Err(Error::BadStream)
        ));
    }
}
