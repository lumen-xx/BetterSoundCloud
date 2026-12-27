//! `--demo --shots <folder>`: walks through the demo and saves the README screenshots.

use std::time::{Duration, Instant};

use iced::{Task, window};

use crate::app::{App, Find, List, Message, Page, Panel, Popup};
use crate::store::{Accent, Backdrop, Palette, Scene};

const SHOTS: [&str; 54] = [
    "discover",
    "likes",
    "filter",
    "filter-none",
    "filter-playlists",
    "filter-library",
    "menu",
    "menu-playlists",
    "library",
    "playlists",
    "playlist",
    "search",
    "profile",
    "downloads",
    "settings",
    "syncing",
    "sync-late",
    "synced",
    "queue-side",
    "queue-opening",
    "dragging",
    "albums",
    "playlists-found",
    "song",
    "song-sound",
    "song-comments",
    "tile-menu",
    "accent-blue",
    "accent-orange",
    "colours-song",
    "colours-settings",
    "pages-paper",
    "pages-silk",
    "pages-contour",
    "pages-waves",
    "pages-dots",
    "pages-plain",
    "collapsed",
    "player",
    "now-playing",
    "halo",
    "aurora",
    "ripple",
    "bloom",
    "skyline",
    "bubbles",
    "spiral",
    "prism",
    "silk",
    "contour",
    "halftone",
    "backgrounds",
    "queue",
    "sign-in",
];

fn after(millis: u64, message: Message) -> Task<Message> {
    Task::perform(
        tokio::time::sleep(Duration::from_millis(millis)),
        move |()| message.clone(),
    )
}

pub fn begin() -> Task<Message> {
    after(2500, Message::Tour(0))
}

