//! Made-up artists, generated covers and synthesised music, for `--demo`.
//!
//! It shows the whole app without an account, and makes the README screenshots.

use std::f32::consts::TAU;

use image::{Rgba, RgbaImage};

use crate::api::Audio;
use crate::api::model::{Comment, Details, Playlist, Track, User};
use crate::lyrics::{self, Line};

const SONGS: [(&str, &str, &str, u64); 24] = [
    ("Paper Lanterns", "Mira Vale", "Ambient", 214),
    ("Night Bus Home", "Oskar Lind", "Lo-fi", 187),
    ("Glass Harbour", "Tidewater Club", "Electronic", 242),
    ("Slow Orbit", "Juno Adair", "Ambient", 301),
    ("Copper Sky", "The Late Ferns", "Indie", 228),
    ("Low Tide", "Mira Vale", "Ambient", 196),
    ("Second Window", "Hollis & Wren", "Indie", 205),
    ("Afterimage", "Nightform", "House", 334),
    ("Salt & Static", "Tidewater Club", "Electronic", 219),
    ("Kitchen Light", "Oskar Lind", "Lo-fi", 154),
    ("Northbound", "Nightform", "House", 372),
    ("Soft Machinery", "Ada Quill", "Electronic", 263),
    ("Velvet Rain", "Juno Adair", "R&B", 208),
    ("Tin Roof Hymn", "The Late Ferns", "Indie", 246),
    ("Moss", "Ada Quill", "Ambient", 178),
    ("Eleven Floors Up", "Hollis & Wren", "R&B", 221),
    ("Halogen", "Nightform", "House", 318),
    ("Postcard, Unsent", "Mira Vale", "Lo-fi", 169),
    ("Weather Balloon", "Tidewater Club", "Electronic", 254),
    ("Orchard Road", "The Late Ferns", "Indie", 233),
    ("Quiet Engine", "Ada Quill", "House", 287),
    ("Blue Hour Radio", "Oskar Lind", "Lo-fi", 192),
    ("Marrow", "Juno Adair", "R&B", 215),
    ("Everything, Almost", "Hollis & Wren", "Indie", 240),
];

const LRC: &str = "\
[00:04.00]Streetlights hum a borrowed tune
[00:09.00]Paper lanterns, half a moon
[00:14.00]You said the city never sleeps
[00:19.00]It only counts the time it keeps
[00:25.00]So hold the light a little lower
[00:30.00]Let the evening travel slower
[00:35.00]Every window is a story
[00:40.00]Every shadow, morning glory
[00:46.00]And we float, float over the water
[00:52.00]Paper and flame, getting brighter
[00:58.00]
[01:06.00]Rain arrives in quiet letters
[01:11.00]Nothing said, but said much better
[01:16.00]Fold the night and let it go
[01:21.00]Somewhere only rivers know
[01:27.00]And we float, float over the water
[01:33.00]Paper and flame, getting brighter
[01:39.00]Hold the light a little longer
[01:45.00]Until the dark is something softer";

fn urn(index: usize) -> String {
    format!("demo:{index}")
}

fn track(index: usize) -> Track {
    let (title, artist, genre, seconds) = SONGS[index % SONGS.len()];
    Track {
        urn: urn(index),
        title: title.into(),
        artwork_url: Some(urn(index)),
        duration: seconds * 1000,
        genre: Some(genre.into()),
        playback_count: Some(1200 + (index as u64 * 7919) % 90_000),
        user: User {
            username: artist.into(),
            ..User::default()
        },
        ..Track::default()
    }
}

fn pick(indices: impl IntoIterator<Item = usize>) -> Vec<Track> {
    indices.into_iter().map(track).collect()
}

pub fn user() -> User {
    User {
        urn: "demo:user".into(),
        username: "Robin Example".into(),
        avatar_url: Some("demo:77".into()),
        city: Some("Sampletown".into()),
        description: Some("Collecting quiet songs for loud days. This is a demo profile.".into()),
        permalink_url: "https://soundcloud.com".into(),
        followers_count: 128,
        followings_count: 64,
        track_count: 3,
        public_favorites_count: likes().len() as u64,
        ..User::default()
    }
}

pub fn likes() -> Vec<Track> {
    pick(0..18)
}

pub fn my_tracks() -> Vec<Track> {
    let mut tracks = pick([3, 14, 21]);
    for track in &mut tracks {
        track.user.username = user().username;
    }
    tracks
}

