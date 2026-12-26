//! Where music comes from: the user's SoundCloud account, or the demo.

use crate::api::model::{Page, Playlist, Track, User};
use crate::api::{Audio, Client, Error};
use crate::demo;
use crate::player::Progress;

#[derive(Debug, Clone)]
pub enum Backend {
    SoundCloud(Client),
    Demo,
    /// Local files only.
    None,
}

fn single<T>(collection: Vec<T>) -> Page<T> {
    Page {
        collection,
        next_href: None,
    }
}

const DEMO: &str = "The demo can't change anything on SoundCloud";

impl Backend {
    fn client(&self) -> Result<&Client, Error> {
        match self {
            Self::SoundCloud(client) => Ok(client),
            Self::Demo => Err(Error::Other(DEMO.into())),
            Self::None => Err(Error::SignedOut),
        }
    }

    pub async fn me(self) -> Result<User, Error> {
        match self {
            Self::Demo => Ok(demo::user()),
            live => live.client()?.me().await,
        }
    }

    pub async fn likes(self) -> Result<Page<Track>, Error> {
        match self {
            Self::Demo => Ok(single(demo::likes())),
            live => live.client()?.likes().await,
        }
    }

    pub async fn more(self, next: String) -> Result<Page<Track>, Error> {
        self.client()?.more(&next).await
    }

    pub async fn playlists(self) -> Result<Vec<Playlist>, Error> {
        match self {
            Self::Demo => Ok(demo::playlists()),
            live => live.client()?.playlists().await,
        }
    }

    pub async fn playlist_tracks(self, urn: String) -> Result<Vec<Track>, Error> {
        match self {
            Self::Demo => Ok(demo::playlist_tracks(&urn)),
            live => live.client()?.playlist_tracks(&urn).await,
        }
    }

    pub async fn recent(self) -> Result<Vec<Track>, Error> {
        match self {
            Self::Demo => Ok(demo::recent()),
            live => live.client()?.recent().await,
        }
    }

    pub async fn feed(self) -> Result<Vec<Track>, Error> {
        match self {
            Self::Demo => Ok(demo::feed()),
            live => live.client()?.feed().await,
        }
    }

    pub async fn related(self, urn: String) -> Result<Vec<Track>, Error> {
        match self {
            Self::Demo => Ok(demo::related()),
            live => live.client()?.related(&urn).await,
        }
    }

    pub async fn genre(self, name: String) -> Result<Vec<Track>, Error> {
        match self {
            Self::Demo => Ok(demo::genre(&name)),
            live => live.client()?.genre(&name).await,
        }
    }

    pub async fn my_tracks(self) -> Result<Vec<Track>, Error> {
        match self {
            Self::Demo => Ok(demo::my_tracks()),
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
            live if is_link => Ok(single(vec![live.client()?.resolve(&query).await?])),
            live => live.client()?.search(&query).await,
        }
    }

    pub async fn set_liked(self, urn: String, liked: bool) -> Result<(), Error> {
        match self {
            Self::Demo => Ok(()),
            live => live.client()?.set_liked(&urn, liked).await,
        }
    }

    pub async fn create_playlist(self, title: String) -> Result<Playlist, Error> {
        self.client()?.create_playlist(&title).await
    }

    pub async fn rename_playlist(self, urn: String, title: String) -> Result<(), Error> {
        self.client()?.rename_playlist(&urn, &title).await
    }

    pub async fn edit_playlist(
        self,
        playlist: Playlist,
        track: String,
        add: bool,
    ) -> Result<(), Error> {
        self.client()?.edit_playlist(&playlist, &track, add).await
    }

    pub async fn audio(self, track: Track, progress: Progress) -> Result<Audio, Error> {
        if let Some(path) = track.local {
            let bytes = tokio::fs::read(path).await;
            return bytes
                .map(Into::into)
                .map_err(|_| Error::Other("This file can't be read any more".into()));
        }
        match self {
            Self::Demo => tokio::task::spawn_blocking(move || demo::audio(&track))
                .await
                .map_err(|_| Error::BadStream),
            live => {
                live.client()?
                    .audio(&track.urn, |value| progress.set(value))
                    .await
            }
        }
    }
}
