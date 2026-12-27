//! Settings go to a JSON file; the API key and sign-in go to the system keychain.

use std::path::PathBuf;

use directories::{ProjectDirs, UserDirs};
use serde::{Deserialize, Serialize};

use crate::api::auth::{Credentials, Tokens};
use crate::api::model::Track;
use crate::keychain;
use crate::queue::Repeat;

const SERVICE: &str = "BetterSoundCloud";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Equalizer {
    #[default]
    Flat,
    Bass,
    Vocal,
    Bright,
}

impl Equalizer {
    pub const ALL: [Self; 4] = [Self::Flat, Self::Bass, Self::Vocal, Self::Bright];

    /// Gain in dB for 32 Hz up to 16 kHz, one octave apart.
    pub fn gains(self) -> [f64; 10] {
        match self {
            Self::Flat => [0.0; 10],
            Self::Bass => [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            Self::Vocal => [-2.0, -2.0, -1.0, 0.0, 2.0, 3.0, 3.0, 2.0, 0.0, -1.0],
            Self::Bright => [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 5.0],
        }
    }
}

impl std::fmt::Display for Equalizer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Flat => "Flat",
            Self::Bass => "Bass",
            Self::Vocal => "Vocal",
            Self::Bright => "Bright",
        })
    }
}

/// How the full-window player moves to the music.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scene {
    /// Drops that melt into each other.
    #[default]
    Lava,
    /// One soft shape around the cover whose edge follows the spectrum.
    Halo,
    /// Curtains of light.
    Aurora,
    /// Rings that travel outwards.
    Ripple,
    /// Petals that open with the bass.
    Bloom,
    /// Paper columns as high as their frequency is loud.
    Skyline,
    /// Rising circles.
    Bubbles,
    Spiral,
    /// A kaleidoscope.
    Prism,
    /// Folds of cloth.
    Silk,
    /// The height lines of a moving map.
    Contour,
    /// Printed dots.
    Halftone,
}

impl Scene {
    /// In the order the shader numbers them.
    pub const ALL: [Self; 12] = [
        Self::Lava,
        Self::Halo,
        Self::Aurora,
        Self::Ripple,
        Self::Bloom,
        Self::Skyline,
        Self::Bubbles,
        Self::Spiral,
        Self::Prism,
        Self::Silk,
        Self::Contour,
        Self::Halftone,
    ];

    /// The scene `by` places further, going round at the ends.
    pub fn step(self, by: isize) -> Self {
        let count = Self::ALL.len() as isize;
        Self::ALL[(self as isize + by).rem_euclid(count) as usize]
    }
}

/// The colour of what is chosen, playing or liked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Accent {
    #[default]
    White,
    Orange,
    Red,
    Pink,
    Purple,
    Blue,
    Teal,
    Green,
    Yellow,
}

impl Accent {
    pub const ALL: [Self; 9] = [
        Self::White,
        Self::Orange,
        Self::Red,
        Self::Pink,
        Self::Purple,
        Self::Blue,
        Self::Teal,
        Self::Green,
        Self::Yellow,
    ];
}

/// Where the app's colours come from. The big player always follows the song.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Palette {
    /// Icons, buttons and the background follow the cover.
    Song,
    /// Everything has the chosen accent.
    Chosen,
    /// Icons and buttons have the accent, the background follows the cover.
    #[default]
    Mixed,
}

impl Palette {
    pub const ALL: [Self; 3] = [Self::Song, Self::Chosen, Self::Mixed];
}

/// Up to 0.2.5 this was a switch for the background only.
fn palette<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Palette, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Switch(bool),
        Palette(Palette),
    }
    Ok(match Stored::deserialize(deserializer)? {
        Stored::Switch(true) => Palette::Mixed,
        Stored::Switch(false) => Palette::Chosen,
        Stored::Palette(palette) => palette,
    })
}

/// What lies behind the pages.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Backdrop {
    #[default]
    Glow,
    Paper,
    Silk,
    Contour,
    Waves,
    Dots,
    Plain,
}

impl Backdrop {
    /// In the order the shader numbers them.
    pub const ALL: [Self; 7] = [
        Self::Glow,
        Self::Paper,
        Self::Silk,
        Self::Contour,
        Self::Waves,
        Self::Dots,
        Self::Plain,
    ];
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub volume: f64,
    /// Seconds. Zero still joins tracks without a gap.
    pub crossfade: f64,
    pub normalize: bool,
    pub equalizer: Equalizer,
    pub lyrics: bool,
    pub autoplay: bool,
    pub check_updates: bool,
    pub music_dir: PathBuf,
    pub sidebar: bool,
    pub scene: Scene,
    /// Every song brings the next scene.
    pub scene_per_song: bool,
    pub accent: Accent,
    pub backdrop: Backdrop,
    #[serde(alias = "tinted", deserialize_with = "palette")]
    pub palette: Palette,
}

