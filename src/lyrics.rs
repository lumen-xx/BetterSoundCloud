//! Lyrics from LRCLIB (<https://lrclib.net>), a free and open lyrics database.
//!
//! The LRC line format handling follows `sc-lyrics` from zxcloli666/SoundCloud-Core (MIT).

use serde::Deserialize;

use crate::api::model::Track;

const API: &str = "https://lrclib.net/api/search";
/// A synced text is only useful if it belongs to a recording of about the same length.
const MAX_LENGTH_GAP: f64 = 4.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// Seconds from the start of the track.
    pub at: f64,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub enum Lyrics {
    #[default]
    Off,
    Loading,
    Synced(Vec<Line>),
    Plain(String),
    Missing,
    Failed,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Hit {
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    plain_lyrics: Option<String>,
    #[serde(default)]
    synced_lyrics: Option<String>,
}

pub async fn fetch(http: reqwest::Client, track: Track) -> Lyrics {
    let (artist, title) = names(&track);
    let request = http.get(API).query(&[
        ("track_name", title.as_str()),
        ("artist_name", artist.as_str()),
    ]);
    let hits: Result<Vec<Hit>, _> =
        async { request.send().await?.error_for_status()?.json().await }.await;
    match hits {
        Ok(hits) => pick(hits, track.duration as f64 / 1000.0),
        Err(error) => {
            tracing::debug!("lyrics: {}", error.without_url());
            Lyrics::Failed
        }
    }
}

fn pick(hits: Vec<Hit>, length: f64) -> Lyrics {
    let gap = |hit: &Hit| {
        hit.duration
            .map_or(f64::MAX, |duration| (duration - length).abs())
    };
    let synced = hits
        .iter()
        .filter(|hit| gap(hit) <= MAX_LENGTH_GAP)
        .filter_map(|hit| {
            let lines = parse(hit.synced_lyrics.as_deref()?);
            (!lines.is_empty()).then_some((gap(hit), lines))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, lines)) = synced {
        return Lyrics::Synced(lines);
    }
    hits.into_iter()
        .filter_map(|hit| hit.plain_lyrics)
        .find(|text| !text.trim().is_empty())
        .map_or(Lyrics::Missing, Lyrics::Plain)
}

/// Uploads are often titled "Artist - Song (Official Video) [Label]".
fn names(track: &Track) -> (String, String) {
    let title = strip_notes(&track.title);
    match title.split_once(" - ").or_else(|| title.split_once(" – ")) {
        Some((artist, song)) if !artist.trim().is_empty() && !song.trim().is_empty() => {
            (artist.trim().into(), song.trim().into())
        }
        _ => (track.artist().trim().into(), title),
    }
}

/// Drops bracketed remarks that are not part of the song's name. Remixes keep theirs.
fn strip_notes(title: &str) -> String {
    const NOISE: [&str; 10] = [
        "official",
        "video",
        "audio",
        "lyric",
        "free d",
        "prod",
        "out now",
        "premiere",
        "hq",
        "visualizer",
    ];
    let mut out = String::new();
    let mut rest = title;
    while let Some(open) = rest.find(['(', '[']) {
        let close = if rest[open..].starts_with('(') {
            ')'
        } else {
            ']'
        };
        let Some(length) = rest[open..].find(close) else {
            break;
        };
        let end = open + length + close.len_utf8();
        let note = rest[open..end].to_lowercase();
        out.push_str(&rest[..open]);
        if !NOISE.iter().any(|word| note.contains(word)) {
            out.push_str(&rest[open..end]);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn parse(lrc: &str) -> Vec<Line> {
    let offset = lrc.lines().find_map(offset).unwrap_or(0.0) / 1000.0;
    let mut lines = Vec::new();
    for raw in lrc.lines() {
        let mut rest = raw.trim();
        let mut times = Vec::new();
        while let Some((time, tail)) = stamp(rest) {
            times.push(time);
            rest = tail.trim_start();
        }
        lines.extend(times.into_iter().map(|time| Line {
            at: (time - offset).max(0.0),
            text: rest.to_owned(),
        }));
    }
    lines.sort_by(|a, b| a.at.total_cmp(&b.at));
    lines
}

fn offset(line: &str) -> Option<f64> {
    line.trim()
        .strip_prefix("[offset:")?
        .strip_suffix(']')?
        .trim()
        .parse()
        .ok()
}

/// `[mm:ss.xx]`, returning seconds and the text after it.
fn stamp(text: &str) -> Option<(f64, &str)> {
    let (inside, rest) = text.strip_prefix('[')?.split_once(']')?;
    let (minutes, seconds) = inside.split_once(':')?;
    let minutes: u32 = minutes.parse().ok()?;
    let seconds: f64 = seconds.replacen(':', ".", 1).parse().ok()?;
    seconds
        .is_finite()
        .then_some((f64::from(minutes) * 60.0 + seconds, rest))
}

/// The line being sung at `position`.
pub fn current(lines: &[Line], position: f64) -> Option<usize> {
    lines
        .partition_point(|line| line.at <= position)
        .checked_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::model::User;

    fn track(title: &str, user: &str) -> Track {
        Track {
            title: title.into(),
            user: User {
                username: user.into(),
                ..User::default()
            },
            ..Track::default()
        }
    }

    #[test]
    fn repeated_stamps_and_offsets_are_applied_in_order() {
        let lines =
            parse("[ar:x]\n[offset:+500]\n[00:10.50][01:02.00]Chorus\n[00:05.00]Verse\n[00:07]\n");
        let found: Vec<_> = lines
            .iter()
            .map(|line| (line.at, line.text.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                (4.5, "Verse"),
                (6.5, ""),
                (10.0, "Chorus"),
                (61.5, "Chorus")
            ]
        );
    }

    #[test]
    fn the_current_line_follows_the_position() {
        let lines = parse("[00:05.00]a\n[00:10.00]b");
        assert_eq!(current(&lines, 1.0), None);
        assert_eq!(current(&lines, 5.0), Some(0));
        assert_eq!(current(&lines, 99.0), Some(1));
    }

    #[test]
    fn upload_titles_are_split_and_cleaned() {
        assert_eq!(
            names(&track("Ann - Sea (Official Video) [HQ]", "label")),
            ("Ann".into(), "Sea".into())
        );
        assert_eq!(
            names(&track("Sea (Bob Remix)", "Ann")),
            ("Ann".into(), "Sea (Bob Remix)".into())
        );
        assert_eq!(names(&track("Broken (title", "Ann")).1, "Broken (title");
    }

    #[test]
    fn synced_text_of_another_length_is_not_used() {
        let hit = |duration, synced: &str| Hit {
            duration: Some(duration),
            plain_lyrics: Some("plain".into()),
            synced_lyrics: Some(synced.into()),
        };
        assert_eq!(
            pick(vec![hit(300.0, "[00:01.00]x")], 180.0),
            Lyrics::Plain("plain".into())
        );
        let best = pick(
            vec![hit(183.0, "[00:01.00]far"), hit(180.5, "[00:01.00]near")],
            180.0,
        );
        assert!(matches!(best, Lyrics::Synced(lines) if lines[0].text == "near"));
        assert_eq!(pick(vec![], 180.0), Lyrics::Missing);
    }

    #[tokio::test]
    #[ignore = "asks lrclib.net"]
    async fn lrclib_still_answers_as_expected() {
        let mut song = track("Never Gonna Give You Up", "Rick Astley");
        song.duration = 213_000;
        let found = fetch(crate::api::http_client(), song).await;
        assert!(matches!(found, Lyrics::Synced(lines) if lines.len() > 20));
    }
}