pub fn playlists() -> Vec<Playlist> {
    ["Late night", "Focus", "Sunday slow", "Run", "Rainy window"]
        .into_iter()
        .enumerate()
        .map(|(index, title)| Playlist {
            urn: format!("demo-playlist:{index}"),
            title: title.into(),
            artwork_url: Some(format!("demo:{}", 40 + index)),
            track_count: playlist(index).len() as u64,
            sharing: if index % 2 == 0 { "private" } else { "public" }.into(),
            user: user(),
            ..Playlist::default()
        })
        .collect()
}

pub fn song(urn: &str) -> Option<(Track, Details)> {
    let index: usize = urn.strip_prefix("demo:")?.parse().ok()?;
    let details = Details {
        description: Some(
            "Written on the last train home and recorded in one take, with the window open.\n\nThank you for listening."
                .into(),
        ),
        created_at: format!("2026/{:02}/14 18:30:00 +0000", 1 + index % 9),
        comment_count: Some(comments().len() as u64),
        favoritings_count: Some(310 + index as u64 * 97),
        reposts_count: Some(12 + index as u64 * 5),
        ..Details::default()
    };
    Some((track(index), details))
}

pub fn comments() -> Vec<Comment> {
    [
        ("Mira Vale", 74, "This part gets me every single time."),
        ("Oskar Lind", 12, "That first chord!"),
        ("Ada Quill", 131, "Played this on repeat the whole way home. The quiet bit in the middle is my favourite, it feels like the city goes to sleep for a moment."),
        ("Hollis & Wren", 0, "Beautiful work."),
        ("Nightform", 168, "Would love to remix this one"),
        ("Juno Adair", 96, "Rainy window music"),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, (name, at, body))| Comment {
        urn: format!("demo-comment:{index}"),
        body: body.into(),
        created_at: format!("2026/{:02}/03 09:12:00 +0000", 11 - index),
        timestamp: (at > 0).then_some(at * 1000),
        user: User {
            username: name.into(),
            avatar_url: Some(urn(60 + index)),
            ..User::default()
        },
    })
    .collect()
}

/// What a search for playlists finds.
pub fn albums() -> Vec<Playlist> {
    let mut all = playlists();
    for album in all.iter_mut().step_by(2) {
        album.playlist_type = "album".into();
    }
    all
}

fn playlist(index: usize) -> Vec<Track> {
    pick((index..SONGS.len()).step_by(index + 2))
}

pub fn playlist_tracks(urn: &str) -> Vec<Track> {
    urn.rsplit(':')
        .next()
        .and_then(|index| index.parse().ok())
        .map(playlist)
        .unwrap_or_default()
}

pub fn recent() -> Vec<Track> {
    pick([7, 2, 11, 0, 16, 5])
}

pub fn feed() -> Vec<Track> {
    pick([18, 6, 20, 13, 9, 22, 4])
}

pub fn related() -> Vec<Track> {
    pick([12, 3, 19, 8, 23, 14, 1])
}

pub fn genre(name: &str) -> Vec<Track> {
    pick((0..SONGS.len()).filter(|&index| SONGS[index].2 == name))
}

pub fn search(query: &str) -> Vec<Track> {
    let query = query.to_lowercase();
    pick((0..SONGS.len()).filter(|&index| {
        let (title, artist, genre, _) = SONGS[index];
        [title, artist, genre]
            .iter()
            .any(|text| text.to_lowercase().contains(&query))
    }))
}

pub fn lyrics() -> Vec<Line> {
    lyrics::parse(LRC)
}

