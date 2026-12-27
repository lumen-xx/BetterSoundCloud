use iced::widget::{
    Column, Row, button, canvas, column, container, image, row, scrollable, sensor, space, stack,
    text_input,
};
use iced::{Alignment, ContentFit, Element, Fill, Rectangle, Renderer, Theme, mouse};
use lucide_icons::Icon;

use super::{notice, padded, rows};
use crate::api::auth::REDIRECT_URI;
use crate::api::model::{Playlist, Waiting};
use crate::app::{App, Find, List, Message, Page, Popup, Remote, Session, Syncing};
use crate::art::Size;
use crate::store::{Accent, Backdrop, Equalizer, Palette};
use crate::theme::{self, FAINT, MUTED, TEXT, icon, icon_button, label, sides, strong};
use crate::updater;
use crate::widgets::backdrop::Scenery;
use crate::widgets::controls;

const API_KEYS: &str = "https://soundcloud.com/you/apps";
const SERVER_OWNER: &str = "https://github.com/zxcloli666/SoundCloud-Desktop";

pub fn view(app: &App) -> Element<'_, Message> {
    let connected = app.user().is_some();
    match &app.page {
        Page::Settings => settings(app),
        Page::Downloads => downloads(app),
        _ if !connected => connect(app),
        Page::Likes => likes(app),
        Page::Discover => discover(app),
        Page::Library => library(app),
        Page::Playlists => playlists(app),
        Page::Recent => recent(app),
        Page::Search => search(app),
        Page::Playlist(urn) => playlist(app, urn),
        Page::Song(urn) => super::song::view(app, urn),
        Page::Profile => profile(app),
    }
}

/// Loading and error states of anything that comes from SoundCloud.
fn remote<'a, T>(
    value: &'a Remote<T>,
    empty: impl Fn(&T) -> bool,
    nothing: (&'a str, &'a str),
    show: impl FnOnce(&'a T) -> Element<'a, Message>,
) -> Element<'a, Message> {
    match value {
        Remote::Idle | Remote::Loading => rows::waiting_rows(),
        Remote::Failed(reason) => column![
            notice(Icon::CircleAlert, "That didn't work", reason),
            container(rows::plain_button("Try again", Message::Refresh)).center_x(Fill),
        ]
        .into(),
        Remote::Ready(value) if empty(value) => notice(Icon::Music, nothing.0, nothing.1),
        Remote::Ready(value) => show(value),
    }
}

fn connect(app: &App) -> Element<'_, Message> {
    let waiting = |glyph, title, detail, button| {
        container(column![
            notice(glyph, title, detail),
            container(button).center_x(Fill)
        ])
        .center_y(Fill)
        .into()
    };
    match &app.session {
        Session::Connecting => {
            return waiting(
                Icon::Globe,
                "Connecting to SoundCloud…",
                "If a browser window opened, finish signing in there and come back.",
                rows::plain_button("Cancel", Message::CancelConnect),
            );
        }
        Session::Unreachable(reason) => {
            return waiting(
                Icon::WifiOff,
                "SoundCloud can't be reached",
                reason.as_str(),
                rows::plain_button("Try again", Message::Reconnect),
            );
        }
        _ => {}
    }
    let wide = |button| container(button).center_x(Fill);
    let mut card = column![
        container(icon(Icon::Heart, 26.0, theme::ON_ACCENT))
            .center(64)
            .style(|_| theme::badge(18.0)),
        column![
            strong("Your SoundCloud, right here", 25.0),
            label("Likes, playlists, search and new music.", 14.0, MUTED),
        ]
        .spacing(7)
        .align_x(Alignment::Center),
        rows::main_button("Sign in with SoundCloud", Message::SignIn),
        container(
            column![
                strong("Good to know", 12.5),
                label(
                    "You enter your password on soundcloud.com, never in this app. The sign-in then runs through the servers of SoundCloud Desktop, an open source project by zxcloli666. They can use your account while you are connected, and they see what you play here.",
                    12.5,
                    MUTED
                )
                .line_height(1.5),
                button(label("About that project", 12.5, TEXT))
                    .on_press(Message::OpenLink(SERVER_OWNER.into()))
                    .padding(0)
                    .style(|_, _| button::Style::default()),
            ]
            .spacing(6)
        )
        .padding(16)
        .width(Fill)
        .style(theme::card),
    ]
    .spacing(22)
    .align_x(Alignment::Center)
    .max_width(470);
    if app.key_form {
        let field = |hint, value, message: fn(String) -> Message, secure| {
            text_input(hint, value)
                .on_input(message)
                .on_submit(Message::Connect)
                .secure(secure)
                .size(14)
                .padding(11)
                .style(theme::field)
        };
        let credentials = &app.credentials;
        card = card.push(
            column![
                label(
                    "1.  Create an app on SoundCloud. This needs Artist Pro.",
                    13.0,
                    MUTED
                ),
                label(
                    format!("2.  Set its redirect URI to {REDIRECT_URI}"),
                    13.0,
                    MUTED
                ),
                label(
                    "3.  Paste its keys. They stay in your system keychain.",
                    13.0,
                    MUTED
                ),
                field(
                    "Client ID",
                    &credentials.client_id,
                    Message::ClientId,
                    false
                ),
                field(
                    "Client secret",
                    &credentials.client_secret,
                    Message::ClientSecret,
                    true
                ),
                row![
                    rows::plain_button(
                        "Open my SoundCloud apps",
                        Message::OpenLink(API_KEYS.into())
                    ),
                    space::horizontal(),
                    rows::main_button("Connect", Message::Connect),
                ],
            ]
            .spacing(11),
        );
    } else {
        card = card.push(wide(rows::plain_button(
            "Use my own API key instead",
            Message::KeyForm,
        )));
    }
    padded(
        app,
        container(card).center_x(Fill).padding(sides(24.0, 0.0)),
    )
}

