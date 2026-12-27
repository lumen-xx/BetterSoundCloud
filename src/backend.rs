//! Where music comes from: the user's SoundCloud account, or the demo.

use crate::api::model::{Comment, Details, Page, Playlist, Track, User, Waiting};
use crate::api::relay::Relay;
use crate::api::{Audio, Client, Error};
use crate::demo;
use sc_audio::Stream;

#[derive(Debug, Clone)]
pub enum Backend {
    /// With the user's own API key.
    SoundCloud(Client),
    /// Through the servers of SoundCloud Desktop.
    Relay(Relay),
    Demo,
    /// Local files only.
    None,
}

fn single<T>(collection: Vec<T>) -> Page<T> {
    Page {
        collection,
        next_href: None,
        refreshing: false,
    }
}

const DEMO: &str = "The demo can't change anything on SoundCloud";

impl Backend {
    fn client(&self) -> Result<&Client, Error> {
        match self {
            Self::SoundCloud(client) => Ok(client),
            Self::Demo => Err(Error::Other(DEMO.into())),
            Self::Relay(_) | Self::None => Err(Error::SignedOut),
        }
    }

    pub async fn me(self) -> Result<User, Error> {
        match self {
            Self::Demo => Ok(demo::user()),
            Self::Relay(relay) => relay.me().await,
            live => live.client()?.me().await,
        }
    }

    pub async fn likes(self) -> Result<Page<Track>, Error> {
        match self {
            Self::Demo => Ok(single(demo::likes())),
            Self::Relay(relay) => relay.likes().await,
            live => live.client()?.likes().await,
        }
    }

    pub async fn more(self, next: String) -> Result<Page<Track>, Error> {
        match self {
            Self::Relay(relay) => relay.more(&next).await,
            live => live.client()?.more(&next).await,
        }
    }

    pub async fn playlists(self) -> Result<Vec<Playlist>, Error> {
        match self {
            Self::Demo => Ok(demo::playlists()),
            Self::Relay(relay) => relay.playlists().await,
            live => live.client()?.playlists().await,
        }
    }

    pub async fn playlist_tracks(self, urn: String) -> Result<Vec<Track>, Error> {
        match self {
            Self::Demo => Ok(demo::playlist_tracks(&urn)),
            Self::Relay(relay) => relay.playlist_tracks(&urn).await,
            live => live.client()?.playlist_tracks(&urn).await,
        }
    }

    pub async fn recent(self) -> Result<Vec<Track>, Error> {
        match self {
            Self::Demo => Ok(demo::recent()),
            // The server only knows what was played through it, so the app keeps its own list.
            Self::Relay(_) => Ok(crate::store::history()),
            live => live.client()?.recent().await,
        }
    }

    pub async fn feed(self) -> Result<Vec<Track>, Error> {
        match self {
            Self::Demo => Ok(demo::feed()),
            Self::Relay(relay) => relay.feed().await,
            live => live.client()?.feed().await,
        }
    }

    pub async fn related(self, urn: String) -> Result<Vec<Track>, Error> {
        match self {
            Self::Demo => Ok(demo::related()),
            Self::Relay(relay) => relay.related(&urn).await,
            live => live.client()?.related(&urn).await,
        }
    }

    pub async fn song(self, urn: String) -> Result<(Track, Details), Error> {
        match self {
            Self::Demo => demo::song(&urn).ok_or(Error::Status(404)),
            Self::Relay(relay) => relay.song(&urn).await,
            live => live.client()?.song(&urn).await,
        }
    }

    pub async fn comments(self, urn: String) -> Result<Page<Comment>, Error> {
        match self {
            Self::Demo => Ok(single(demo::comments())),
            Self::Relay(relay) => relay.comments(&urn).await,
            live => live.client()?.comments(&urn).await,
        }
    }

    pub async fn more_comments(self, next: String) -> Result<Page<Comment>, Error> {
        match self {
            Self::Demo => Ok(single(Vec::new())),
            Self::Relay(relay) => relay.more(&next).await,
            live => live.client()?.more(&next).await,
        }
    }

    pub async fn genre(self, name: String) -> Result<Vec<Track>, Error> {
        match self {
            Self::Demo => Ok(demo::genre(&name)),
            Self::Relay(relay) => relay.genre(&name).await,
            live => live.client()?.genre(&name).await,
        }
    }

    pub async fn my_tracks(self) -> Result<Vec<Track>, Error> {
        match self {
            Self::Demo => Ok(demo::my_tracks()),
            Self::Relay(relay) => relay.my_tracks().await,
            live => live.client()?.my_tracks().await,
        }
    }