impl Default for Settings {
    fn default() -> Self {
        let music = UserDirs::new()
            .and_then(|dirs| {
                dirs.audio_dir()
                    .map(PathBuf::from)
                    .or(Some(dirs.home_dir().join("Music")))
            })
            .unwrap_or_default();
        Self {
            volume: 0.8,
            crossfade: 2.0,
            normalize: true,
            equalizer: Equalizer::Flat,
            lyrics: true,
            autoplay: true,
            check_updates: true,
            music_dir: music.join("BetterSoundCloud"),
            sidebar: true,
            scene: Scene::default(),
            scene_per_song: false,
            accent: Accent::default(),
            backdrop: Backdrop::default(),
            palette: Palette::default(),
        }
    }
}

fn file(name: &str) -> Option<PathBuf> {
    Some(
        ProjectDirs::from("io.github", "lumen-xx", "BetterSoundCloud")?
            .config_dir()
            .join(name),
    )
}

fn read<T: serde::de::DeserializeOwned>(name: &str) -> Option<T> {
    serde_json::from_slice(&std::fs::read(file(name)?).ok()?).ok()
}

fn write(name: &str, value: &impl Serialize) {
    let Some(path) = file(name) else { return };
    let write = || -> std::io::Result<()> {
        std::fs::create_dir_all(path.parent().expect("the path has a folder"))?;
        let partial = path.with_extension("json.new");
        std::fs::write(&partial, serde_json::to_vec_pretty(value)?)?;
        std::fs::rename(partial, &path)
    };
    if let Err(error) = write() {
        tracing::warn!("{name} was not saved: {error}");
    }
}

const HISTORY: &str = "history.json";

/// What was played last in this app, newest first.
pub fn history() -> Vec<Track> {
    read(HISTORY).unwrap_or_default()
}

pub fn save_history(tracks: &[Track]) {
    write(HISTORY, &tracks);
}

pub fn clear_history() {
    if let Some(path) = file(HISTORY) {
        std::fs::remove_file(path).ok();
    }
}

/// The queue, to go on with after a restart.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub songs: Vec<Kept>,
    pub at: usize,
    pub shuffle: bool,
    pub repeat: Repeat,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    track: Track,
    /// A track itself doesn't tell where its file is.
    file: Option<PathBuf>,
}

impl From<&Track> for Kept {
    fn from(track: &Track) -> Self {
        Self {
            track: track.clone(),
            file: track.local.clone(),
        }
    }
}

impl From<Kept> for Track {
    fn from(kept: Kept) -> Self {
        Self {
            local: kept.file,
            ..kept.track
        }
    }
}

/// The song and its second. It changes all the time, so it has a small file of its own.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    pub urn: String,
    pub seconds: f64,
}

const SESSION: &str = "queue.json";
const PLACE: &str = "place.json";

impl Session {
    pub fn load() -> Self {
        read(SESSION).unwrap_or_default()
    }

    pub fn save(&self) {
        write(SESSION, self);
    }
}

impl Place {
    pub fn load() -> Self {
        read(PLACE).unwrap_or_default()
    }

    pub fn save(&self) {
        write(PLACE, self);
    }
}

pub fn clear_session() {
    for path in [SESSION, PLACE].into_iter().filter_map(file) {
        std::fs::remove_file(path).ok();
    }
}

impl Settings {
    pub fn load() -> Self {
        read("settings.json").unwrap_or_default()
    }

    pub fn save(&self) {
        write("settings.json", self);
    }
}

/// Everything that goes to the keychain.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Secrets {
    pub credentials: Option<Credentials>,
    pub tokens: Option<Tokens>,
    /// The session with SoundCloud Desktop's servers.
    pub relay: Option<String>,
}

impl Secrets {
    pub fn load() -> Self {
        keychain::load(SERVICE)
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let json = serde_json::to_string(self).map_err(|error| error.to_string())?;
        keychain::save(SERVICE, &json)
    }

    pub fn clear() {
        keychain::clear(SERVICE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_colour_switch_still_counts() {
        let of = |text: &str| serde_json::from_str::<Settings>(text).unwrap().palette;
        assert_eq!(of(r#"{"tinted":true}"#), Palette::Mixed);
        assert_eq!(of(r#"{"tinted":false}"#), Palette::Chosen);
        assert_eq!(of("{}"), Palette::Mixed);
        let song = Settings {
            palette: Palette::Song,
            ..Settings::default()
        };
        assert_eq!(of(&serde_json::to_string(&song).unwrap()), Palette::Song);
    }

    #[test]
    fn a_kept_queue_still_knows_the_files_of_its_songs() {
        let own = Track {
            urn: "file".into(),
            local: Some("/music/own.mp3".into()),
            ..Track::default()
        };
        let session = Session {
            songs: vec![Kept::from(&own), Kept::from(&Track::default())],
            at: 1,
            shuffle: true,
            repeat: Repeat::One,
        };
        let text = serde_json::to_string(&session).unwrap();
        let back: Session = serde_json::from_str(&text).unwrap();
        assert_eq!((back.at, back.shuffle, back.repeat), (1, true, Repeat::One));
        let songs: Vec<Track> = back.songs.into_iter().map(Track::from).collect();
        assert_eq!(songs, [own, Track::default()]);
    }

    #[test]
    fn old_or_partial_settings_keep_their_values() {
        let settings: Settings = serde_json::from_str(r#"{"volume":0.3,"gone":true}"#).unwrap();
        assert_eq!(settings.volume, 0.3);
        assert_eq!(settings.crossfade, Settings::default().crossfade);
    }
}