/// A soft gradient with two circles, different for every seed.
pub fn cover(seed: u32) -> RgbaImage {
    const EDGE: u32 = 480;
    let unit = |salt: u32| {
        let mixed = (seed.wrapping_add(1))
            .wrapping_mul(2_654_435_761)
            .wrapping_add(salt.wrapping_mul(40_503));
        ((mixed ^ (mixed >> 13)).wrapping_mul(1_274_126_177) >> 8 & 0xFFFF) as f32 / 65_535.0
    };
    let hue = unit(1);
    let (from, to) = (
        hsv(hue, 0.55, 0.38),
        hsv(hue + 0.08 + unit(2) * 0.1, 0.46, 0.84),
    );
    let sun = (
        0.25 + unit(3) * 0.5,
        0.25 + unit(4) * 0.4,
        0.16 + unit(5) * 0.16,
    );
    let hill = (unit(6), 1.05 + unit(7) * 0.2, 0.45 + unit(8) * 0.2);
    let (light, dark) = (hsv(hue + 0.08, 0.2, 0.98), hsv(hue - 0.06, 0.6, 0.22));
    RgbaImage::from_fn(EDGE, EDGE, |x, y| {
        let (u, v) = (x as f32 / EDGE as f32, y as f32 / EDGE as f32);
        let mut color = mix(from, to, v * 0.8 + u * 0.2);
        let inside = |(cx, cy, radius): (f32, f32, f32)| {
            ((radius - ((u - cx).powi(2) + (v - cy).powi(2)).sqrt()) * EDGE as f32 / 1.5 + 0.5)
                .clamp(0.0, 1.0)
        };
        color = mix(color, light, inside(sun) * 0.85);
        color = mix(color, dark, inside(hill) * 0.9);
        let [r, g, b] = color.map(|value| (value * 255.0) as u8);
        Rgba([r, g, b, 255])
    })
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn hsv(hue: f32, saturation: f32, value: f32) -> [f32; 3] {
    [5.0, 3.0, 1.0].map(|n: f32| {
        let k = (n + hue.rem_euclid(1.0) * 6.0) % 6.0;
        value - value * saturation * k.min(4.0 - k).clamp(0.0, 1.0)
    })
}

pub fn audio(track: &Track) -> Audio {
    let seed = track
        .urn
        .rsplit(':')
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    tone(seed, track.duration as f32 / 1000.0)
}

/// Chords, a plucked melody and a soft kick, as a 16-bit WAV file.
pub fn tone(seed: u32, seconds: f32) -> Audio {
    const RATE: u32 = 22_050;
    const CHORDS: [[i32; 4]; 4] = [[0, 4, 7, 11], [-3, 0, 4, 7], [-7, -3, 0, 4], [-5, -1, 2, 5]];
    let root = 110.0 * 2f32.powf((seed % 12) as f32 / 12.0);
    let beat = 60.0 / (72.0 + (seed * 13 % 48) as f32);
    let note = |steps: i32| root * 2f32.powf(steps as f32 / 12.0);
    let frames = (seconds * RATE as f32) as u32;
    let size = frames * 2;
    let mut wav = Vec::with_capacity(44 + size as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + size).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * 2).to_le_bytes());
    wav.extend_from_slice(b"\x02\0\x10\0data");
    wav.extend_from_slice(&size.to_le_bytes());
    for frame in 0..frames {
        let t = frame as f32 / RATE as f32;
        let chord = CHORDS[(t / (beat * 4.0)) as usize % 4];
        let in_beat = t % beat;
        let pad: f32 = chord
            .iter()
            .map(|&step| (TAU * note(step) * t).sin())
            .sum::<f32>()
            * 0.06;
        let half = t % (beat / 2.0);
        let step = chord[((t / (beat / 2.0)) as u32)
            .wrapping_mul(7)
            .wrapping_add(seed) as usize
            % 4]
            + 24;
        let pluck = ((TAU * note(step) * t).sin() + 0.4 * (TAU * note(step) * 3.0 * t).sin())
            * (-half * 9.0).exp()
            * 0.16;
        let kick = (TAU * (48.0 * in_beat + 6.0 * (1.0 - (-in_beat * 30.0).exp()))).sin()
            * (-in_beat * 9.0).exp()
            * 0.34;
        let edge = (t * 4.0).min((seconds - t) * 4.0).clamp(0.0, 1.0);
        // Verses, choruses and a break, eight bars each, so songs rise and fall.
        let part = t / (beat * 32.0);
        let level = |part: f32| [0.35, 0.6, 1.0, 0.55, 0.95, 0.25, 0.8, 1.0][part as usize % 8];
        let blend = ((part.fract() - 0.92) / 0.08).max(0.0);
        let loud = level(part) * (1.0 - blend) + level(part + 1.0) * blend;
        let drums = ((loud - 0.3) * 2.5).clamp(0.0, 1.0);
        let sway = 0.85 + 0.15 * (t * 0.9 + seed as f32).sin();
        let sample = (pad * (0.5 + loud * 0.5) + pluck * loud + kick * drums) * sway * edge;
        wav.extend_from_slice(&((sample * 32_000.0) as i16).to_le_bytes());
    }
    wav.into()
}
