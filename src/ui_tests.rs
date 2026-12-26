//! Clicks through the real interface without a window.

use iced_test::simulator::{Simulator, simulator};

use crate::api::Error;
use crate::api::model::{Access, Page as Batch};
use crate::app::{App, Launch, List, Message, Page, Popup, Session};
use crate::player::Phase;
use crate::{demo, views};

fn demo_app() -> App {
    let (mut app, _) = App::new(&Launch {
        demo: true,
        tour: Some(std::env::temp_dir()),
    });
    for message in [
        Message::Connected(Ok(demo::user())),
        Message::Likes(Ok(Batch {
            collection: demo::likes(),
            next_href: None,
        })),
        Message::Playlists(Ok(demo::playlists())),
    ] {
        drop(app.update(message));
    }
    app
}

fn ui(app: &App) -> Simulator<'_, Message> {
    simulator(views::view(app))
}

/// Clicks a text and applies what the click causes.
fn click(app: &mut App, text: &str) -> Vec<Message> {
    let mut ui = ui(app);
    ui.click(text)
        .unwrap_or_else(|error| panic!("{text}: {error}"));
    let messages: Vec<Message> = ui.into_messages().collect();
    for message in messages.clone() {
        drop(app.update(message));
    }
    messages
}

fn shows(app: &App, text: &str) -> bool {
    ui(app).find(text).is_ok()
}

#[tokio::test]
async fn the_sidebar_leads_to_every_page() {
    let mut app = demo_app();
    click(&mut app, "Likes");
    assert_eq!(app.page, Page::Likes);
    assert!(shows(&app, "Night Bus Home"));
    click(&mut app, "Discover");
    assert_eq!(app.page, Page::Discover);
    click(&mut app, "Library");
    assert_eq!(app.page, Page::Library);
    assert!(shows(&app, "Songs you like"));
    click(&mut app, "Playlists");
    assert_eq!(app.page, Page::Playlists);
    click(&mut app, "Focus");
    assert!(matches!(app.page, Page::Playlist(_)));
    click(&mut app, "Profile");
    assert!(shows(&app, "Edit profile"));
    click(&mut app, "Downloads");
    assert!(shows(&app, "Drop music here"));
    drop(app.update(Message::Back));
    assert_eq!(app.page, Page::Profile);
    drop(app.update(Message::Forward));
    assert_eq!(app.page, Page::Downloads);
    click(&mut app, "Settings");
    assert_eq!(app.page, Page::Settings);
}

#[tokio::test]
async fn clicking_a_song_plays_its_list() {
    let mut app = demo_app();
    click(&mut app, "Likes");
    click(&mut app, "Glass Harbour");
    assert_eq!(app.player.queue.current().unwrap().title, "Glass Harbour");
    assert_eq!(app.player.phase, Phase::Loading);
    assert_eq!(app.player.queue.peek().unwrap().title, "Slow Orbit");
}

#[tokio::test]
async fn buttons_inside_a_row_do_not_play_it() {
    let app = demo_app();
    let track = demo::likes()[0].clone();
    let menu = Popup::Track(track.clone(), None);
    let mut ui: Simulator<'_, Message> = simulator(views::track_row_for_tests(
        &app,
        &app.list(&List::Likes)[0],
        Message::Play(List::Likes, 0),
        menu,
    ));
    // Left of the length and the menu, at the end of the row.
    ui.point_at(iced::Point::new(
        1024.0 - 8.0 - 29.0 - 12.0 - 46.0 - 12.0 - 14.0,
        28.0,
    ));
    ui.simulate(iced_test::simulator::click());
    let messages: Vec<Message> = ui.into_messages().collect();
    assert!(
        matches!(messages.as_slice(), [Message::Like(liked)] if *liked == track),
        "{messages:?}"
    );
}

#[tokio::test]
async fn a_rejected_like_is_taken_back() {
    let mut app = demo_app();
    let track = demo::related()[0].clone();
    let track = if app.liked.contains(&track.urn) {
        demo::feed()[0].clone()
    } else {
        track
    };
    assert!(!app.liked.contains(&track.urn));
    drop(app.update(Message::Like(track.clone())));
    assert_eq!(app.list(&List::Likes)[0], track);
    drop(app.update(Message::LikeDone(
        track.clone(),
        true,
        Err(Error::Status(500)),
    )));
    assert!(!app.liked.contains(&track.urn));
    assert_ne!(app.list(&List::Likes)[0], track);
    assert!(app.toast.is_some());
}

#[tokio::test]
async fn blocked_songs_explain_themselves_instead_of_playing() {
    let mut app = demo_app();
    let mut tracks = demo::likes();
    tracks[0].access = Access::Blocked;
    drop(app.update(Message::Likes(Ok(Batch {
        collection: tracks,
        next_href: None,
    }))));
    drop(app.update(Message::Play(List::Likes, 0)));
    assert_eq!(app.player.phase, Phase::Idle);
    assert!(app.toast.is_some());
}

