//! The page about one song: its numbers, its text, songs like it, and the comments.

use std::time::{SystemTime, UNIX_EPOCH};

use iced::widget::{Column, button, column, container, image, row, space};
use iced::{Alignment, ContentFit, Element, Fill};
use lucide_icons::Icon;

use super::{notice, padded, pages, rows};
use crate::api::model::{Comment, Details};
use crate::app::{App, List, Message, Popup, Remote, Song};
use crate::art::Size;
use crate::player::Phase;
use crate::theme::{self, FAINT, MUTED, TEXT, icon, icon_button, label, sides, strong};

const COVER: f32 = 190.0;
/// Longer texts are cut until they are opened.
const ABOUT: usize = 320;

pub fn view<'a>(app: &'a App, urn: &'a str) -> Element<'a, Message> {
    let Some(song) = app.songs.get(urn) else {
        return notice(
            Icon::Music,
            "Song not found",
            "Search for it to open it again.",
        );
    };
    let details = song.details.ready();
    let list = List::Song(urn.to_owned());
    let similar: Vec<_> = song.list.iter().enumerate().skip(1).collect();
    let similar = (!similar.is_empty()).then(|| {
        let tiles = similar
            .into_iter()
            .map(|(at, track)| rows::tile(app, track, Message::Play(list.clone(), at)));
        pages::shelf(
            0,
            "Similar songs",
            None,
            Some(list.clone()),
            tiles.collect(),
        )
    });
    let content = column![
        head(app, song, details),
        details.and_then(|details| about(song, details)),
        similar,
        comments(app, song, details),
    ];
    padded(app, content.spacing(28))
}

fn head<'a>(app: &'a App, song: &'a Song, details: Option<&'a Details>) -> Element<'a, Message> {
    let track = song.track();
    let current = app.player.phase != Phase::Idle && app.player.is_current(&track.urn);
    let playing = current && !app.player.is_paused();
    // Sharp, once the large one is here.
    let cover = match app.gallery.get(track.artwork(), Size::Large) {
        Some(art) => image(art.cover.clone())
            .width(COVER)
            .height(COVER)
            .content_fit(ContentFit::Cover)
            .border_radius(8.0)
            .into(),
        None => rows::cover(app, track.artwork(), COVER, 8.0),
    };
    let facts = [
        Some(track.artist().to_owned()),
        details.and_then(|details| date(&details.created_at)),
        Some(rows::time(track.duration as f64 / 1000.0)),
    ];
    let facts: Vec<String> = facts.into_iter().flatten().collect();
    let numbers = [
        ("Plays", track.playback_count),
        ("Likes", details.and_then(Details::likes)),
        ("Reposts", details.and_then(|details| details.reposts_count)),
        (
            "Comments",
            details.and_then(|details| details.comment_count),
        ),
    ];
    // Artists can hide them; then SoundCloud sends nothing or zero.
    let numbers = numbers
        .into_iter()
        .filter_map(|(name, value)| value.filter(|value| *value > 0).map(|value| (name, value)))
        .map(|(name, value)| {
            column![strong(rows::short(value), 16.0), label(name, 11.5, MUTED)]
                .spacing(1)
                .into()
        });
    let play = Message::Play(List::Song(track.urn.clone()), 0);
    let menu = Message::Popup(Popup::Track(track.clone(), None));
    let tools = row![
        rows::main_button(if playing { "Pause" } else { "Play" }, play),
        rows::plain_button("Play next", Message::PlayNext(track.clone())),
        rows::heart(app, track, 16.0),
        (!track.permalink_url.is_empty()).then(|| {
            icon_button(Icon::ExternalLink, 15.0, MUTED)
                .on_press(Message::OpenLink(track.permalink_url.clone()))
        }),
        icon_button(Icon::Ellipsis, 16.0, MUTED).on_press(menu),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let genre = track.genre.as_deref().filter(|genre| !genre.is_empty());
    row![
        cover,
        column![
            label(genre.unwrap_or("Song"), 12.5, MUTED).font(theme::MEDIUM),
            strong(track.title.as_str(), 30.0),
            label(facts.join("  ·  "), 13.0, MUTED),
            // Keeps its room, so nothing jumps when the numbers arrive.
            container(iced::widget::Row::with_children(numbers).spacing(26)).height(38),
            tools,
        ]
        .spacing(10)
        .width(Fill),
    ]
    .spacing(26)
    .align_y(Alignment::Center)
    .into()
}

fn about<'a>(song: &'a Song, details: &'a Details) -> Option<Element<'a, Message>> {
    let text = details.description.as_deref()?.trim();
    if text.is_empty() {
        return None;
    }
    let short = shortened(text);
    let toggle = (short.len() < text.len()).then(|| {
        let name = if song.unfolded {
            "Show less"
        } else {
            "Show more"
        };
        button(label(name, 12.5, TEXT).font(theme::MEDIUM))
            .on_press(Message::UnfoldAbout)
            .padding(0)
            .style(|_, _| button::Style::default())
    });
    let shown = match song.unfolded || toggle.is_none() {
        true => text.to_owned(),
        false => format!("{}…", short.trim_end()),
    };
    Some(
        container(column![label(shown, 13.5, MUTED).line_height(1.5), toggle].spacing(8))
            .padding(16)
            .width(Fill)
            .style(theme::card)
            .into(),
    )
}

/// The first few lines of a text.
fn shortened(text: &str) -> &str {
    let lines = text.match_indices('\n').nth(4).map(|(at, _)| at);
    let letters = text.char_indices().nth(ABOUT).map(|(at, _)| at);
    let end = [lines, letters].into_iter().flatten().min();
    &text[..end.unwrap_or(text.len())]
}