// Pieces the pages are made of

/// The top of a page about one list of songs.
fn header<'a>(
    picture: Element<'a, Message>,
    kind: impl iced::widget::text::IntoFragment<'a>,
    title: &'a str,
    detail: String,
    tools: Option<Row<'a, Message>>,
) -> Element<'a, Message> {
    row![
        picture,
        column![
            label(kind, 12.5, MUTED).font(theme::MEDIUM),
            strong(title, 34.0),
            label(detail, 13.0, MUTED),
            space().height(6),
            tools.map(|tools| tools.align_y(Alignment::Center)),
        ]
        .spacing(5)
        .width(Fill),
    ]
    .spacing(24)
    .align_y(Alignment::Center)
    .into()
}

fn badge<'a>(glyph: Icon) -> Element<'a, Message> {
    container(icon(glyph, 46.0, theme::ON_ACCENT))
        .center(140)
        .style(|_| theme::badge(8.0))
        .into()
}

fn play_buttons<'a>(list: List) -> Row<'a, Message> {
    row![
        rows::main_button("Play", Message::PlayAll(list.clone(), false)),
        rows::plain_button("Shuffle", Message::PlayAll(list, true)),
    ]
    .spacing(8)
}

/// Searches the songs of the open list while typing.
fn filter<'a>(app: &'a App, hint: &'a str) -> Element<'a, Message> {
    let field = text_input(hint, &app.filter)
        .id(iced::widget::Id::new(crate::app::FILTER))
        .on_input(Message::Filter)
        .size(13)
        .padding(iced::Padding {
            top: 7.0,
            right: 32.0,
            bottom: 7.0,
            left: 32.0,
        })
        .style(|theme, status| {
            let mut style = theme::field(theme, status);
            style.border.radius = 100.0.into();
            style
        });
    let clear = (!app.filter.is_empty())
        .then(|| icon_button(Icon::X, 12.0, MUTED).on_press(Message::Filter(String::new())));
    let marks = row![icon(Icon::Search, 14.0, MUTED), space::horizontal(), clear]
        .align_y(Alignment::Center);
    let marks = container(marks)
        .padding(iced::Padding {
            left: 11.0,
            right: 4.0,
            ..iced::Padding::ZERO
        })
        .center_y(Fill);
    container(stack![field, marks]).max_width(240).into()
}

fn nothing_found<'a>() -> Element<'a, Message> {
    notice(
        Icon::Search,
        "Nothing found",
        "Try fewer letters, or another word from the name.",
    )
}

/// Loads the next songs shortly before the end of the list comes into view.
pub fn more<'a>(
    app: &'a App,
    next: Option<&'a String>,
    message: Message,
) -> Option<Element<'a, Message>> {
    let next = next?;
    let content: Element<'_, Message> = if app.more_failed {
        rows::plain_button("Try again", message)
    } else {
        sensor(label("Loading more…", 13.0, MUTED))
            .key_ref(next.as_str())
            .anticipate(900)
            .on_show(move |_| message.clone())
            .into()
    };
    Some(container(content).center_x(Fill).padding(14).into())
}

