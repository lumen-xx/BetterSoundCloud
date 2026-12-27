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

/// Some names arrive with their special letters still written as `\\u26E4`.
fn unescaped(text: String) -> String {
    let code = |at: &str| {
        let digits = at.strip_prefix("\\u")?.get(..4)?;
        let hex = digits.bytes().all(|digit| digit.is_ascii_hexdigit());
        hex.then(|| u16::from_str_radix(digits, 16).ok()).flatten()
    };
    if !text.contains("\\u") {
        return text;
    }
    let (mut done, mut rest) = (String::new(), text.as_str());
    while let Some(letter) = rest.chars().next() {
        let mut units = Vec::new();
        while let Some(unit) = code(rest) {
            units.push(unit);
            rest = &rest[6..];
        }
        if units.is_empty() {
            done.push(letter);
            rest = &rest[letter.len_utf8()..];
        } else {
            done.push_str(&String::from_utf16_lossy(&units));
        }
    }
    done
}

fn text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    nullable(deserializer).map(unescaped)
}

fn maybe_text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    Ok(Option::deserialize(deserializer)?.map(unescaped))
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct User {
    #[serde(deserialize_with = "nullable")]
    pub urn: String,
    #[serde(deserialize_with = "text")]
    pub username: String,
    #[serde(deserialize_with = "maybe_text")]
    pub full_name: Option<String>,
    pub avatar_url: Option<String>,
    pub city: Option<String>,
    pub country: Option<String>,
    #[serde(deserialize_with = "maybe_text")]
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
    #[serde(deserialize_with = "text")]
    pub title: String,
    #[serde(deserialize_with = "maybe_text")]
    pub metadata_artist: Option<String>,
    pub artwork_url: Option<String>,
    /// Milliseconds.
    #[serde(deserialize_with = "nullable")]
    pub duration: u64,
    #[serde(deserialize_with = "maybe_text")]
    pub genre: Option<String>,
    #[serde(deserialize_with = "nullable")]
    pub permalink_url: String,
    pub playback_count: Option<u64>,
    /// A picture of the song's loudness.
    pub waveform_url: Option<String>,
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

/// What only the page about a song shows.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Details {
    #[serde(deserialize_with = "maybe_text")]
    pub description: Option<String>,
    #[serde(deserialize_with = "nullable")]
    pub created_at: String,
    pub comment_count: Option<u64>,
    /// The likes have one name in SoundCloud's API and another on some servers.
    pub favoritings_count: Option<u64>,
    pub likes_count: Option<u64>,
    pub reposts_count: Option<u64>,
}

impl Details {
    pub fn likes(&self) -> Option<u64> {
        self.favoritings_count.or(self.likes_count)
    }
}

/// Milliseconds, which SoundCloud sends as a number or as text.
fn moment<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<u64>, D::Error> {
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(value.and_then(|value| match value {
        serde_json::Value::String(text) => text.parse().ok(),
        value => value.as_u64(),
    }))
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Comment {
    #[serde(deserialize_with = "nullable")]
    pub urn: String,
    #[serde(deserialize_with = "text")]
    pub body: String,
    #[serde(deserialize_with = "nullable")]
    pub created_at: String,
    /// The moment in the song it is about.
    #[serde(deserialize_with = "moment")]
    pub timestamp: Option<u64>,
    #[serde(deserialize_with = "nullable")]
    pub user: User,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Playlist {
    #[serde(deserialize_with = "nullable")]
    pub urn: String,
    #[serde(deserialize_with = "text")]
    pub title: String,
    #[serde(deserialize_with = "maybe_text")]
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
    #[serde(deserialize_with = "nullable")]
    pub set_type: String,
    #[serde(deserialize_with = "nullable")]
    pub playlist_type: String,
}

impl Playlist {
    /// Albums, EPs and singles are playlists of a certain type.
    pub fn is_album(&self) -> bool {
        [&self.set_type, &self.playlist_type].iter().any(|kind| {
            ["album", "ep", "single", "compilation"].contains(&kind.to_lowercase().as_str())
        })
    }
}

/// What the server still has to pass on to SoundCloud. It takes likes and playlist changes at
/// once, but sends them later.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Waiting {
    #[serde(alias = "pendingCount", deserialize_with = "nullable")]
    pub pending_count: u32,
    #[serde(alias = "delayedCount", deserialize_with = "nullable")]
    pub delayed_count: u32,
    #[serde(alias = "failedCount", deserialize_with = "nullable")]
    pub failed_count: u32,
    #[serde(alias = "deadCount", deserialize_with = "nullable")]
    pub dead_count: u32,
    #[serde(alias = "retryInSec", deserialize_with = "nullable")]
    pub retry_in_sec: u32,
    #[serde(alias = "needsRelogin", deserialize_with = "nullable")]
    pub needs_relogin: bool,
}

impl Waiting {
    pub fn waiting(&self) -> u32 {
        self.pending_count.max(self.delayed_count) + self.stuck()
    }

    pub fn stuck(&self) -> u32 {
        self.failed_count.max(self.dead_count)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(bound = "T: Deserialize<'de>")]
pub struct Page<T> {
    pub collection: Vec<T>,
    #[serde(default)]
    pub next_href: Option<String>,
    /// The server is looking for changes on SoundCloud, so asking again soon is worth it.
    #[serde(skip)]
    pub refreshing: bool,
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
    fn names_with_written_out_codes_become_letters() {
        let track: Track = serde_json::from_str(
            r#"{"title":"C:\\users \\u00e9\\uZZ","metadata_artist":"\\u26E4\\uD835\\uDE9C"}"#,
        )
        .unwrap();
        assert_eq!(track.title, "C:\\users é\\uZZ");
        assert_eq!(track.artist(), "\u{26E4}\u{1D69C}");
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
