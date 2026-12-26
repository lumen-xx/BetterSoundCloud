//! Tracks, covers and small pieces that several pages share.

use iced::widget::{Column, button, column, container, image, row, space, text_input};
use iced::{Alignment, ContentFit, Element, Fill};
use lucide_icons::Icon;

use crate::api::model::{Access, Playlist, Track};
use crate::app::{App, List, Message, Popup};
use crate::art::Size;
use crate::player::Phase;
use crate::theme::{
    self, ACCENT, FAINT, LIKED, MUTED, TEXT, icon, icon_button, label, line, scrolled, sides,
    strong,
};

pub fn time(seconds: f64) -> String {
    let total = seconds.max(0.0) as u64;
    match total / 3600 {
        0 => format!("{}:{:02}", total / 60, total % 60),
        hours => format!("{hours}:{:02}:{:02}", total / 60 % 60, total % 60),
    }
}

pub fn count(number: u64, thing: &str) -> String {
    format!(
        "{} {thing}{}",
        short(number),
        if number == 1 { "" } else { "s" }
    )
}

pub fn short(number: u64) -> String {
    match number {
        0..1000 => number.to_string(),
        1000..1_000_000 => format!("{:.1}K", number as f64 / 1e3).replace(".0K", "K"),
        _ => format!("{:.1}M", number as f64 / 1e6).replace(".0M", "M"),
    }
}

pub fn cover<'a>(app: &App, url: Option<&str>, edge: f32, radius: f32) -> Element<'a, Message> {
    let art = app
        .gallery
        .get(url, Size::Small)
        .or_else(|| app.gallery.get(url, Size::Large));
    match art {
        Some(art) => image(art.cover.clone())
            .width(edge)
            .height(edge)
            .content_fit(ContentFit::Cover)
            .border_radius(radius)
            .into(),
        None => container(icon(Icon::Music, edge * 0.36, FAINT))
            .center(edge)
            .style(move |_| theme::filled(theme::white(0.06), radius))
            .into(),
    }
}

pub fn heart<'a>(app: &App, track: &Track, size: f32) -> Option<Element<'a, Message>> {
    if track.is_local() || app.user().is_none() {
        return None;
    }
    let liked = app.liked.contains(&track.urn);
    Some(
        icon_button(Icon::Heart, size, if liked { LIKED } else { FAINT })
            .on_press(Message::Like(track.clone()))
            .into(),
    )
}

pub fn main_button<'a>(text: &'a str, message: Message) -> Element<'a, Message> {
    button(label(text, 13.0, iced::Color::WHITE).font(theme::MEDIUM))
        .on_press(message)
        .padding(sides(8.0, 15.0))
        .style(|_, status| theme::primary(status))
        .into()
}

pub fn plain_button<'a>(text: &'a str, message: Message) -> Element<'a, Message> {
    button(label(text, 13.0, TEXT))
        .on_press(message)
        .padding(sides(7.0, 14.0))
        .style(|_, status| theme::framed(status))
        .into()
}

/// Rows of a track list; clicking one plays the list from there.
pub fn tracks<'a>(app: &'a App, list: List, within: Option<&'a Playlist>) -> Element<'a, Message> {
    let rows = app.list(&list).iter().enumerate().map(|(index, track)| {
        track_row(
            app,
            track,
            Message::Play(list.clone(), index),
            Some(Popup::Track(track.clone(), within.cloned())),
        )
    });
    Column::with_children(rows).spacing(1).into()
}

pub fn track_row<'a>(
    app: &'a App,
    track: &'a Track,
    play: Message,
    menu: Option<Popup>,
) -> Element<'a, Message> {
    let current = app.player.phase != Phase::Idle && app.player.is_current(&track.urn);
    let blocked = track.is_blocked();
    let color = match (current, blocked) {
        (true, _) => ACCENT,
        (_, true) => FAINT,
        _ => TEXT,
    };
    let note = match track.access {
        Access::Blocked => Some("Only on SoundCloud"),
        Access::Preview => Some("Preview"),
        Access::Playable => None,
    };
    let content = row![
        cover(app, track.artwork(), 42.0, 5.0),
        column![
            line(track.title.as_str(), 13.5, color),
            line(track.artist(), 12.0, MUTED)
        ]
        .spacing(3)
        .width(Fill),
        note.map(|note| {
            container(label(note, 10.5, MUTED))
                .padding(sides(2.0, 6.0))
                .style(|_| theme::filled(theme::white(0.07), 4.0))
        }),
        container(line(
            track.genre.as_deref().unwrap_or_default(),
            12.0,
            FAINT
        ))
        .width(110),
        heart(app, track, 14.0),
        container(label(time(track.duration as f64 / 1000.0), 12.0, MUTED)).align_right(46),
        menu.map(|menu| icon_button(Icon::Ellipsis, 15.0, MUTED).on_press(Message::Popup(menu))),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    button(content)
        .on_press(play)
        .padding(sides(6.0, 8.0))
        .width(Fill)
        .style(move |_, status| {
            let mut style = theme::ghost(status, 8.0);
            if current {
                style.background = Some(theme::white(0.06).into());
            }
            style
        })
        .into()
}

