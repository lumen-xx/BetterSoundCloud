//! Tracks, covers and small pieces that several pages share.

use iced::widget::{
    Column, Row, button, column, container, image, keyed, mouse_area, row, space, stack, text_input,
};
use iced::{Alignment, ContentFit, Element, Fill};
use lucide_icons::Icon;

use super::ROW;
use crate::api::model::{Access, Playlist, Track};
use crate::app::{App, List, Message, Page, Popup};
use crate::art::Size;
use crate::player::Phase;
use crate::theme::{self, FAINT, MUTED, TEXT, icon, icon_button, label, line, scrolled, sides};
use crate::widgets::controls::{dancing, heart_shape, play_overlay};
use crate::widgets::drag::draggable;
use crate::widgets::fitted::shortened;

pub const TILE: f32 = 158.0;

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

/// A cover that shows a play button under the mouse, or that it is playing.
fn playable<'a>(
    app: &App,
    url: Option<&str>,
    edge: f32,
    radius: f32,
    current: bool,
    play: Option<Message>,
) -> Element<'a, Message> {
    let picture = cover(app, url, edge, radius);
    let shade = move |alpha| move |_: &iced::Theme| theme::filled(theme::black(alpha), radius);
    let content: Element<'_, Message> = if current {
        let moving = app.player.phase == Phase::Playing;
        let bars = dancing(moving, (edge * 0.5).min(54.0));
        stack![picture, container(bars).center(edge).style(shade(0.55))].into()
    } else {
        stack![picture, play_overlay(edge, radius)].into()
    };
    // The cover plays the song; what is around it opens its page.
    match play {
        Some(play) => button(content)
            .on_press(play)
            .padding(0)
            .style(|_, _| button::Style::default())
            .into(),
        None => content,
    }
}

pub fn heart<'a>(app: &App, track: &Track, size: f32) -> Option<Element<'a, Message>> {
    if track.is_local() || app.user().is_none() {
        return None;
    }
    let liked = app.liked.contains(&track.urn);
    Some(
        button(container(heart_shape(size, liked, super::accent(app))).center(Fill))
            .width(size + 14.0)
            .height(size + 14.0)
            .padding(0)
            .style(|_, status| theme::ghost(status, 8.0))
            .on_press(Message::Like(track.clone()))
            .into(),
    )
}

pub fn main_button<'a>(text: &'a str, message: Message) -> Element<'a, Message> {
    button(label(text, 13.0, theme::ON_ACCENT).font(theme::MEDIUM))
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

/// The songs of a list; a click on a cover plays the list from there.
pub fn tracks<'a>(app: &'a App, list: List, within: Option<&'a Playlist>) -> Element<'a, Message> {
    let songs = app.list(&list);
    let found = app.matches(&list);
    if found.is_empty() && !app.filter.is_empty() {
        return super::notice(
            Icon::Search,
            "No song found",
            "Try fewer letters, or another word from the title or artist.",
        );
    }
    let near = app.rows_near(found.len());
    let gap = |rows: usize| space().height(rows as f32 * ROW);
    let above = gap(near.start);
    let below = gap(found.len() - near.end);
    let rows = found[near].iter().map(|&index| {
        let track = &songs[index];
        let menu = Popup::Track(track.clone(), within.cloned());
        let play = Message::Play(list.clone(), index);
        let row = track_row(app, track, play, menu);
        (index, container(row).height(ROW).into())
    });
    // Only these rows exist, so long lists stay quick.
    column![above, keyed::Column::with_children(rows), below].into()
}

