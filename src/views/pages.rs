use iced::widget::{
    Column, Row, button, canvas, column, container, image, row, scrollable, slider, space, stack,
    text_input, toggler,
};
use iced::{Alignment, ContentFit, Element, Fill, Rectangle, Renderer, Theme, mouse};
use lucide_icons::Icon;

use super::{notice, padded, rows};
use crate::api::auth::REDIRECT_URI;
use crate::api::model::Playlist;
use crate::app::{App, List, Message, Page, Popup, Remote, Session, Tab};
use crate::art::Size;
use crate::store::Equalizer;
use crate::theme::{self, FAINT, MUTED, TEXT, icon, icon_button, label, line, sides, strong};
use crate::updater;

const API_KEYS: &str = "https://soundcloud.com/you/apps";

pub fn view(app: &App) -> Element<'_, Message> {
    let connected = app.user().is_some();
    match &app.page {
        Page::Settings => settings(app),
        Page::Library(Tab::Downloads) => library(app, Tab::Downloads),
        _ if !connected => connect(app),
        Page::Discover => discover(app),
        Page::Search => search(app),
        Page::Library(tab) => library(app, *tab),
        Page::Playlist(urn) => playlist(app, urn),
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
        Remote::Idle | Remote::Loading => notice(Icon::RefreshCw, "Loading…", ""),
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
    let waiting = |title, detail, button| {
        column![
            notice(Icon::RefreshCw, title, detail),
            container(button).center_x(Fill)
        ]
        .into()
    };
    match &app.session {
        Session::Connecting => {
            return waiting(
                "Connecting to SoundCloud…",
                "If a browser window opened, finish signing in there and come back.",
                rows::plain_button("Cancel", Message::CancelConnect),
            );
        }
        Session::Unreachable(reason) => {
            return waiting(
                "You're offline",
                reason.as_str(),
                rows::plain_button("Try again", Message::Reconnect),
            );
        }
        _ => {}
    }
    let field = |hint, value, message: fn(String) -> Message, secure| {
        text_input(hint, value)
            .on_input(message)
            .on_submit(Message::Connect)
            .secure(secure)
            .size(14)
            .padding(11)
            .style(theme::field)
    };
    let steps = column![
        label("1.  Open your SoundCloud apps and create one. SoundCloud requires Artist Pro for this.", 13.0, MUTED),
        label(format!("2.  Set its redirect URI to {REDIRECT_URI}"), 13.0, MUTED),
        label("3.  Paste its client ID and client secret here. They stay in your system keychain.", 13.0, MUTED),
    ]
    .spacing(7);
    padded(
        container(
            column![
                strong("Connect SoundCloud", 24.0),
                label(
                    "See your likes and playlists, search, and discover new music.",
                    14.0,
                    MUTED
                ),
                space().height(2),
                steps,
                rows::plain_button(
                    "Open my SoundCloud apps",
                    Message::OpenLink(API_KEYS.into())
                ),
                field(
                    "Client ID",
                    &app.credentials.client_id,
                    Message::ClientId,
                    false
                ),
                field(
                    "Client secret",
                    &app.credentials.client_secret,
                    Message::ClientSecret,
                    true
                ),
                rows::main_button("Connect with SoundCloud", Message::Connect),
                label(
                    "Your own audio files work without an account, in Downloads.",
                    12.0,
                    FAINT
                ),
            ]
            .spacing(14)
            .padding(30)
            .max_width(560),
        )
        .style(theme::card)
        .center_x(Fill),
    )
}

fn discover(app: &App) -> Element<'_, Message> {
    let shelves = app.shelves.iter().enumerate().filter_map(|(index, shelf)| {
        let content: Element<'_, Message> = match &shelf.tracks {
            Remote::Ready(tracks) if tracks.is_empty() => return None,
            Remote::Ready(tracks) => {
                let tiles = tracks.iter().enumerate().map(|(at, track)| {
                    rows::tile(app, track, Message::Play(List::Shelf(index), at))
                });
                scrollable(Row::with_children(tiles).spacing(4).padding(iced::Padding {
                    bottom: 8.0,
                    ..iced::Padding::ZERO
                }))
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(4).scroller_width(4),
                ))
                .style(|theme, status| {
                    let mut style = scrollable::default(theme, status);
                    style.horizontal_rail.background = None;
                    style.horizontal_rail.scroller.background = match status {
                        scrollable::Status::Active { .. } => theme::white(0.0),
                        _ => theme::white(0.18),
                    }
                    .into();
                    style
                })
                .into()
            }
            Remote::Failed(reason) => container(label(reason.as_str(), 13.0, MUTED))
                .padding(sides(16.0, 8.0))
                .into(),
            _ => container(label("Loading…", 13.0, FAINT))
                .padding(sides(80.0, 8.0))
                .into(),
        };
        let title = container(strong(shelf.title.as_str(), 17.0)).padding(sides(0.0, 8.0));
        Some(column![title, content].spacing(8).into())
    });
    if app.shelves.is_empty() {
        return notice(Icon::Compass, "Loading…", "");
    }
    padded(Column::with_children(shelves).spacing(24))
}

