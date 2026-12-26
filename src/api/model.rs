//! SoundCloud's JSON, reduced to what the app shows.

use serde::{Deserialize, Deserializer, Serialize};

/// Reads `null` as the type's default. SoundCloud sends `null` for many plain fields.
fn nullable<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct User {
    #[serde(deserialize_with = "nullable")]
    pub urn: String,
    #[serde(deserialize_with = "nullable")]
    pub username: String,
    pub full_name: Option<String>,
    pub avatar_url: Option<String>,
    pub city: Option<String>,
    pub country: Option<String>,
    pub description: Option<String>,
    pub website: Option<String>,
    #[serde(deserialize_with = "nullable")]
    pub permalink_url: String,
    #[serde(deserialize_with = "nullable")]
    pub followers_count: u64,
    #[serde(deserialize_with = "nullable")]
    pub followings_count: u64,
    #[serde(deserialize_with = "nullable")]
    pub track_count: u64,
    #[serde(deserialize_with = "nullable")]
    pub public_favorites_count: u64,
}

/// How much of a track SoundCloud lets this app play.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    #[default]
    Playable,
    Preview,
    Blocked,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Track {
    #[serde(deserialize_with = "nullable")]
    pub urn: String,
    #[serde(deserialize_with = "nullable")]
    pub title: String,
    pub metadata_artist: Option<String>,
    pub artwork_url: Option<String>,
    /// Milliseconds.
    #[serde(deserialize_with = "nullable")]
    pub duration: u64,
    pub genre: Option<String>,
    #[serde(deserialize_with = "nullable")]
    pub permalink_url: String,
    pub playback_count: Option<u64>,
    #[serde(deserialize_with = "nullable")]
    pub user: User,
    #[serde(deserialize_with = "nullable")]
    pub access: Access,
    #[serde(deserialize_with = "nullable")]
    pub downloadable: bool,
    /// Set for audio files on this computer; never sent by SoundCloud.
    #[serde(skip)]
    pub local: Option<std::path::PathBuf>,
}

impl Track {
    pub fn artist(&self) -> &str {
        self.metadata_artist
            .as_deref()
            .filter(|name| !name.trim().is_empty())
            .unwrap_or(&self.user.username)
    }

    pub fn is_local(&self) -> bool {
        self.local.is_some()
    }

    pub fn is_blocked(&self) -> bool {
        self.access == Access::Blocked
    }

    pub fn artwork(&self) -> Option<&str> {
        self.artwork_url
            .as_deref()
            .or(self.user.avatar_url.as_deref())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Playlist {
    #[serde(deserialize_with = "nullable")]
    pub urn: String,
    #[serde(deserialize_with = "nullable")]
    pub title: String,
    pub description: Option<String>,
    pub artwork_url: Option<String>,
    #[serde(deserialize_with = "nullable")]
    pub track_count: u64,
    #[serde(deserialize_with = "nullable")]
    pub sharing: String,
    #[serde(deserialize_with = "nullable")]
    pub permalink_url: String,
    #[serde(deserialize_with = "nullable")]
    pub user: User,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(bound = "T: Deserialize<'de>")]
pub struct Page<T> {
    pub collection: Vec<T>,
    #[serde(default)]
    pub next_href: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Activity {
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub origin: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Streams {
    pub hls_aac_160_url: Option<String>,
    pub hls_mp3_128_url: Option<String>,
    pub preview_mp3_128_url: Option<String>,
}

/// SoundCloud's artwork URLs carry their size in the name (`-large` is 100 px).
pub fn artwork_sized(url: &str, size: &str) -> String {
    url.replacen("-large.", &format!("-{size}."), 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nulls_and_missing_fields_do_not_fail_a_track() {
        let track: Track = serde_json::from_str(
            r#"{"urn":"soundcloud:tracks:1","title":"A","duration":null,"user":null,"access":null,"unknown":1}"#,
        )
        .unwrap();
        assert_eq!(track.duration, 0);
        assert_eq!(track.access, Access::Playable);
    }

    #[test]
    fn the_metadata_artist_wins_over_the_uploader() {
        let mut track = Track {
            user: User {
                username: "label".into(),
                ..User::default()
            },
            ..Track::default()
        };
        assert_eq!(track.artist(), "label");
        track.metadata_artist = Some(" ".into());
        assert_eq!(track.artist(), "label");
        track.metadata_artist = Some("singer".into());
        assert_eq!(track.artist(), "singer");
    }

    #[test]
    fn artwork_size_is_swapped_once() {
        assert_eq!(
            artwork_sized("https://i1.sndcdn.com/artworks-x-large.jpg", "t500x500"),
            "https://i1.sndcdn.com/artworks-x-t500x500.jpg"
        );
        assert_eq!(
            artwork_sized("https://x/a.jpg", "t500x500"),
            "https://x/a.jpg"
        );
    }
}