/// A row of covers with arrows; `slot` tells the shelves of a page apart.
pub fn shelf<'a>(
    slot: usize,
    title: &'a str,
    all: Option<Page>,
    shuffle: Option<List>,
    tiles: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    let arrow = |glyph, by| icon_button(glyph, 16.0, MUTED).on_press(Message::Slide(slot, by));
    let heading = row![
        container(strong(title, 20.0).wrapping(iced::widget::text::Wrapping::None))
            .width(Fill)
            .clip(true),
        all.map(|page| {
            button(label("Show all", 12.5, MUTED).font(theme::MEDIUM))
                .on_press(Message::Go(page))
                .padding(sides(6.0, 10.0))
                .style(|_, status| theme::ghost(status, 100.0))
        }),
        shuffle.filter(|_| tiles.len() > 1).map(|list| {
            icon_button(Icon::Shuffle, 14.0, MUTED).on_press(Message::PlayAll(list, true))
        }),
        (tiles.len() > 3).then(|| {
            row![
                arrow(Icon::ChevronLeft, -1.0),
                arrow(Icon::ChevronRight, 1.0)
            ]
        }),
    ]
    .spacing(4)
    .align_y(Alignment::Center)
    .padding(sides(0.0, 8.0));
    // Room above, so a lifted cover isn't cut off.
    let tiles = scrollable(
        Row::with_children(tiles)
            .spacing(8)
            .padding(iced::Padding::ZERO.top(6.0).bottom(8.0)),
    )
    .id(iced::widget::Id::from(shelf_id(slot)))
    .direction(scrollable::Direction::Horizontal(
        scrollable::Scrollbar::new().width(0).scroller_width(0),
    ))
    .width(Fill);
    column![heading, tiles].spacing(4).into()
}

pub fn shelf_id(slot: usize) -> String {
    format!("shelf-{slot}")
}

fn title<'a>(text: impl iced::widget::text::IntoFragment<'a>) -> Element<'a, Message> {
    container(strong(text, 30.0))
        .padding(sides(0.0, 8.0))
        .into()
}

// Pages

fn discover(app: &App) -> Element<'_, Message> {
    let shelves = app.shelves.iter().enumerate().filter_map(|(index, entry)| {
        let failed = |reason| -> Element<'_, Message> {
            container(label(reason, 13.0, MUTED))
                .padding(sides(16.0, 8.0))
                .into()
        };
        match &entry.tracks {
            Remote::Ready(tracks) if tracks.is_empty() => None,
            Remote::Ready(tracks) => {
                let tiles = tracks.iter().enumerate().map(|(at, track)| {
                    rows::tile(app, track, Message::Play(List::Shelf(index), at))
                });
                let list = Some(List::Shelf(index));
                Some(shelf(index, &entry.title, None, list, tiles.collect()))
            }
            Remote::Failed(reason) => Some(
                column![
                    container(strong(entry.title.as_str(), 20.0)).padding(sides(0.0, 8.0)),
                    failed(reason.as_str())
                ]
                .into(),
            ),
            _ => Some(
                column![
                    container(strong(entry.title.as_str(), 20.0)).padding(sides(0.0, 8.0)),
                    rows::waiting_tiles()
                ]
                .spacing(10)
                .into(),
            ),
        }
    });
    let shelves: Vec<Element<'_, Message>> = match app.shelves.is_empty() {
        true => vec![rows::waiting_tiles(), rows::waiting_tiles()],
        false => shelves.collect(),
    };
    padded(
        app,
        column![
            title("Discover"),
            Column::with_children(shelves).spacing(26)
        ]
        .spacing(20),
    )
}

fn library(app: &App) -> Element<'_, Message> {
    let songs = |slot, name, page, list: List| {
        let songs = app.list(&list);
        let tiles: Vec<_> = app
            .matches(&list)
            .into_iter()
            .take(20)
            .map(|at| rows::tile(app, &songs[at], Message::Play(list.clone(), at)))
            .collect();
        (!tiles.is_empty()).then(|| shelf(slot, name, Some(page), None, tiles))
    };
    let playlists = app.playlists.ready().into_iter().flatten();
    let playlists: Vec<_> = app
        .found(playlists, |playlist| {
            [&playlist.title, &playlist.user.username]
        })
        .into_iter()
        .map(|playlist| rows::playlist_tile(app, playlist))
        .collect();
    let shelves: Vec<Element<'_, Message>> = [
        songs(0, "Recently played", Page::Recent, List::Recent),
        (!playlists.is_empty())
            .then(|| shelf(1, "Your playlists", Some(Page::Playlists), None, playlists)),
        songs(2, "Songs you like", Page::Likes, List::Likes),
        songs(3, "On this computer", Page::Downloads, List::Downloads),
    ]
    .into_iter()
    .flatten()
    .collect();
    let loading = [&app.likes, &app.recent]
        .iter()
        .any(|list| matches!(list, Remote::Loading));
    let content: Element<'_, Message> = match (shelves.is_empty(), loading) {
        (true, true) => rows::waiting_tiles(),
        (true, false) if !app.filter.is_empty() => nothing_found(),
        (true, false) => notice(
            Icon::Library,
            "Your library is empty",
            "Songs you like, playlists and imported files show up here.",
        ),
        _ => Column::with_children(shelves).spacing(26).into(),
    };
    let top = row![
        title("Library"),
        space::horizontal(),
        filter(app, "Search your library"),
    ]
    .align_y(Alignment::Center);
    padded(app, column![top, content].spacing(20))
}