fn search(app: &App) -> Element<'_, Message> {
    let list = remote(
        &app.results,
        Vec::is_empty,
        (
            "No songs found",
            "Try another spelling, or paste a link to a track.",
        ),
        |_| {
            column![
                rows::tracks(app, List::Results, None),
                more(app.results_next.is_some(), Message::MoreResults)
            ]
            .into()
        },
    );
    padded(
        column![
            strong(format!("Results for “{}”", app.searched), 22.0),
            list
        ]
        .spacing(16),
    )
}

fn more<'a>(available: bool, message: Message) -> Option<Element<'a, Message>> {
    available.then(|| {
        container(rows::plain_button("Show more", message))
            .center_x(Fill)
            .padding(14)
            .into()
    })
}

fn play_buttons<'a>(list: List) -> Row<'a, Message> {
    row![
        rows::main_button("Play", Message::PlayAll(list.clone(), false)),
        rows::plain_button("Shuffle", Message::PlayAll(list, true)),
    ]
    .spacing(8)
}

fn library(app: &App, tab: Tab) -> Element<'_, Message> {
    let connected = app.user().is_some();
    let tabs = [
        (Tab::Likes, "Liked songs"),
        (Tab::Playlists, "Playlists"),
        (Tab::Downloads, "Downloads"),
        (Tab::Recent, "Recently played"),
    ]
    .into_iter()
    .map(|(to, name)| {
        let selected = to == tab;
        button(label(name, 13.0, if selected { TEXT } else { MUTED }).font(theme::MEDIUM))
            .on_press(Message::Go(Page::Library(to)))
            .padding(sides(7.0, 12.0))
            .style(move |_, status| theme::row_button(status, selected))
            .into()
    });
    let buttons = match tab {
        Tab::Likes => Some(play_buttons(List::Likes)),
        Tab::Downloads => Some(
            if app.downloads.is_empty() {
                Row::new()
            } else {
                play_buttons(List::Downloads)
            }
            .push(icon_button(Icon::FolderOpen, 15.0, MUTED).on_press(Message::OpenFolder))
            .align_y(Alignment::Center),
        ),
        _ => None,
    };
    let content = match tab {
        Tab::Likes => remote(
            &app.likes,
            Vec::is_empty,
            (
                "No liked songs yet",
                "Songs you like on SoundCloud show up here.",
            ),
            |_| {
                column![
                    rows::tracks(app, List::Likes, None),
                    more(app.likes_next.is_some(), Message::MoreLikes)
                ]
                .into()
            },
        ),
        Tab::Recent => remote(
            &app.recent,
            Vec::is_empty,
            (
                "Nothing played recently",
                "Your listening history on SoundCloud shows up here.",
            ),
            |_| rows::tracks(app, List::Recent, None),
        ),
        Tab::Playlists => column![
            container(rows::new_playlist(app, None)).max_width(380),
            remote(
                &app.playlists,
                Vec::is_empty,
                (
                    "No playlists yet",
                    "Create one above, or add a song to a new one from its menu."
                ),
                |playlists| playlist_grid(app, playlists),
            ),
        ]
        .spacing(16)
        .into(),
        Tab::Downloads => downloads(app),
    };
    let heading = if connected || tab != Tab::Downloads {
        "Library"
    } else {
        "Downloads"
    };
    padded(
        column![
            strong(heading, 22.0),
            row![
                Row::with_children(tabs).spacing(4),
                space::horizontal(),
                buttons
            ]
            .align_y(Alignment::Center),
            content,
        ]
        .spacing(16),
    )
}

fn playlist_grid<'a>(app: &'a App, playlists: &'a [Playlist]) -> Element<'a, Message> {
    let tiles = playlists.iter().map(|playlist| {
        button(
            column![
                rows::cover(app, playlist.artwork_url.as_deref(), 146.0, 9.0),
                column![
                    line(playlist.title.as_str(), 13.0, TEXT),
                    label(rows::count(playlist.track_count, "track"), 12.0, MUTED),
                ]
                .spacing(3),
            ]
            .spacing(9)
            .width(146),
        )
        .on_press(Message::Go(Page::Playlist(playlist.urn.clone())))
        .padding(8)
        .style(|_, status| theme::ghost(status, 12.0))
        .into()
    });
    Row::with_children(tiles)
        .spacing(4)
        .wrap()
        .vertical_spacing(8)
        .into()
}