/// Sets the scene for one screenshot, then takes it.
pub fn step(app: &mut App, step: usize) -> Task<Message> {
    let Some(name) = SHOTS.get(step) else {
        return iced::exit();
    };
    let scene = match *name {
        "discover" => app.update(Message::Play(List::Likes, 0)),
        "library" => app.update(Message::Go(Page::Library)),
        "likes" => app.update(Message::Go(Page::Likes)),
        "menu" => {
            drop(app.update(Message::Go(Page::Likes)));
            drop(app.update(Message::Filter(String::new())));
            drop(app.update(Message::Pressed(iced::Point::new(470.0, 330.0))));
            let track = app.list(&List::Likes)[1].clone();
            app.update(Message::Popup(Popup::Track(track, None)))
        }
        "menu-playlists" => app.update(Message::MenuPlaylists(true)),
        "playlists" => app.update(Message::Go(Page::Playlists)),
        "playlist" => app.update(Message::Go(Page::Playlist("demo-playlist:0".into()))),
        "search" => {
            app.query = "indie".into();
            app.update(Message::Search)
        }
        "profile" => app.update(Message::Go(Page::Profile)),
        "downloads" => app.update(Message::Go(Page::Downloads)),
        "filter" => {
            let page = app.update(Message::Go(Page::Likes));
            Task::batch([page, app.update(Message::Filter("a".into()))])
        }
        "filter-playlists" => {
            let page = app.update(Message::Go(Page::Playlists));
            Task::batch([page, app.update(Message::Filter("a".into()))])
        }
        "filter-library" => {
            let page = app.update(Message::Go(Page::Library));
            Task::batch([page, app.update(Message::Filter("a".into()))])
        }
        "filter-none" => app.update(Message::Filter("xyz".into())),
        "settings" => app.update(Message::Go(Page::Settings)),
        // Without its task: these show moments that pass quickly.
        "syncing" => {
            drop(app.update(Message::SyncNow));
            Task::none()
        }
        "sync-late" => app.update(Message::SyncTried(Ok(crate::api::model::Waiting {
            pending_count: 4,
            retry_in_sec: 74,
            ..Default::default()
        }))),
        "synced" => app.update(Message::SyncTried(Ok(Default::default()))),
        "queue-side" => Task::batch([
            app.update(Message::Go(Page::Likes)),
            app.update(Message::ToggleQueue),
        ]),
        "queue-opening" => {
            // Held halfway, to see what only shows while it moves.
            app.queue_side = iced::Animation::new(false)
                .duration(Duration::from_secs(3))
                .go(true, Instant::now());
            Task::none()
        }
        "dragging" => {
            app.queue_side = iced::Animation::new(true).duration(Duration::from_millis(260));
            let track = crate::demo::likes()[5].clone();
            app.peek = Some(crate::widgets::waveform::Peek {
                at: 74.0,
                wave: iced::Rectangle::new(
                    iced::Point::new(625.0, 738.0),
                    iced::Size::new(360.0, 22.0),
                ),
            });
            app.update(Message::Drag(track, None, iced::Point::new(1010.0, 256.0)))
        }
        "albums" => {
            app.dragged = None;
            app.peek = None;
            Task::batch([
                app.update(Message::ToggleQueue),
                app.update(Message::Go(Page::Search)),
                app.update(Message::Find(Find::Albums)),
            ])
        }
        "playlists-found" => app.update(Message::Find(Find::Playlists)),
        "song" => {
            let track = crate::demo::likes()[0].clone();
            app.update(Message::OpenSong(track))
        }
        "song-sound" => app.update(Message::Point(Some(1))),
        "song-comments" => app.update(Message::ScrollTo(420.0)),
        "tile-menu" => {
            let go = app.update(Message::Go(Page::Discover));
            drop(app.update(Message::Pressed(iced::Point::new(560.0, 270.0))));
            let track = app.list(&List::Shelf(0))[1].clone();
            Task::batch([go, app.update(Message::Popup(Popup::Track(track, None)))])
        }
        "accent-blue" => {
            app.popup = None;
            Task::batch([
                app.update(Message::Palette(Palette::Chosen)),
                app.update(Message::Accent(Accent::Blue)),
            ])
        }
        "accent-orange" => Task::batch([
            app.update(Message::Accent(Accent::Orange)),
            app.update(Message::Go(Page::Likes)),
        ]),
        "colours-song" => app.update(Message::Palette(Palette::Song)),
        "colours-settings" => app.update(Message::Go(Page::Settings)),
        "collapsed" => Task::batch([
            app.update(Message::Accent(Accent::White)),
            app.update(Message::Palette(Palette::Mixed)),
            app.update(Message::Backdrop(Backdrop::default())),
            app.update(Message::ToggleSidebar),
            app.update(Message::Go(Page::Discover)),
        ]),
        "backgrounds" => app.update(Message::ToggleScenes),
        "sign-in" => {
            app.session = crate::app::Session::SignedOut;
            Task::batch([
                app.update(Message::ToggleSidebar),
                app.update(Message::ToggleNowPlaying),
            ])
        }
        "player" => {
            app.seek(36.5);
            app.update(Message::ToggleNowPlaying)
        }
        "now-playing" => app.update(Message::ShowPanel(Panel::Lyrics)),
        name if name.starts_with("pages-") => {
            let chosen = Backdrop::ALL
                .into_iter()
                .find(|backdrop| name[6..] == format!("{backdrop:?}").to_lowercase());
            Task::batch([
                app.update(Message::Go(Page::Discover)),
                app.update(Message::Backdrop(chosen.unwrap_or_default())),
            ])
        }
        "queue" => {
            app.scene_menu = false;
            app.update(Message::ShowPanel(Panel::Queue))
        }
        name => match Scene::ALL
            .into_iter()
            .find(|scene| format!("{scene:?}").to_lowercase() == name)
        {
            Some(scene) => app.update(Message::Scene(scene)),
            None => Task::none(),
        },
    };
    let Some(id) = app.window else {
        return iced::exit();
    };
    let shot = after(1500, Message::Quiet)
        .chain(window::screenshot(id).map(move |shot| Message::Shot(step, shot)));
    Task::batch([scene, shot])
}

pub fn save(app: &mut App, step: usize, shot: window::Screenshot) -> Task<Message> {
    if let Some(folder) = &app.tour {
        let path = folder.join(format!("{}.png", SHOTS[step]));
        let picture =
            image::RgbaImage::from_raw(shot.size.width, shot.size.height, shot.rgba.to_vec());
        match picture.map(|picture| picture.save(&path)) {
            Some(Ok(())) => println!("saved {}", path.display()),
            other => eprintln!("could not save {}: {other:?}", path.display()),
        }
    }
    app.now = Instant::now();
    Task::done(Message::Tour(step + 1))
}