fn likes(app: &App) -> Element<'_, Message> {
    let count = app.user().map_or(0, |user| {
        user.public_favorites_count
            .max(app.list(&List::Likes).len() as u64)
    });
    let list = remote(
        &app.likes,
        Vec::is_empty,
        (
            "No liked songs yet",
            "Songs you like on SoundCloud show up here.",
        ),
        |_| {
            column![
                rows::tracks(app, List::Likes, None),
                more(app, app.likes_next.as_ref(), Message::MoreLikes)
            ]
            .into()
        },
    );
    let header = header(
        badge(Icon::Heart),
        "Your collection",
        "Liked songs",
        rows::count(count, "song"),
        Some(
            play_buttons(List::Likes)
                .push(space::horizontal())
                .push(filter(app, "Search your likes")),
        ),
    );
    padded(app, column![header, list].spacing(26))
}

fn recent(app: &App) -> Element<'_, Message> {
    let list = remote(
        &app.recent,
        Vec::is_empty,
        ("Nothing played yet", "Songs you listen to show up here."),
        |_| rows::tracks(app, List::Recent, None),
    );
    let header = header(
        badge(Icon::History),
        "Your collection",
        "Recently played",
        rows::count(app.list(&List::Recent).len() as u64, "song"),
        Some(
            play_buttons(List::Recent)
                .push(space::horizontal())
                .push(filter(app, "Search these songs")),
        ),
    );
    padded(app, column![header, list].spacing(26))
}

fn playlists(app: &App) -> Element<'_, Message> {
    let grid = remote(
        &app.playlists,
        Vec::is_empty,
        (
            "No playlists yet",
            "Create one above, or add a song to a new one from its menu.",
        ),
        |playlists| {
            let found = app.found(playlists, |playlist| {
                [&playlist.title, &playlist.user.username]
            });
            if found.is_empty() {
                return nothing_found();
            }
            let tiles = found
                .into_iter()
                .map(|playlist| rows::playlist_tile(app, playlist));
            Row::with_children(tiles)
                .spacing(8)
                .wrap()
                .vertical_spacing(14)
                .into()
        },
    );
    let top = row![
        title("Playlists"),
        space::horizontal(),
        filter(app, "Search playlists and albums"),
        container(rows::new_playlist(app, None)).max_width(300),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    padded(app, column![top, grid].spacing(20))
}

fn search(app: &App) -> Element<'_, Message> {
    let tab = |find: Find| {
        let selected = app.find == find;
        let color = if selected { TEXT } else { MUTED };
        button(label(format!("{find:?}"), 13.0, color))
            .on_press(Message::Find(find))
            .padding(sides(6.0, 12.0))
            .style(move |_, status| theme::row_button(status, selected))
    };
    let tabs = row![tab(Find::Songs), tab(Find::Playlists), tab(Find::Albums)].spacing(4);
    let songs = || {
        remote(
            &app.results,
            Vec::is_empty,
            (
                "No songs found",
                "Try another spelling, or paste a link to a track.",
            ),
            |_| {
                column![
                    rows::tracks(app, List::Results, None),
                    more(app, app.results_next.as_ref(), Message::MoreResults)
                ]
                .into()
            },
        )
    };
    let playlists = |albums: bool, nothing| {
        let wanted = move |playlist: &&Playlist| playlist.is_album() == albums;
        remote(
            &app.found,
            move |found: &Vec<Playlist>| !found.iter().any(|playlist| wanted(&playlist)),
            (nothing, "Try another spelling."),
            move |found| {
                let tiles = found.iter().filter(wanted);
                let tiles = tiles.map(|playlist| rows::found_tile(app, playlist));
                Row::with_children(tiles)
                    .spacing(8)
                    .wrap()
                    .vertical_spacing(14)
                    .into()
            },
        )
    };
    let list = match app.find {
        Find::Songs => songs(),
        Find::Playlists => playlists(false, "No playlists found"),
        Find::Albums => playlists(true, "No albums found"),
    };
    let head = column![title(format!("“{}”", app.searched)), tabs].spacing(12);
    padded(app, column![head, list].spacing(18))
}