#[tokio::test]
async fn sign_in_can_be_cancelled_and_offline_can_be_retried() {
    let mut app = demo_app();
    app.session = Session::Connecting;
    click(&mut app, "Cancel");
    assert!(shows(&app, "Sign in with SoundCloud"));
    drop(app.update(Message::Connected(Err(Error::Network("down".into())))));
    click(&mut app, "Try again");
    assert!(matches!(app.session, Session::Connecting));
}

#[tokio::test]
async fn an_expired_sign_in_returns_to_the_connect_page() {
    let mut app = demo_app();
    drop(app.update(Message::Me(Err(Error::SignedOut))));
    assert!(app.user().is_none());
    assert!(shows(&app, "Sign in with SoundCloud"));
    click(&mut app, "Downloads");
    assert!(shows(&app, "Drop music here"));
}

#[tokio::test]
async fn failing_songs_are_skipped_but_not_forever() {
    let mut app = demo_app();
    drop(app.update(Message::Play(List::Likes, 0)));
    for _ in 0..3 {
        assert_eq!(app.player.phase, Phase::Loading);
        let urn = app.player.queue.current().unwrap().urn.clone();
        drop(app.update(Message::Fetched(urn, Err(Error::BadStream))));
    }
    assert_eq!(app.player.phase, Phase::Idle);
    assert_eq!(
        app.player.queue.current().unwrap().title,
        demo::likes()[2].title
    );
}

#[tokio::test]
async fn every_page_and_popup_draws_in_the_smallest_window() {
    let mut app = demo_app();
    app.size = iced::Size::new(900.0, 600.0);
    drop(app.update(Message::Play(List::Likes, 0)));
    let track = demo::likes()[0].clone();
    let playlist = demo::playlists()[0].clone();
    for page in [
        Page::Discover,
        Page::Search,
        Page::Settings,
        Page::Playlist("gone".into()),
    ] {
        drop(app.update(Message::Go(page)));
        for popup in [
            Popup::Track(track.clone(), Some(playlist.clone())),
            Popup::Rename(playlist.clone(), "x".into()),
            Popup::Profile("x".into()),
        ] {
            drop(app.update(Message::Popup(popup)));
            ui(&app).snapshot(&crate::theme::app()).unwrap();
        }
    }
    drop(app.update(Message::ToggleNowPlaying));
    app.now += std::time::Duration::from_secs(1);
    assert!(shows(&app, "Every window is a story"));
}

#[tokio::test]
async fn the_sidebar_collapses_to_icons_that_still_work() {
    let mut app = demo_app();
    drop(app.update(Message::ToggleSidebar));
    assert!(app.side.is_animating(app.now));
    app.now += std::time::Duration::from_secs(1);
    let heart = char::from(lucide_icons::Icon::Heart).to_string();
    click(&mut app, &heart);
    assert_eq!(app.page, Page::Likes);
}

#[tokio::test]
async fn clicking_the_big_cover_goes_back_to_the_small_player() {
    let mut app = demo_app();
    drop(app.update(Message::Play(List::Likes, 0)));
    drop(app.update(Message::ToggleNowPlaying));
    app.now += std::time::Duration::from_secs(1);
    let mut ui = ui(&app);
    ui.point_at(iced::Point::new(300.0, 230.0));
    ui.simulate(iced_test::simulator::click());
    let messages: Vec<Message> = ui.into_messages().collect();
    assert!(
        matches!(messages.as_slice(), [Message::ToggleNowPlaying]),
        "{messages:?}"
    );
}

#[tokio::test]
async fn the_waveform_comes_from_the_audio_and_seeks_where_it_is_clicked() {
    let mut app = demo_app();
    drop(app.update(Message::Play(List::Likes, 0)));
    let urn = app.player.queue.current().unwrap().urn.clone();
    let peaks = sc_audio::envelope(&demo::tone(3, 4.0), 100).unwrap();
    assert!(app.peaks().is_none());
    drop(app.update(Message::Peaks(urn, Some(peaks.into()))));
    assert_eq!(app.peaks().unwrap().len(), 100);
    drop(app.update(Message::SeekDrag(42.0)));
    assert_eq!(app.position(), 42.0);
}

#[tokio::test]
async fn backgrounds_can_be_picked_and_change_with_the_song() {
    use crate::store::Scene;
    for (place, scene) in Scene::ALL.into_iter().enumerate() {
        assert_eq!(scene as usize, place, "the shader counts on this order");
    }
    assert_eq!(Scene::Lava.step(-1), Scene::Halftone);
    let mut app = demo_app();
    drop(app.update(Message::Play(List::Likes, 0)));
    drop(app.update(Message::ToggleNowPlaying));
    app.now += std::time::Duration::from_secs(1);
    click(&mut app, "Lava");
    assert!(app.scene_menu);
    click(&mut app, "Silk");
    assert_eq!(app.settings.scene, Scene::Silk);
    drop(app.update(Message::ScenePerSong(true)));
    drop(app.update(Message::Next));
    assert_eq!(app.settings.scene, Scene::Contour);
}