    /// Searches, or opens a track directly when given its soundcloud.com link.
    pub async fn search(self, query: String) -> Result<Page<Track>, Error> {
        let is_link = [
            "https://soundcloud.com/",
            "https://on.soundcloud.com/",
            "https://m.soundcloud.com/",
        ]
        .iter()
        .any(|host| query.starts_with(host));
        match self {
            Self::Demo => Ok(single(demo::search(&query))),
            Self::Relay(relay) if is_link => Ok(single(vec![relay.resolve(&query).await?])),
            live if is_link => Ok(single(vec![live.client()?.resolve(&query).await?])),
            Self::Relay(relay) => relay.search(&query).await,
            live => live.client()?.search(&query).await,
        }
    }

    pub async fn search_playlists(self, query: String) -> Result<Vec<Playlist>, Error> {
        match self {
            Self::Demo => Ok(demo::albums()),
            Self::Relay(relay) => relay.search_playlists(&query).await,
            live => live.client()?.search_playlists(&query).await,
        }
    }

    /// Changes that haven't reached SoundCloud yet. Without a server in between, there are none.
    pub async fn sync(self) -> Result<Waiting, Error> {
        match self {
            Self::Relay(relay) => relay.sync().await,
            _ => Ok(Waiting::default()),
        }
    }

    /// Asks for the waiting changes to be sent now, and watches for a while whether they are.
    pub async fn sync_now(self) -> Result<Waiting, Error> {
        let pause = |seconds| tokio::time::sleep(std::time::Duration::from_secs(seconds));
        let mut sync = self.clone().sync().await?;
        if sync.waiting() == 0 {
            // Long enough to be seen.
            pause(1).await;
            return Ok(sync);
        }
        if let Self::Relay(relay) = &self {
            relay.sync_again().await?;
        }
        for _ in 0..3 {
            pause(2).await;
            sync = self.clone().sync().await?;
            if sync.waiting() == 0 {
                break;
            }
        }
        Ok(sync)
    }

    pub async fn set_liked(self, urn: String, liked: bool) -> Result<(), Error> {
        match self {
            Self::Demo => Ok(()),
            Self::Relay(relay) => relay.set_liked(&urn, liked).await,
            live => live.client()?.set_liked(&urn, liked).await,
        }
    }

    pub async fn create_playlist(self, title: String) -> Result<Playlist, Error> {
        match self {
            Self::Relay(relay) => relay.create_playlist(&title).await,
            live => live.client()?.create_playlist(&title).await,
        }
    }

    pub async fn rename_playlist(self, urn: String, title: String) -> Result<(), Error> {
        match self {
            Self::Relay(relay) => relay.rename_playlist(&urn, &title).await,
            live => live.client()?.rename_playlist(&urn, &title).await,
        }
    }

    pub async fn edit_playlist(
        self,
        playlist: Playlist,
        track: String,
        add: bool,
    ) -> Result<(), Error> {
        match self {
            Self::Relay(relay) => relay.edit_playlist(&playlist.urn, &track, add).await,
            live => live.client()?.edit_playlist(&playlist, &track, add).await,
        }
    }

    /// Only possible through SoundCloud Desktop's servers; the official API has no such call.
    pub async fn edit_profile(self, name: String, handle: String) -> Result<(), Error> {
        match self {
            Self::Demo => Ok(()),
            Self::Relay(relay) => relay.edit_profile(&name, &handle).await,
            _ => Err(Error::SignedOut),
        }
    }

    pub async fn set_picture(self, picture: Vec<u8>) -> Result<(), Error> {
        match self {
            Self::Demo => Ok(()),
            Self::Relay(relay) => relay.set_picture(&picture).await,
            _ => Err(Error::SignedOut),
        }
    }

    /// Which of these songs to begin with: one that can start at once, if that is quickly known.
    pub async fn quickest(self, urns: Vec<String>) -> usize {
        const PATIENCE: std::time::Duration = std::time::Duration::from_millis(800);
        let Self::Relay(relay) = self else {
            return 0;
        };
        let ready = tokio::time::timeout(PATIENCE, relay.first_ready(&urns)).await;
        ready.ok().flatten().unwrap_or(0)
    }

    /// Downloads a song into `stream`, until nobody wants it any more.
    pub async fn audio(self, track: Track, stream: Stream) -> Result<Audio, Error> {
        let result = tokio::select! {
            result = self.download(track, &stream) => result,
            () = stream.cancelled() => Err(Error::Other("The song was skipped".into())),
        };
        if result.is_err() {
            stream.fail();
        }
        result
    }

    async fn download(self, track: Track, stream: &Stream) -> Result<Audio, Error> {
        if let Some(path) = track.local {
            let bytes = tokio::fs::read(path).await;
            return bytes
                .map(|bytes| stream.finish_with(bytes.into()))
                .map_err(|_| Error::Other("This file can't be read any more".into()));
        }
        match self {
            Self::Demo => tokio::task::spawn_blocking(move || demo::audio(&track))
                .await
                .map(|audio| stream.finish_with(audio))
                .map_err(|_| Error::BadStream),
            Self::Relay(relay) => relay.audio(&track.urn, stream).await,
            live => live.client()?.audio(&track.urn, stream).await,
        }
    }
}