fn downloads(app: &App) -> Element<'_, Message> {
    let empty = app.downloads.is_empty();
    let zone = button(
        stack![
            canvas(Dashes).width(Fill).height(Fill),
            container(
                column![
                    icon(Icon::Upload, 24.0, theme::accent()),
                    strong("Drop music here", 15.0),
                    label(
                        "MP3, M4A, FLAC, OGG or WAV — or click to choose files",
                        12.5,
                        MUTED
                    ),
                ]
                .spacing(8)
                .align_x(Alignment::Center),
            )
            .center(Fill),
        ]
        .height(if empty { 220 } else { 118 }),
    )
    .on_press(Message::Import)
    .padding(0)
    .width(Fill)
    .style(|_, status| theme::ghost(status, 12.0));
    let hint = "When an artist offers a download, the song's menu opens it on SoundCloud. Drop the file here to keep it in your library.";
    let tools = if empty {
        Row::new()
    } else {
        play_buttons(List::Downloads)
    }
    .push(icon_button(Icon::FolderOpen, 16.0, MUTED).on_press(Message::OpenFolder))
    .push((!empty).then(space::horizontal))
    .push((!empty).then(|| filter(app, "Search downloads")));
    let header = header(
        badge(Icon::Download),
        "On this computer",
        "Downloads",
        if empty {
            "No songs yet".into()
        } else {
            rows::count(app.downloads.len() as u64, "song")
        },
        Some(tools),
    );
    padded(
        app,
        column![
            header,
            zone,
            label(hint, 12.0, FAINT),
            rows::tracks(app, List::Downloads, None)
        ]
        .spacing(18),
    )
}

/// The dashed outline of the drop zone.
struct Dashes;

impl<M> canvas::Program<M> for Dashes {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let shape = canvas::Path::rounded_rectangle(
            iced::Point::new(1.0, 1.0),
            iced::Size::new(bounds.width - 2.0, bounds.height - 2.0),
            12.0.into(),
        );
        frame.stroke(
            &shape,
            canvas::Stroke {
                line_dash: canvas::LineDash {
                    segments: &[5.0, 4.0],
                    offset: 0,
                },
                ..canvas::Stroke::default()
                    .with_color(theme::white(0.22))
                    .with_width(1.5)
            },
        );
        vec![frame.into_geometry()]
    }
}

fn playlist<'a>(app: &'a App, urn: &'a str) -> Element<'a, Message> {
    let own = app.playlist(urn).is_some();
    let Some(playlist) = app.any_playlist(urn) else {
        return notice(
            Icon::ListMusic,
            "Playlist not found",
            "It may have been deleted.",
        );
    };
    let list = List::Playlist(urn.to_owned());
    let kind = match (own, playlist.sharing.as_str()) {
        (true, "private") => "Private playlist".to_owned(),
        (true, _) => "Public playlist".to_owned(),
        _ if playlist.is_album() => format!("Album by {}", playlist.user.username),
        _ => format!("Playlist by {}", playlist.user.username),
    };
    let tools = play_buttons(list.clone())
        .push(own.then(|| {
            icon_button(Icon::Pencil, 15.0, MUTED).on_press(Message::Popup(Popup::Rename(
                playlist.clone(),
                playlist.title.clone(),
            )))
        }))
        .push((!playlist.permalink_url.is_empty()).then(|| {
            icon_button(Icon::ExternalLink, 15.0, MUTED)
                .on_press(Message::OpenLink(playlist.permalink_url.clone()))
        }))
        .push(space::horizontal())
        .push(filter(app, "Search this playlist"));
    let header = header(
        rows::cover(app, playlist.artwork_url.as_deref(), 140.0, 8.0),
        kind,
        &playlist.title,
        rows::count(playlist.track_count, "track"),
        Some(tools),
    );
    let nothing = ("This playlist is empty", "Add songs from any song's menu.");
    let content = match app.playlist_tracks.get(urn) {
        Some(tracks) => remote(tracks, Vec::is_empty, nothing, |_| {
            rows::tracks(app, list, own.then_some(playlist))
        }),
        None => rows::waiting_rows(),
    };
    padded(app, column![header, content].spacing(26))
}