fn downloads(app: &App) -> Element<'_, Message> {
    let zone = button(
        stack![
            canvas(Dashes).width(Fill).height(Fill),
            container(
                column![
                    icon(Icon::Upload, 26.0, MUTED),
                    strong("Drop music here", 16.0),
                    label(
                        "MP3, M4A, FLAC, OGG or WAV — or click to choose files",
                        12.5,
                        MUTED
                    ),
                ]
                .spacing(9)
                .align_x(Alignment::Center),
            )
            .center(Fill),
        ]
        .height(150),
    )
    .on_press(Message::Import)
    .padding(0)
    .width(Fill)
    .style(|_, status| theme::ghost(status, 12.0));
    let hint = "Songs an artist offers for download open on SoundCloud from a track's menu. Import the file here to keep it in your library.";
    column![
        zone,
        label(hint, 12.0, FAINT),
        rows::tracks(app, List::Downloads, None)
    ]
    .spacing(14)
    .into()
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
    let Some(playlist) = app.playlist(urn) else {
        return notice(
            Icon::ListMusic,
            "Playlist not found",
            "It may have been deleted.",
        );
    };
    let list = List::Playlist(urn.to_owned());
    let kind = if playlist.sharing == "private" {
        "Private playlist"
    } else {
        "Public playlist"
    };
    let tools = play_buttons(list.clone())
        .push(
            icon_button(Icon::Pencil, 15.0, MUTED).on_press(Message::Popup(Popup::Rename(
                playlist.clone(),
                playlist.title.clone(),
            ))),
        )
        .push((!playlist.permalink_url.is_empty()).then(|| {
            icon_button(Icon::ExternalLink, 15.0, MUTED)
                .on_press(Message::OpenLink(playlist.permalink_url.clone()))
        }))
        .align_y(Alignment::Center);
    let header = row![
        rows::cover(app, playlist.artwork_url.as_deref(), 132.0, 12.0),
        column![
            label(kind, 12.0, MUTED),
            strong(playlist.title.as_str(), 28.0),
            label(rows::count(playlist.track_count, "track"), 13.0, MUTED),
            space().height(4),
            tools,
        ]
        .spacing(6),
    ]
    .spacing(22)
    .align_y(Alignment::Center);
    let nothing = ("This playlist is empty", "Add songs from any song's menu.");
    let content = match app.playlist_tracks.get(urn) {
        Some(tracks) => remote(tracks, Vec::is_empty, nothing, |_| {
            rows::tracks(app, list, Some(playlist))
        }),
        None => notice(Icon::RefreshCw, "Loading…", ""),
    };
    padded(column![header, content].spacing(22))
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
    let header = row![
        picture,
        column![
            strong(user.username.as_str(), 28.0),
            (!place.is_empty()).then(|| label(place.join("  ·  "), 13.0, MUTED)),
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
    let edit = column![
        row![
            rows::main_button(
                "Edit profile",
                Message::OpenLink(user.permalink_url.clone())
            ),
            rows::plain_button("Disconnect", Message::Disconnect),
        ]
        .spacing(8),
        label(
            "Editing opens your profile on SoundCloud. Changes show here when you come back.",
            12.0,
            FAINT
        ),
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
        column![
            header,
            about.map(|text| container(label(text, 14.0, MUTED).line_height(1.5)).max_width(620)),
            edit,
            strong("Your tracks", 17.0),
            tracks,
        ]
        .spacing(20),
    )
}

fn settings(app: &App) -> Element<'_, Message> {
    let settings = &app.settings;
    fn option<'a>(
        name: &'a str,
        detail: &'a str,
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
            strong(title, 15.0),
            container(content.spacing(18))
                .padding(18)
                .width(Fill)
                .style(theme::card)
        ]
        .spacing(10)
        .into()
    }
    let switch = |on, message: fn(bool) -> Message| toggler(on).on_toggle(message).size(20);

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
        slider(0.0..=10.0, settings.crossfade, Message::Crossfade)
            .step(1.0)
            .width(150)
            .style(|_, status| theme::track_slider(status, theme::ACCENT)),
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
            &user.username,
            rows::plain_button("Disconnect", Message::Disconnect),
        ),
        None => option(
            "SoundCloud",
            "Not connected",
            rows::main_button("Connect", Message::Go(Page::Discover)),
        ),
    };

    padded(
        container(
            column![
                strong("Settings", 22.0),
                section("Account", column![account]),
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
            .spacing(22)
            .max_width(680),
        )
        .center_x(Fill),
    )
}