fn comments<'a>(
    app: &'a App,
    song: &'a Song,
    details: Option<&'a Details>,
) -> Element<'a, Message> {
    let count = details
        .and_then(|details| details.comment_count)
        .filter(|count| *count > 0);
    let heading = row![
        strong("Comments", 20.0),
        count.map(|count| label(rows::short(count), 13.0, MUTED)),
    ]
    .spacing(9)
    .align_y(Alignment::Center);
    let quiet = |text| container(label(text, 13.0, FAINT)).padding(sides(10.0, 0.0));
    let list: Element<'_, Message> = match &song.comments {
        Remote::Idle | Remote::Loading => quiet("Loading comments…").into(),
        Remote::Failed(reason) => row![
            label(reason.as_str(), 13.0, MUTED),
            rows::plain_button("Try again", Message::Refresh)
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .into(),
        Remote::Ready(all) if all.is_empty() => quiet("No comments yet").into(),
        Remote::Ready(all) => {
            let track = song.track();
            let here = app.player.is_current(&track.urn)
                && matches!(app.player.phase, Phase::Playing | Phase::Paused);
            let today = today();
            let all = all.iter().map(|one| comment(app, one, here, today));
            column![
                Column::with_children(all).spacing(18),
                pages::more(app, song.comments_next.as_ref(), Message::MoreComments),
            ]
            .into()
        }
    };
    column![heading, list].spacing(16).into()
}

fn comment<'a>(app: &'a App, comment: &'a Comment, here: bool, today: i64) -> Element<'a, Message> {
    const EDGE: f32 = 34.0;
    let url = comment.user.avatar_url.as_deref();
    let picture = match app.gallery.get(url, Size::Small) {
        Some(_) => rows::cover(app, url, EDGE, EDGE / 2.0),
        None => container(icon(Icon::User, 15.0, FAINT))
            .center(EDGE)
            .style(|_| theme::filled(theme::white(0.07), EDGE / 2.0))
            .into(),
    };
    // While the song plays, the time leads to that moment.
    let moment = comment.timestamp.filter(|at| *at > 0).map(|at| {
        let seconds = at as f64 / 1000.0;
        let time = label(rows::time(seconds), 11.5, if here { TEXT } else { MUTED });
        button(time)
            .on_press_maybe(here.then_some(Message::JumpTo(seconds)))
            .padding(sides(1.0, 6.0))
            .style(|_, status| theme::framed(status))
    });
    let name = row![
        strong(comment.user.username.as_str(), 13.0),
        moment,
        ago(&comment.created_at, today).map(|ago| label(ago, 11.5, FAINT)),
        space::horizontal(),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    row![
        picture,
        column![
            name,
            label(comment.body.as_str(), 13.5, theme::white(0.78)).line_height(1.45)
        ]
        .spacing(4)
        .width(Fill),
    ]
    .spacing(12)
    .into()
}

// Dates come as `2026/05/14 18:30:00 +0000` or `2026-05-14T18:30:00Z`.

fn parts(text: &str) -> Option<(i64, i64, i64)> {
    let mut parts = text.get(..10)?.split(['/', '-']);
    let mut next = || parts.next()?.parse::<i64>().ok();
    let (year, month, day) = (next()?, next()?, next()?);
    ((1..=12).contains(&month) && (1..=31).contains(&day)).then_some((year, month, day))
}

fn date(text: &str) -> Option<String> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let (year, month, day) = parts(text)?;
    Some(format!("{day} {} {year}", MONTHS[month as usize - 1]))
}

/// Days since 1970.
fn days((year, month, day): (i64, i64, i64)) -> i64 {
    // Counts from March, so the leap day comes last.
    let year = if month <= 2 { year - 1 } else { year };
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    365 * year + year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400) + day_of_year
        - 719_468
}

fn today() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| (since.as_secs() / 86_400) as i64)
}

fn ago(text: &str, today: i64) -> Option<String> {
    let (number, unit) = match today - days(parts(text)?) {
        ..=0 => return Some("today".into()),
        1 => return Some("yesterday".into()),
        days @ 2..=30 => (days, "day"),
        days @ 31..=364 => (days / 30, "month"),
        days => (days / 365, "year"),
    };
    let more = if number == 1 { "" } else { "s" };
    Some(format!("{number} {unit}{more} ago"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_read_well_in_both_of_their_forms() {
        assert_eq!(date("2026/05/14 18:30:00 +0000").unwrap(), "14 May 2026");
        assert_eq!(date("2024-02-29T01:00:00Z").unwrap(), "29 Feb 2024");
        assert_eq!(date(""), None);
        assert_eq!(date("2026/13/01 00:00"), None);
        assert_eq!(days((1970, 1, 1)), 0);
        assert_eq!(days((2024, 3, 1)) - days((2024, 2, 28)), 2);
        let today = days((2026, 5, 14));
        let ago = |text| ago(text, today).unwrap();
        assert_eq!(ago("2026/05/14 23:00:00 +0000"), "today");
        assert_eq!(ago("2026/05/13"), "yesterday");
        assert_eq!(ago("2026/05/04"), "10 days ago");
        assert_eq!(ago("2026/04/10"), "1 month ago");
        assert_eq!(ago("2023/05/01"), "3 years ago");
    }

    #[test]
    fn long_texts_are_cut_between_letters() {
        assert_eq!(shortened("short"), "short");
        assert_eq!(shortened("1\n2\n3\n4\n5\n6"), "1\n2\n3\n4\n5");
        assert_eq!(shortened(&"ü".repeat(900)).chars().count(), ABOUT);
    }
}