fn profile(app: &App) -> Element<'_, Message> {
    let Some(user) = app.user() else {
        return connect(app);
    };
    let picture: Element<'_, Message> =
        match app.gallery.get(user.avatar_url.as_deref(), Size::Large) {
            Some(art) => image(art.cover.clone())
                .width(120)
                .height(120)
                .content_fit(ContentFit::Cover)
                .border_radius(60.0)
                .into(),
            None => container(icon(Icon::User, 44.0, FAINT))
                .center(120)
                .style(|_| theme::filled(theme::white(0.07), 60.0))
                .into(),
        };
    let place: Vec<&str> = [&user.full_name, &user.city, &user.country]
        .into_iter()
        .filter_map(|part| part.as_deref().filter(|part| !part.trim().is_empty()))
        .collect();
    let about = user
        .description
        .as_deref()
        .filter(|text| !text.trim().is_empty());
    let number = |value, name| {
        column![strong(rows::short(value), 18.0), label(name, 12.0, MUTED)].spacing(2)
    };
    let edit = if app.can_edit_profile() {
        Message::Popup(Popup::Profile(user.username.clone()))
    } else {
        Message::OpenLink(user.permalink_url.clone())
    };
    let words = row![
        picture,
        column![
            strong(user.username.as_str(), 34.0),
            (!place.is_empty()).then(|| label(place.join("  ·  "), 13.0, theme::white(0.7))),
            row![
                number(user.followers_count, "Followers"),
                number(user.followings_count, "Following"),
                number(user.track_count, "Tracks"),
                number(user.public_favorites_count, "Likes"),
            ]
            .spacing(28),
        ]
        .spacing(12),
    ]
    .spacing(26)
    .align_y(Alignment::Center);
    // The picture, blurred, behind itself.
    let backdrop: Element<'_, Message> =
        match app.gallery.get(user.avatar_url.as_deref(), Size::Large) {
            Some(art) => image(art.blur.clone())
                .width(Fill)
                .height(Fill)
                .content_fit(ContentFit::Cover)
                .border_radius(14.0)
                .opacity(0.55f32)
                .into(),
            None => space().width(Fill).height(Fill).into(),
        };
    let header = stack![
        backdrop,
        container(words)
            .padding(sides(0.0, 30.0))
            .center_y(Fill)
            .width(Fill)
            .style(|_| theme::filled(theme::black(0.28), 14.0)),
    ]
    .height(200);
    let edit = column![
        row![
            rows::main_button("Edit profile", edit),
            rows::plain_button(
                "Open on SoundCloud",
                Message::OpenLink(user.permalink_url.clone())
            ),
            rows::plain_button("Disconnect", Message::Disconnect),
        ]
        .spacing(8),
        (!app.can_edit_profile()).then(|| {
            label(
                "Editing opens your profile on SoundCloud. Changes show here when you come back.",
                12.0,
                FAINT,
            )
        }),
    ]
    .spacing(9);
    let tracks = remote(
        &app.mine,
        Vec::is_empty,
        (
            "No uploads yet",
            "Tracks you upload to SoundCloud show up here.",
        ),
        |_| rows::tracks(app, List::Mine, None),
    );
    padded(
        app,
        column![
            header,
            about.map(|text| container(label(text, 14.0, MUTED).line_height(1.5)).max_width(620)),
            edit,
            row![
                strong("Your tracks", 20.0),
                space::horizontal(),
                (!app.list(&List::Mine).is_empty()).then(|| filter(app, "Search your tracks")),
            ]
            .align_y(Alignment::Center),
            tracks,
        ]
        .spacing(20),
    )
}

fn palette_detail(palette: Palette) -> &'static str {
    match palette {
        Palette::Song => "Everything follows the cover of the song",
        Palette::Chosen => "Everything has the accent you choose",
        Palette::Mixed => "Your accent, with the song's colours behind the pages",
    }
}

fn palettes(app: &App) -> Element<'_, Message> {
    let choices = Palette::ALL.map(|palette| {
        let selected = app.settings.palette == palette;
        let name = match palette {
            Palette::Song => "From the song",
            Palette::Chosen => "My colour",
            Palette::Mixed => "Mixed",
        };
        button(label(name, 13.0, if selected { TEXT } else { MUTED }))
            .on_press(Message::Palette(palette))
            .padding(sides(6.0, 12.0))
            .style(move |_, status| theme::row_button(status, selected))
            .into()
    });
    Row::with_children(choices).spacing(4).into()
}

fn accents(app: &App) -> Element<'_, Message> {
    let choices = Accent::ALL.map(|accent| {
        let chosen = app.settings.accent == accent;
        let dot = container(space().width(16).height(16))
            .style(move |_| theme::filled(theme::accent_color(accent), 8.0));
        button(dot)
            .on_press(Message::Accent(accent))
            .padding(4)
            .style(move |_, status| {
                let alpha = match status {
                    _ if chosen => 0.95,
                    button::Status::Hovered | button::Status::Pressed => 0.3,
                    _ => 0.0,
                };
                button::Style {
                    border: theme::border(1.5, theme::white(alpha), 12.0),
                    ..button::Style::default()
                }
            })
            .into()
    });
    Row::with_children(choices).spacing(3).into()
}