pub fn track_row<'a>(
    app: &'a App,
    track: &'a Track,
    play: Message,
    menu: Popup,
) -> Element<'a, Message> {
    let current = app.player.phase != Phase::Idle && app.player.is_current(&track.urn);
    let blocked = track.is_blocked();
    let color = match (current, blocked) {
        (true, _) => super::accent(app),
        (_, true) => FAINT,
        _ => TEXT,
    };
    let note = match track.access {
        Access::Blocked => Some("Only on SoundCloud"),
        Access::Preview => Some("Preview"),
        Access::Playable => None,
    };
    let beside = super::queue::openness(app) * super::queue::WIDTH;
    let roomy = app.size.width - beside > 840.0;
    let content = row![
        playable(app, track.artwork(), 44.0, 4.0, current, Some(play.clone())),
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
        roomy.then(|| {
            let genre = track.genre.as_deref().unwrap_or_default();
            container(line(genre, 12.0, FAINT)).width(110)
        }),
        heart(app, track, 14.0),
        container(label(time(track.duration as f64 / 1000.0), 12.0, MUTED)).align_right(46),
        icon_button(Icon::Ellipsis, 15.0, MUTED).on_press(Message::Popup(menu.clone())),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    let chosen = app.menu_is_for(track, false);
    let row = button(content)
        .on_press(open(track, play))
        .padding(sides(6.0, 8.0))
        .width(Fill)
        .style(move |_, status| {
            let mut style = theme::ghost(kept(chosen, status), 8.0);
            if current && !chosen {
                style.background = Some(theme::white(0.06).into());
            }
            style
        });
    let row = mouse_area(row).on_right_press(Message::Popup(menu));
    to_queue(row, track)
}

/// A song stays lit while its menu is open.
pub fn kept(chosen: bool, status: button::Status) -> button::Status {
    match chosen {
        true => button::Status::Hovered,
        false => status,
    }
}

/// What a click beside the cover does. Files on this computer have no page, so they play.
fn open(track: &Track, play: Message) -> Message {
    match track.is_local() {
        true => play,
        false => Message::OpenSong(track.clone()),
    }
}

/// Lets a song be dragged into the queue.
fn to_queue<'a>(
    content: impl Into<Element<'a, Message>>,
    track: &'a Track,
) -> Element<'a, Message> {
    let start = |at| Message::Drag(track.clone(), None, at);
    draggable(content, start, Message::Dropped).into()
}

/// Opens the song's menu on a right click.
pub fn with_menu<'a>(
    content: impl Into<Element<'a, Message>>,
    track: &Track,
) -> Element<'a, Message> {
    mouse_area(content)
        .on_right_press(Message::Popup(Popup::Track(track.clone(), None)))
        .into()
}

/// How a cover with a title is marked.
#[derive(Default)]
struct Marks {
    current: bool,
    /// Its menu is open.
    chosen: bool,
}

/// A cover with a title below.
fn card<'a>(
    app: &'a App,
    url: Option<&'a str>,
    title: &'a str,
    detail: String,
    marks: Marks,
    play: Option<Message>,
    message: Message,
) -> Element<'a, Message> {
    let color = if marks.current {
        super::accent(app)
    } else {
        TEXT
    };
    let content = column![
        playable(app, url, TILE, 6.0, marks.current, play),
        column![
            shortened(title.to_owned(), 13.5, color, theme::BOLD),
            line(detail, 12.5, MUTED),
        ]
        .spacing(3),
    ]
    .spacing(10)
    .width(TILE);
    button(content)
        .on_press(message)
        .padding(8)
        .style(move |_, _| match marks.chosen {
            true => theme::ghost(button::Status::Hovered, 10.0),
            false => button::Style::default(),
        })
        .into()
}

pub fn tile<'a>(app: &'a App, track: &'a Track, play: Message) -> Element<'a, Message> {
    let current = app.player.phase != Phase::Idle && app.player.is_current(&track.urn);
    let artist = track.artist().to_owned();
    let marks = Marks {
        current,
        chosen: app.menu_is_for(track, false),
    };
    let card = card(
        app,
        track.artwork(),
        &track.title,
        artist,
        marks,
        Some(play.clone()),
        open(track, play),
    );
    to_queue(with_menu(card, track), track)
}

