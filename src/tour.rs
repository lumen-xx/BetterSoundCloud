//! `--demo --shots <folder>`: walks through the demo and saves the README screenshots.

use std::time::{Duration, Instant};

use iced::{Task, window};

use crate::app::{App, List, Message, Page, Panel};
use crate::store::Scene;

const SHOTS: [&str; 25] = [
    "discover",
    "likes",
    "library",
    "playlists",
    "playlist",
    "search",
    "profile",
    "downloads",
    "settings",
    "collapsed",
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
        "playlists" => app.update(Message::Go(Page::Playlists)),
        "playlist" => app.update(Message::Go(Page::Playlist("demo-playlist:0".into()))),
        "search" => {
            app.query = "indie".into();
            app.update(Message::Search)
        }
        "profile" => app.update(Message::Go(Page::Profile)),
        "downloads" => app.update(Message::Go(Page::Downloads)),
        "settings" => app.update(Message::Go(Page::Settings)),
        "collapsed" => Task::batch([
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
        "now-playing" => {
            app.seek(36.5);
            app.update(Message::ToggleNowPlaying)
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