/// Small pictures of the backgrounds to choose from.
fn backdrops(app: &App) -> Element<'_, Message> {
    let colors = super::backdrop_colors(app);
    let choices = Backdrop::ALL.map(|backdrop| {
        let chosen = app.settings.backdrop == backdrop;
        let picture = container(Scenery::preview(backdrop, colors))
            .width(80)
            .height(56)
            .padding(3)
            .style(move |_| container::Style {
                border: theme::border(2.0, theme::white(if chosen { 1.0 } else { 0.1 }), 10.0),
                ..container::Style::default()
            });
        let name = label(
            format!("{backdrop:?}"),
            12.5,
            if chosen { TEXT } else { MUTED },
        );
        button(column![picture, name].spacing(7).align_x(Alignment::Center))
            .on_press(Message::Backdrop(backdrop))
            .padding(0)
            .style(|_, _| button::Style::default())
            .into()
    });
    Row::with_children(choices)
        .spacing(13)
        .wrap()
        .vertical_spacing(13)
        .into()
}

/// Whether the likes and playlist changes made here have reached SoundCloud: a sign, a sentence
/// and what can be done.
fn sync_state(app: &App) -> Element<'_, Message> {
    let waiting = app.sync.as_ref().map_or(0, Waiting::waiting);
    let changes = match waiting {
        1 => "1 like or playlist change".to_owned(),
        count => format!("{count} likes or playlist changes"),
    };
    // Trying again only moves changes the server has given up on. The others it sends when it
    // wants to, so nothing here promises a time.
    let given_up = app.sync.as_ref().is_some_and(|sync| sync.stuck() > 0);
    let held = format!("server hasn't sent {changes} yet");
    let relogin = app.sync.as_ref().is_some_and(|sync| sync.needs_relogin);
    let sign = |glyph, color| Some(Element::from(theme::icon(glyph, 13.0, color)));
    let (sign, text, action) = match &app.syncing {
        Syncing::Busy(since) => {
            let age = app.now.saturating_duration_since(*since).as_secs_f32();
            let sign = Some(crate::widgets::spinner::spinner(age, 13.0));
            (sign, "Checking with the server…".to_owned(), None)
        }
        _ if relogin => (
            sign(Icon::CircleAlert, TEXT),
            "SoundCloud wants you to sign in again before it takes your likes and playlists".into(),
            Some(("Sign in again", Message::SignIn)),
        ),
        Syncing::Failed(reason) => (
            sign(Icon::CircleAlert, TEXT),
            format!("Sync failed: {reason}"),
            Some(("Try again", Message::SyncNow)),
        ),
        _ if given_up => (
            sign(Icon::CircleAlert, TEXT),
            format!("{changes} did not reach SoundCloud"),
            Some(("Try again", Message::SyncNow)),
        ),
        Syncing::Late => (
            sign(Icon::Clock, MUTED),
            format!("Just checked: the {held}"),
            Some(("Check again", Message::SyncNow)),
        ),
        Syncing::Done => (
            sign(Icon::Check, theme::accent()),
            "Synced: everything is on your SoundCloud account".into(),
            Some(("Check again", Message::SyncNow)),
        ),
        Syncing::Idle => (
            None,
            match waiting {
                _ if app.sync.is_none() => "Checking…".into(),
                0 => "Your likes and playlists are on your SoundCloud account".into(),
                _ => format!("The {held}"),
            },
            Some(("Check", Message::SyncNow)),
        ),
    };
    let detail = row![sign, label(text, 12.0, MUTED)]
        .spacing(7)
        .align_y(Alignment::Center);
    row![
        column![label("Sync with SoundCloud", 14.0, TEXT), detail]
            .spacing(3)
            .width(Fill),
        // Keeps the line as high as with a button.
        container(row![
            action.map(|(name, message)| rows::plain_button(name, message))
        ])
        .height(32)
        .align_y(Alignment::Center),
    ]
    .spacing(20)
    .align_y(Alignment::Center)
    .into()
}