pub fn playlist_tile<'a>(app: &'a App, playlist: &'a Playlist) -> Element<'a, Message> {
    card(
        app,
        playlist.artwork_url.as_deref(),
        &playlist.title,
        count(playlist.track_count, "track"),
        Marks::default(),
        None,
        Message::Go(Page::Playlist(playlist.urn.clone())),
    )
}

/// A playlist or album of someone else.
pub fn found_tile<'a>(app: &'a App, playlist: &'a Playlist) -> Element<'a, Message> {
    card(
        app,
        playlist.artwork_url.as_deref(),
        &playlist.title,
        playlist.user.username.clone(),
        Marks::default(),
        None,
        Message::Go(Page::Playlist(playlist.urn.clone())),
    )
}

/// Empty shapes where songs will be.
pub fn waiting_tiles<'a>() -> Element<'a, Message> {
    let block = |width: f32, height: f32, radius: f32| {
        container(space().width(width).height(height))
            .style(move |_| theme::filled(theme::white(0.05), radius))
    };
    let tiles = (0..8).map(|_| {
        column![
            block(TILE, TILE, 6.0),
            block(TILE * 0.8, 11.0, 4.0),
            block(TILE * 0.5, 10.0, 4.0)
        ]
        .spacing(9)
        .padding(8)
        .into()
    });
    container(Row::with_children(tiles).spacing(8))
        .width(Fill)
        .clip(true)
        .into()
}

pub fn waiting_rows<'a>() -> Element<'a, Message> {
    let block = |width: f32, height: f32, alpha: f32| {
        container(space().width(width).height(height))
            .style(move |_| theme::filled(theme::white(alpha), 4.0))
    };
    let rows = (0..9u16).map(|index| {
        let alpha = 0.06 - f32::from(index) * 0.006;
        let width = 150.0 + f32::from(index * 37 % 90);
        row![
            block(44.0, 44.0, alpha),
            column![block(width, 11.0, alpha), block(width * 0.6, 10.0, alpha)].spacing(9)
        ]
        .spacing(12)
        .padding(sides(6.0, 8.0))
        .align_y(Alignment::Center)
        .into()
    });
    Column::with_children(rows).spacing(1).into()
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
        .padding(sides(7.0, 9.0))
        .width(Fill)
        .style(|_, status| theme::ghost(status, 6.0))
    };
    if app.menu_playlists {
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
        return column![
            item(
                Icon::ChevronLeft,
                "Add to playlist",
                Message::MenuPlaylists(false)
            ),
            container(new_playlist(app, Some(track.clone()))).padding(sides(4.0, 4.0)),
            scrolled(Column::with_children(playlists)).height(iced::Shrink),
        ]
        .into();
    }
    let mut menu = column![item(
        Icon::ListVideo,
        "Play next",
        Message::PlayNext(track.clone())
    )];
    if track.is_local() {
        return menu.into();
    }
    if app.page != Page::Song(track.urn.clone()) {
        let open = Message::OpenSong(track.clone());
        menu = menu.push(item(Icon::Info, "Info and comments", open));
    }
    if app.user().is_some() {
        let liked = app.liked.contains(&track.urn);
        menu = menu
            .push(item(
                Icon::ListPlus,
                "Add to playlist…",
                Message::MenuPlaylists(true),
            ))
            .push(item(
                Icon::Heart,
                if liked { "Remove from Likes" } else { "Like" },
                Message::Like(track.clone()),
            ));
    }
    if let Some(playlist) = within {
        let message = Message::SetInPlaylist(playlist.clone(), track.clone(), false);
        menu = menu.push(item(Icon::X, "Remove from this playlist", message));
    }
    if !track.permalink_url.is_empty() {
        let open = Message::OpenLink(track.permalink_url.clone());
        if track.downloadable {
            menu = menu.push(item(
                Icon::Download,
                "Download from the artist",
                open.clone(),
            ));
        }
        menu = menu.push(item(Icon::ExternalLink, "Open on SoundCloud", open));
    }
    menu.into()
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