/// A cover with a title below, for the Discover page.
pub fn tile<'a>(app: &'a App, track: &'a Track, play: Message) -> Element<'a, Message> {
    let current = app.player.phase != Phase::Idle && app.player.is_current(&track.urn);
    button(
        column![
            cover(app, track.artwork(), 146.0, 9.0),
            column![
                line(
                    track.title.as_str(),
                    13.0,
                    if current { ACCENT } else { TEXT }
                ),
                line(track.artist(), 12.0, MUTED),
            ]
            .spacing(3),
        ]
        .spacing(9)
        .width(146),
    )
    .on_press(play)
    .padding(8)
    .style(|_, status| theme::ghost(status, 12.0))
    .into()
}

pub fn track_menu<'a>(
    app: &'a App,
    track: &'a Track,
    within: Option<&'a Playlist>,
) -> Element<'a, Message> {
    let item = |glyph, text: &'a str, message| {
        button(
            row![icon(glyph, 14.0, MUTED), line(text, 13.0, TEXT)]
                .spacing(10)
                .align_y(Alignment::Center),
        )
        .on_press(message)
        .padding(sides(8.0, 8.0))
        .width(Fill)
        .style(|_, status| theme::ghost(status, 6.0))
    };
    let mut menu = column![
        row![
            cover(app, track.artwork(), 44.0, 6.0),
            column![
                line(track.title.as_str(), 14.0, TEXT),
                line(track.artist(), 12.0, MUTED)
            ]
            .spacing(3),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
        space().height(6),
        item(
            Icon::ListVideo,
            "Play next",
            Message::PlayNext(track.clone())
        ),
    ]
    .spacing(2);
    if track.is_local() {
        return menu.into();
    }
    if !track.permalink_url.is_empty() {
        menu = menu.push(item(
            Icon::ExternalLink,
            "Open on SoundCloud",
            Message::OpenLink(track.permalink_url.clone()),
        ));
        if track.downloadable {
            let text = "Download offered by the artist";
            menu = menu.push(item(
                Icon::Download,
                text,
                Message::OpenLink(track.permalink_url.clone()),
            ));
        }
    }
    if let Some(playlist) = within {
        let message = Message::SetInPlaylist(playlist.clone(), track.clone(), false);
        menu = menu.push(item(Icon::X, "Remove from this playlist", message));
    }
    if app.user().is_none() {
        return menu.into();
    }
    let playlists = app
        .playlists
        .ready()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|playlist| {
            item(
                Icon::ListPlus,
                &playlist.title,
                Message::SetInPlaylist(playlist.clone(), track.clone(), true),
            )
            .into()
        });
    menu.push(space().height(6))
        .push(strong("Add to playlist", 13.0))
        .push(new_playlist(app, Some(track.clone())))
        .push(
            container(scrolled(Column::with_children(playlists)).height(iced::Shrink))
                .max_height(190),
        )
        .into()
}

pub fn new_playlist(app: &App, track: Option<Track>) -> Element<'_, Message> {
    let create = Message::CreatePlaylist(track);
    row![
        text_input("New private playlist", &app.playlist_name)
            .on_input(Message::PlaylistName)
            .on_submit(create.clone())
            .size(13)
            .padding(8)
            .style(theme::field),
        button(label("Create", 13.0, TEXT))
            .on_press_maybe((!app.playlist_name.trim().is_empty()).then_some(create))
            .padding(sides(8.0, 13.0))
            .style(|_, status| theme::framed(status)),
    ]
    .spacing(8)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_well() {
        assert_eq!(time(65.9), "1:05");
        assert_eq!(time(3725.0), "1:02:05");
        assert_eq!(time(-1.0), "0:00");
        assert_eq!(short(999), "999");
        assert_eq!(short(2000), "2K");
        assert_eq!(short(1_250_000), "1.2M");
        assert_eq!(count(1, "track"), "1 track");
    }
}