fn settings(app: &App) -> Element<'_, Message> {
    let settings = &app.settings;
    fn option<'a>(
        name: &'a str,
        detail: impl iced::widget::text::IntoFragment<'a>,
        control: impl Into<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        row![
            column![label(name, 14.0, TEXT), label(detail, 12.0, MUTED)]
                .spacing(3)
                .width(Fill),
            control.into(),
        ]
        .spacing(20)
        .align_y(Alignment::Center)
        .into()
    }
    fn section<'a>(title: &'a str, content: Column<'a, Message>) -> Element<'a, Message> {
        column![
            container(strong(title, 14.0)).padding(sides(0.0, 4.0)),
            container(content.spacing(20))
                .padding(18)
                .width(Fill)
                .style(theme::card)
        ]
        .spacing(10)
        .into()
    }
    let switch = |on, message: fn(bool) -> Message| controls::switch(on, message);

    let crossfade = row![
        label(
            if settings.crossfade == 0.0 {
                "Gapless".into()
            } else {
                format!("{:.0} s", settings.crossfade)
            },
            13.0,
            MUTED,
        ),
        controls::slider(
            0.0..=10.0,
            settings.crossfade,
            1.0,
            true,
            theme::accent(),
            190,
            Message::Crossfade,
            None,
        ),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    let equalizer = Row::with_children(Equalizer::ALL.map(|choice| {
        let selected = choice == settings.equalizer;
        button(label(
            choice.to_string(),
            13.0,
            if selected { TEXT } else { MUTED },
        ))
        .on_press(Message::Equalizer(choice))
        .padding(sides(6.0, 11.0))
        .style(move |_, status| theme::row_button(status, selected))
        .into()
    }));

    let (status, action) = match &app.update {
        updater::State::Unknown => (
            "Not checked yet".to_owned(),
            Some(("Check now", Message::CheckUpdate)),
        ),
        updater::State::Checking => ("Checking…".into(), None),
        updater::State::Current => (
            "You have the latest version".into(),
            Some(("Check again", Message::CheckUpdate)),
        ),
        updater::State::Available(update) => (
            format!("Version {} is available", update.version),
            Some(("Install", Message::InstallUpdate)),
        ),
        updater::State::Installing => ("Downloading and installing…".into(), None),
        updater::State::Restart(_) => (
            "Installed. Restart to use it".into(),
            Some(("Restart", Message::Relaunch)),
        ),
        updater::State::Failed(reason) => {
            (reason.clone(), Some(("Try again", Message::CheckUpdate)))
        }
    };
    let account: Element<'_, Message> = match app.user() {
        Some(user) => option(
            "SoundCloud",
            user.username.as_str(),
            rows::plain_button("Disconnect", Message::Disconnect),
        ),
        None => option(
            "SoundCloud",
            "Not connected",
            rows::main_button("Connect", Message::Go(Page::Discover)),
        ),
    };

    let sync = app.user().map(|_| sync_state(app));

    padded(
        app,
        container(
            column![
                strong("Settings", 30.0),
                section("Account", column![account, sync]),
                section(
                    "Appearance",
                    column![
                        column![
                            label("Background", 14.0, TEXT),
                            label("Lies behind every page", 12.0, MUTED),
                        ]
                        .spacing(3),
                        backdrops(app),
                        option("Colours", palette_detail(settings.palette), palettes(app)),
                        // Nothing would show it.
                        (settings.palette != Palette::Song).then(|| {
                            let detail = match settings.palette {
                                Palette::Mixed => "Icons and buttons",
                                _ => "Icons, buttons and a hint of it behind the pages",
                            };
                            option("Accent", detail, accents(app))
                        }),
                    ],
                ),
                section(
                    "Playback",
                    column![
                        option(
                            "Crossfade",
                            "Blend the end of a song into the next one",
                            crossfade
                        ),
                        option("Equalizer", "Shape the sound", equalizer),
                        option(
                            "Even volume",
                            "Play loud and quiet songs at a similar level",
                            switch(settings.normalize, Message::Normalize)
                        ),
                        option(
                            "Keep playing",
                            "Continue with similar songs when the queue ends",
                            switch(settings.autoplay, Message::AutoplayOn)
                        ),
                    ],
                ),
                section(
                    "Lyrics",
                    column![option(
                        "Show lyrics",
                        "Sends the song's title and artist to lrclib.net",
                        switch(settings.lyrics, Message::LyricsOn),
                    )],
                ),
                section(
                    "Downloads",
                    column![
                        row![
                            column![
                                label("Music folder", 14.0, TEXT),
                                label(settings.music_dir.display().to_string(), 12.0, MUTED),
                            ]
                            .spacing(3)
                            .width(Fill),
                            rows::plain_button("Change…", Message::ChooseFolder),
                        ]
                        .spacing(20)
                        .align_y(Alignment::Center)
                    ],
                ),
                section(
                    "Updates",
                    column![
                        row![
                            column![
                                label(
                                    concat!("BetterSoundCloud ", env!("CARGO_PKG_VERSION")),
                                    14.0,
                                    TEXT
                                ),
                                label(status, 12.0, MUTED),
                            ]
                            .spacing(3)
                            .width(Fill),
                            action.map(|(name, message)| rows::plain_button(name, message)),
                        ]
                        .spacing(20)
                        .align_y(Alignment::Center),
                        option(
                            "Check at start",
                            "Looks for a new version on GitHub",
                            switch(settings.check_updates, Message::UpdatesOn)
                        ),
                        option(
                            "Source code",
                            "Open source under the MIT license",
                            rows::plain_button(
                                "GitHub",
                                Message::OpenLink(updater::REPO_URL.into())
                            )
                        ),
                    ],
                ),
                label(
                    "Not affiliated with SoundCloud. Music and artwork belong to their creators.",
                    12.0,
                    FAINT
                ),
            ]
            .spacing(24)
            .max_width(680),
        )
        .center_x(Fill),
    )
}
