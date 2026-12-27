//! Clicks through the real interface without a window.

use iced_test::simulator::{Simulator, simulator};

use crate::api::Error;
use crate::api::model::{Access, Page as Batch, Track};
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
            refreshing: false,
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

fn click_at(app: &mut App, at: iced::Point) {
    let mut ui = ui(app);
    ui.point_at(at);
    ui.simulate(iced_test::simulator::click());
    let messages: Vec<Message> = ui.into_messages().collect();
    for message in messages {
        drop(app.update(message));
    }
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
    // The third cover, left of its title.
    app.now += std::time::Duration::from_secs(1);
    let title = {
        let mut ui = ui(&app);
        let found = ui.find("Glass Harbour").unwrap();
        found.visible_bounds().unwrap()
    };
    click_at(&mut app, iced::Point::new(title.x - 30.0, title.center_y()));
    assert_eq!(app.page, Page::Likes);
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
        refreshing: false,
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
        app.player.break_off(&urn);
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
    assert!(!shows(&app, "Every window is a story"));
    drop(app.update(Message::ShowPanel(crate::app::Panel::Lyrics)));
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
    ui.point_at(iced::Point::new(620.0, 230.0));
    ui.simulate(iced_test::simulator::click());
    let messages: Vec<Message> = ui.into_messages().collect();
    assert!(
        matches!(
            messages.as_slice(),
            [Message::Pressed(_), Message::ToggleNowPlaying]
        ),
        "{messages:?}"
    );
}

#[tokio::test]
async fn the_waveform_comes_from_the_audio_and_seeks_where_it_is_clicked() {
    let mut app = demo_app();
    drop(app.update(Message::Play(List::Likes, 0)));
    let urn = app.player.queue.current().unwrap().urn.clone();
    let peaks = sc_audio::envelope(&demo::tone(3, 4.0), 100).unwrap();
    assert!(app.peaks(&urn).is_none());
    drop(app.update(Message::Peaks(urn.clone(), Some(peaks.into()))));
    assert_eq!(app.peaks(&urn).unwrap().len(), 100);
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

#[tokio::test]
async fn right_click_and_the_dots_open_the_same_menu_at_the_mouse() {
    let mut app = demo_app();
    drop(app.update(Message::Play(List::Likes, 0)));
    drop(app.update(Message::Go(Page::Likes)));
    app.now += std::time::Duration::from_secs(1);
    let track = app.list(&List::Likes)[3].clone();
    let messages: Vec<Message> = {
        let mut ui = ui(&app);
        ui.click(track.title.as_str()).unwrap();
        ui.simulate([iced::Event::Mouse(iced::mouse::Event::ButtonPressed(
            iced::mouse::Button::Right,
        ))]);
        ui.into_messages().collect()
    };
    // The left click played it; the right click tells where, then opens the menu.
    let [
        ..,
        Message::Pressed(at),
        Message::Popup(Popup::Track(chosen, None)),
    ] = messages.as_slice()
    else {
        panic!("{messages:?}");
    };
    assert_eq!(*chosen, track);
    let at = *at;
    drop(app.update(Message::Pressed(at)));
    drop(app.update(Message::Popup(Popup::Track(track.clone(), None))));
    assert_eq!(app.menu_at, at);
    click(&mut app, "Add to playlist…");
    assert!(app.menu_playlists && shows(&app, "Create"));
    drop(app.update(Message::MenuPlaylists(false)));
    click(&mut app, "Play next");
    assert!(app.popup.is_none());
    assert_eq!(app.player.queue.peek().unwrap().title, track.title);
}

fn many(from: usize, to: usize) -> Vec<Track> {
    (from..to)
        .map(|n| Track {
            urn: format!("t:{n}"),
            title: format!("Song {n}"),
            ..Track::default()
        })
        .collect()
}

#[tokio::test]
async fn long_lists_go_on_by_themselves_and_shuffle_covers_all_of_them() {
    let mut app = demo_app();
    drop(app.update(Message::Likes(Ok(Batch {
        collection: many(0, 100),
        next_href: Some("2".into()),
        refreshing: false,
    }))));
    drop(app.update(Message::Go(Page::Likes)));
    app.now += std::time::Duration::from_secs(1);
    // Far below, only the rows there exist, and the end asks for more.
    drop(app.update(Message::Scrolled(crate::widgets::rail::Reach {
        offset: 100.0 * 57.0 - 400.0,
        ..Default::default()
    })));
    assert!(shows(&app, "Song 99") && !shows(&app, "Song 3"));
    assert!(shows(&app, "Loading more…"));

    drop(app.update(Message::PlayAll(List::Likes, true)));
    // Asked for once, although scrolling and shuffling both want it.
    drop(app.update(Message::MoreLikes));
    drop(app.update(Message::LikesMore(Ok(Batch {
        collection: many(98, 200),
        next_href: Some("3".into()),
        refreshing: false,
    }))));
    drop(app.update(Message::LikesMore(Ok(Batch {
        collection: many(200, 250),
        next_href: None,
        refreshing: false,
    }))));
    assert_eq!(app.list(&List::Likes).len(), 250);
    assert_eq!(app.player.queue.upcoming().count(), 249);
    assert!(!shows(&app, "Loading more…"));
}

#[tokio::test]
async fn a_page_that_fails_to_load_waits_for_the_user() {
    let mut app = demo_app();
    drop(app.update(Message::Likes(Ok(Batch {
        collection: many(0, 3),
        next_href: Some("2".into()),
        refreshing: false,
    }))));
    drop(app.update(Message::Go(Page::Likes)));
    app.now += std::time::Duration::from_secs(1);
    drop(app.update(Message::MoreLikes));
    drop(app.update(Message::LikesMore(Err(Error::Status(500)))));
    click(&mut app, "Try again");
    assert!(!app.more_failed);
}

#[tokio::test]
async fn the_background_is_chosen_in_the_settings() {
    use crate::store::Backdrop;
    for (place, backdrop) in Backdrop::ALL.into_iter().enumerate() {
        assert_eq!(backdrop as usize, place, "the shader counts on this order");
    }
    let mut app = demo_app();
    drop(app.update(Message::Go(Page::Settings)));
    app.now += std::time::Duration::from_secs(1);
    click(&mut app, "Contour");
    assert_eq!(app.settings.backdrop, Backdrop::Contour);
}

#[tokio::test]
async fn an_accent_colours_the_background_but_not_the_big_player() {
    use crate::store::{Accent, Palette};
    let mut app = demo_app();
    drop(app.update(Message::Play(List::Likes, 0)));
    drop(app.update(Message::Palette(Palette::Chosen)));
    drop(app.update(Message::Accent(Accent::Blue)));
    let blue = crate::theme::accent_color(Accent::Blue);
    assert_eq!(views::accent(&app), blue);
    let [_, middle, _] = views::backdrop_colors(&app);
    assert!(middle.b > middle.r);
    drop(app.update(Message::ToggleNowPlaying));
    assert_eq!(views::accent(&app), crate::theme::TEXT);
}

#[tokio::test]
async fn colours_come_from_the_song_the_accent_or_both() {
    use crate::store::{Accent, Palette};
    let mut app = demo_app();
    drop(app.update(Message::Accent(Accent::Blue)));
    let blue = crate::theme::accent_color(Accent::Blue);
    // Without a song there is nothing to follow.
    let plain = crate::theme::TONES;
    drop(app.update(Message::Go(Page::Settings)));
    app.now += std::time::Duration::from_secs(2);
    let looks = |app: &App| (views::accent(app), views::backdrop_colors(app) == plain);
    assert_eq!(looks(&app), (blue, true));
    click(&mut app, "My colour");
    assert_eq!(looks(&app), (blue, false));
    assert!(shows(&app, "Accent"));
    click(&mut app, "From the song");
    assert_eq!(looks(&app), (crate::theme::TEXT, true));
    assert!(!shows(&app, "Accent"));
    click(&mut app, "Mixed");
    assert_eq!(app.settings.palette, Palette::Mixed);
    assert_eq!(looks(&app), (blue, true));
}

/// Presses, moves and lets go, as the mouse does it in the window.
fn drag(app: &mut App, from: iced::Point, to: iced::Point) {
    use iced::{Event, mouse};
    let moved = |position| Event::Mouse(mouse::Event::CursorMoved { position });
    let step = |app: &mut App, at, events: Vec<Event>| {
        let mut ui = ui(app);
        ui.point_at(at);
        ui.simulate(events);
        let messages: Vec<Message> = ui.into_messages().collect();
        for message in messages {
            drop(app.update(message));
        }
    };
    let near = iced::Point::new(from.x + 20.0, from.y);
    let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
    step(app, from, vec![press, moved(from), moved(near)]);
    assert!(app.dragged.is_some(), "nothing was picked up");
    step(app, to, vec![moved(to)]);
    step(app, to, vec![release]);
    assert!(app.dragged.is_none());
}

fn coming(app: &App) -> Vec<String> {
    let coming = app.player.queue.upcoming().take(3);
    coming.map(|(_, track)| track.title.clone()).collect()
}

fn open_queue(app: &mut App) -> iced::Rectangle {
    drop(app.update(Message::ToggleQueue));
    app.now += std::time::Duration::from_secs(1);
    assert!(shows(app, "Up next"));
    views::queue::list_bounds(app).unwrap()
}

#[tokio::test]
async fn songs_can_be_dragged_into_the_queue_and_within_it() {
    let mut app = demo_app();
    drop(app.update(Message::Play(List::Likes, 0)));
    drop(app.update(Message::Go(Page::Likes)));
    app.now += std::time::Duration::from_secs(1);
    // As large as the simulated window.
    app.size = iced::Size::new(1024.0, 768.0);
    let list = open_queue(&mut app);
    let playing = app.player.queue.current().unwrap().urn.clone();
    let before = coming(&app);
    let at = |row: f32| iced::Point::new(list.x + 80.0, list.y + row * 50.0);
    // The first of the next songs behind the second.
    drag(&mut app, at(0.5), at(2.1));
    assert_eq!(coming(&app)[..2], [before[1].clone(), before[0].clone()]);
    // A liked song in front of all of them.
    let liked = app.list(&List::Likes)[4].title.clone();
    drag(
        &mut app,
        iced::Point::new(420.0, 52.0 + 28.0 + 166.0 + 57.0 * 4.5),
        at(0.1),
    );
    assert_eq!(coming(&app)[0], liked);
    // Dropped elsewhere, nothing happens, and no drag counts as a click.
    let now = coming(&app);
    drag(&mut app, at(0.5), iced::Point::new(400.0, 300.0));
    assert_eq!(coming(&app), now);
    assert_eq!(app.player.queue.current().unwrap().urn, playing);
    let place = app.player.queue.upcoming().next().unwrap().0;
    drop(app.update(Message::Unqueue(place)));
    assert_eq!(coming(&app)[0], now[1]);
}

#[tokio::test]
async fn the_lyrics_button_is_only_there_for_songs_with_lyrics() {
    use crate::app::Panel;
    use crate::lyrics::Lyrics;
    let mut app = demo_app();
    drop(app.update(Message::Play(List::Likes, 0)));
    drop(app.update(Message::ShowPanel(Panel::Lyrics)));
    assert_eq!(app.shown_panel(), Some(Panel::Lyrics));
    app.lyrics = Lyrics::Missing;
    assert!(!app.has_lyrics());
    assert_eq!(app.shown_panel(), None);
    // They come back with the next song that has some.
    app.lyrics = Lyrics::Plain("words".into());
    assert_eq!(app.shown_panel(), Some(Panel::Lyrics));
}

#[tokio::test]
async fn changes_that_do_not_reach_soundcloud_are_told() {
    use crate::api::model::Waiting;
    let mut app = demo_app();
    drop(app.update(Message::Go(Page::Settings)));
    app.now += std::time::Duration::from_secs(1);
    drop(app.update(Message::Synced(Ok(Waiting::default()))));
    assert!(shows(
        &app,
        "Your likes and playlists are on your SoundCloud account"
    ));
    assert!(app.toast.is_none());
    drop(app.update(Message::Synced(Ok(Waiting {
        needs_relogin: true,
        pending_count: 2,
        ..Waiting::default()
    }))));
    assert!(app.toast.is_some());
    assert!(shows(&app, "Sign in again"));
}

#[tokio::test]
async fn syncing_shows_that_it_works_and_what_came_of_it() {
    use crate::api::model::Waiting;
    use crate::app::Syncing;
    let held = Waiting {
        pending_count: 4,
        delayed_count: 4,
        ..Waiting::default()
    };
    let mut app = demo_app();
    drop(app.update(Message::Go(Page::Settings)));
    app.now += std::time::Duration::from_secs(1);
    drop(app.update(Message::Synced(Ok(held.clone()))));
    let line = "The server hasn't sent 4 likes or playlist changes yet";
    assert!(shows(&app, line));
    click(&mut app, "Check");
    assert!(shows(&app, "Checking with the server…"));
    assert!(!shows(&app, "Check") && !shows(&app, line));
    // A check in the background doesn't end it.
    drop(app.update(Message::Synced(Ok(held.clone()))));
    assert!(matches!(app.syncing, Syncing::Busy(_)));
    drop(app.update(Message::SyncTried(Ok(held))));
    assert!(shows(
        &app,
        "Just checked: the server hasn't sent 4 likes or playlist changes yet"
    ));
    // Trying again is only offered where it does something.
    assert!(!shows(&app, "Try again"));
    drop(app.update(Message::SyncTried(Ok(Waiting {
        failed_count: 1,
        ..Waiting::default()
    }))));
    assert!(shows(
        &app,
        "1 like or playlist change did not reach SoundCloud"
    ));
    click(&mut app, "Try again");
    drop(app.update(Message::SyncTried(Err(Error::Status(500)))));
    assert!(matches!(app.syncing, Syncing::Failed(_)) && shows(&app, "Try again"));
    drop(app.update(Message::SyncTried(Ok(Waiting::default()))));
    assert!(shows(
        &app,
        "Synced: everything is on your SoundCloud account"
    ));
}

#[tokio::test]
async fn the_mouse_buttons_page_back_and_forward() {
    use iced::{Event, event::Status, mouse};
    let mut app = demo_app();
    drop(app.update(Message::Go(Page::Likes)));
    let press = |app: &mut App, button| {
        let event = Event::Mouse(mouse::Event::ButtonPressed(button));
        let message = crate::app::heard(event, Status::Captured).unwrap();
        drop(app.update(message));
    };
    press(&mut app, mouse::Button::Back);
    assert_eq!(app.page, Page::Discover);
    press(&mut app, mouse::Button::Forward);
    assert_eq!(app.page, Page::Likes);
}

#[tokio::test]
async fn a_list_shows_only_the_songs_searched_for() {
    let mut app = demo_app();
    drop(app.update(Message::Likes(Ok(Batch {
        collection: many(0, 100),
        next_href: Some("2".into()),
        refreshing: false,
    }))));
    drop(app.update(Message::Go(Page::Likes)));
    app.now += std::time::Duration::from_secs(1);
    drop(app.update(Message::Filter("73 SONG".into())));
    assert!(shows(&app, "Song 73") && !shows(&app, "Song 1"));
    // Songs that were not loaded yet are found too.
    drop(app.update(Message::Filter("song 173".into())));
    drop(app.update(Message::LikesMore(Ok(Batch {
        collection: many(100, 200),
        next_href: None,
        refreshing: false,
    }))));
    assert!(shows(&app, "Song 173"));
    // Typing mistakes are forgiven.
    drop(app.update(Message::Filter("sogn 173".into())));
    assert!(shows(&app, "Song 173") && !shows(&app, "Song 17"));
    // It plays from the whole list.
    let at = app.matches(&List::Likes)[0];
    drop(app.update(Message::Play(List::Likes, at)));
    assert_eq!(app.player.queue.current().unwrap().title, "Song 173");
    drop(app.update(Message::Filter("nothing like it".into())));
    assert!(shows(&app, "No song found"));
    drop(app.update(Message::Go(Page::Library)));
    app.now += std::time::Duration::from_secs(1);
    drop(app.update(Message::Filter("song 173".into())));
    assert!(shows(&app, "Song 173") && !shows(&app, "Song 0"));
    drop(app.update(Message::Go(Page::Playlists)));
    assert!(app.filter.is_empty());
    app.now += std::time::Duration::from_secs(1);
    let names: Vec<_> = app.playlists.ready().unwrap()[..2]
        .iter()
        .map(|playlist| playlist.title.clone())
        .collect();
    drop(app.update(Message::Filter(names[0].to_uppercase())));
    assert!(shows(&app, &names[0]) && !shows(&app, &names[1]));
}

#[tokio::test]
async fn search_has_tabs_for_playlists_and_albums() {
    let mut app = demo_app();
    app.query = "e".into();
    drop(app.update(Message::Search));
    drop(app.update(Message::Results(
        1,
        Ok(Batch {
            collection: demo::likes(),
            next_href: None,
            refreshing: false,
        }),
    )));
    app.now += std::time::Duration::from_secs(1);
    click(&mut app, "Albums");
    drop(app.update(Message::Found(1, Ok(demo::albums()))));
    assert!(shows(&app, "Late night") && !shows(&app, "Focus"));
    // An old answer doesn't replace a new search.
    drop(app.update(Message::Found(0, Ok(Vec::new()))));
    app.find = crate::app::Find::Playlists;
    assert!(shows(&app, "Focus") && !shows(&app, "Late night"));
}

#[tokio::test]
async fn songs_loaded_ahead_keep_their_waveform() {
    let mut app = demo_app();
    drop(app.update(Message::Play(List::Likes, 0)));
    let peaks = || Some(vec![0.5; 4].into());
    let near: Vec<String> = app
        .player
        .queue
        .ahead(3)
        .into_iter()
        .map(|t| t.urn)
        .collect();
    let current = app.player.queue.current().unwrap().urn.clone();
    for urn in near.iter().chain([&current]) {
        drop(app.update(Message::Peaks(urn.clone(), peaks())));
    }
    for other in 0..60 {
        drop(app.update(Message::Peaks(format!("other {other}"), peaks())));
    }
    assert!(app.peaks(&current).is_some());
    let place = app.player.queue.upcoming().nth(1).unwrap().0;
    drop(app.update(Message::Jump(place)));
    let current = &app.player.queue.current().unwrap().urn;
    assert!(app.peaks(current).is_some());
}

#[tokio::test]
async fn a_click_on_a_song_opens_its_page_without_playing_it() {
    let mut app = demo_app();
    click(&mut app, "Likes");
    app.now += std::time::Duration::from_secs(1);
    click(&mut app, "Glass Harbour");
    let urn = demo::likes()[2].urn.clone();
    assert_eq!(app.page, Page::Song(urn.clone()));
    assert!(app.player.queue.current().is_none());
    app.now += std::time::Duration::from_secs(1);
    assert!(shows(&app, "Loading comments…"));
    drop(app.update(Message::SongInfo(
        urn.clone(),
        Ok(demo::song(&urn).unwrap()),
    )));
    drop(app.update(Message::SongSimilar(urn.clone(), Ok(demo::related()))));
    let page = |comments: Vec<_>, next: Option<&str>| {
        Ok(Batch {
            collection: comments,
            next_href: next.map(str::to_owned),
            refreshing: false,
        })
    };
    let all = demo::comments();
    drop(app.update(Message::Comments(
        urn.clone(),
        page(all[..2].to_vec(), Some("2")),
    )));
    assert!(shows(&app, "14 Mar 2026") || shows(&app, "Tidewater Club  ·  14 Mar 2026  ·  4:02"));
    assert!(shows(&app, "Similar songs"));
    // The next page repeats one, as a new comment moved them all.
    drop(app.update(Message::MoreComments));
    drop(app.update(Message::CommentsMore(
        urn.clone(),
        page(all[1..].to_vec(), None),
    )));
    let song = &app.songs[&urn];
    assert_eq!(song.comments.ready().unwrap().len(), all.len());
    assert!(song.comments_next.is_none());
    // Playing it goes on with songs like it.
    click(&mut app, "Play");
    assert_eq!(app.player.queue.current().unwrap().urn, urn);
    assert!(app.player.queue.coming() > 3);
    drop(app.update(Message::Back));
    assert_eq!(app.page, Page::Likes);
}

#[tokio::test]
async fn a_failed_song_page_can_be_tried_again() {
    let mut app = demo_app();
    let track = demo::likes()[1].clone();
    let urn = track.urn.clone();
    drop(app.update(Message::OpenSong(track)));
    app.now += std::time::Duration::from_secs(1);
    let refused = || crate::api::Error::Status(500);
    drop(app.update(Message::SongInfo(urn.clone(), Err(refused()))));
    drop(app.update(Message::Comments(urn, Err(refused()))));
    assert!(shows(&app, "Night Bus Home"));
    click(&mut app, "Try again");
    assert!(shows(&app, "Loading comments…"));
}

#[tokio::test]
async fn a_discover_section_can_be_shuffled() {
    let mut app = demo_app();
    app.shelves = vec![crate::app::Shelf {
        title: "New".into(),
        tracks: crate::app::Remote::Ready(demo::feed()),
    }];
    drop(app.update(Message::Go(Page::Discover)));
    drop(app.update(Message::PlayAll(List::Shelf(0), true)));
    let section = app.list(&List::Shelf(0));
    let queue = &app.player.queue;
    assert!(queue.shuffle && !section.is_empty());
    assert_eq!(queue.coming() + 1, section.len());
    assert!(section.contains(queue.current().unwrap()));
}

#[tokio::test]
async fn the_scrollbar_moves_the_page_and_ends_above_the_player_bar() {
    use crate::widgets::rail::Reach;
    let mut app = demo_app();
    drop(app.update(Message::Play(List::Likes, 0)));
    drop(app.update(Message::Go(Page::Likes)));
    app.now += std::time::Duration::from_secs(1);
    drop(app.update(Message::Scrolled(Reach {
        offset: 0.0,
        content: 1300.0,
        view: 709.0,
    })));
    // Low on the scrollbar, just above the bar.
    click_at(
        &mut app,
        iced::Point::new(1024.0 - 7.0 - 6.0, 768.0 - 7.0 - 46.0 - 8.0),
    );
    assert!(app.reach.offset > 580.0, "{:?}", app.reach);
    // In the bar itself, the page stays where it is.
    let before = app.reach.offset;
    click_at(
        &mut app,
        iced::Point::new(1024.0 - 7.0 - 6.0, 768.0 - 7.0 - 20.0),
    );
    assert_eq!(app.reach.offset, before);
}

#[tokio::test]
async fn the_song_of_an_open_menu_stays_marked_where_it_was_clicked() {
    let mut app = demo_app();
    app.size = iced::Size::new(1024.0, 768.0);
    drop(app.update(Message::Play(List::Likes, 0)));
    let queue = open_queue(&mut app);
    let track = app.player.queue.peek().unwrap().clone();
    let other = app.player.queue.current().unwrap().clone();
    for (at, in_queue) in [
        (iced::Point::new(400.0, 400.0), false),
        (iced::Point::new(queue.x + 50.0, queue.y + 20.0), true),
    ] {
        drop(app.update(Message::Pressed(at)));
        drop(app.update(Message::Popup(Popup::Track(track.clone(), None))));
        assert!(app.menu_is_for(&track, in_queue));
        assert!(!app.menu_is_for(&track, !in_queue));
        assert!(!app.menu_is_for(&other, in_queue));
        drop(app.update(Message::ClosePopup));
        assert!(!app.menu_is_for(&track, in_queue));
    }
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn the_window_buttons_work_on_every_page_and_in_the_big_player() {
    let mut app = demo_app();
    drop(app.update(Message::Play(List::Likes, 0)));
    for (big, middle) in [(false, 26.0), (true, views::now_playing::TOP / 2.0)] {
        if big {
            drop(app.update(Message::ToggleNowPlaying));
        }
        app.now += std::time::Duration::from_secs(2);
        let pressed = |x: f32| {
            let mut ui = ui(&app);
            ui.point_at(iced::Point::new(x, middle));
            ui.simulate(iced_test::simulator::click());
            ui.into_messages().collect::<Vec<_>>()
        };
        let has = |all: Vec<Message>, wanted: fn(&Message) -> bool| {
            // Nothing behind them hears the click, so the window isn't dragged.
            assert!(!all.iter().any(|one| matches!(one, Message::DragWindow)));
            all.iter().any(wanted)
        };
        assert!(has(pressed(26.0), |one| matches!(one, Message::HideApp)));
        assert!(has(pressed(50.0), |one| matches!(one, Message::Minimize)));
        assert!(has(pressed(74.0), |one| matches!(one, Message::FullScreen)));
    }
}

#[tokio::test]
async fn after_a_restart_the_last_song_waits_where_it_was_left() {
    use crate::store::{Kept, Place, Session};
    let songs = demo::likes();
    let session = || Session {
        songs: songs.iter().map(Kept::from).collect(),
        at: 2,
        ..Session::default()
    };
    let place = |urn: &str| Place {
        urn: urn.into(),
        seconds: 61.0,
    };
    let mut app = demo_app();
    drop(app.restore(session(), &place(&songs[2].urn)));
    assert_eq!(app.player.phase, Phase::Idle);
    assert_eq!(app.position(), 61.0);
    assert!(shows(&app, "1:01") && !shows(&app, "Nothing playing"));
    // It can be moved before it plays, and goes on from there.
    app.seek(30.0);
    drop(app.update(Message::Toggle));
    assert_eq!(app.player.queue.current().unwrap().urn, songs[2].urn);
    assert_eq!(app.position(), 30.0);
    // The place of another song doesn't count, and a lost file brings nothing back.
    let mut app = demo_app();
    drop(app.restore(session(), &place("other")));
    assert_eq!(app.position(), 0.0);
    let gone = crate::api::model::Track {
        local: Some("/nowhere/gone.mp3".into()),
        ..songs[0].clone()
    };
    let mut app = demo_app();
    let session = Session {
        songs: vec![Kept::from(&gone)],
        ..Session::default()
    };
    drop(app.restore(session, &place(&gone.urn)));
    assert!(app.player.queue.current().is_none());
}

#[tokio::test]
async fn a_song_page_plays_from_any_place_on_its_waveform() {
    let mut app = demo_app();
    let songs = demo::likes();
    let (first, other) = (songs[0].clone(), songs[1].clone());
    drop(app.update(Message::OpenSong(other.clone())));
    // Dragging shows the place, letting go plays from there.
    drop(app.update(Message::Aim(other.urn.clone(), 50.0)));
    assert!(shows(&app, "0:50") && app.player.queue.current().is_none());
    drop(app.update(Message::Aim(other.urn.clone(), 70.0)));
    drop(app.update(Message::AimEnd));
    assert!(app.player.is_current(&other.urn));
    assert_eq!((app.player.phase, app.position()), (Phase::Loading, 70.0));
    // Another song's page doesn't touch what plays until it is used.
    drop(app.update(Message::OpenSong(first.clone())));
    assert!(app.player.is_current(&other.urn));
    drop(app.update(Message::PlayAt(first.urn.clone(), 12.0)));
    assert!(app.player.is_current(&first.urn));
    assert_eq!(app.position(), 12.0);
}

#[tokio::test]
async fn a_picture_on_the_waveform_plays_from_its_comment() {
    let mut app = demo_app();
    let track = demo::likes()[1].clone();
    let urn = track.urn.clone();
    drop(app.update(Message::OpenSong(track.clone())));
    let page = Batch {
        collection: demo::comments(),
        next_href: None,
        refreshing: false,
    };
    drop(app.update(Message::Comments(urn.clone(), Ok(page))));
    drop(app.update(Message::Shape(track.clone(), Some([0.5; 80].into()))));
    assert!(app.peaks(&urn).is_some());
    app.now += std::time::Duration::from_secs(1);
    let along = 131_000.0 / track.duration as f32;
    // The second comment is about 2:11. Its picture is on the lower half of the wave,
    // which is 748 wide in the simulator's window.
    let hit = [360.0, 368.0, 376.0, 384.0, 392.0].into_iter().any(|y| {
        let mut ui = ui(&app);
        ui.point_at(iced::Point::new(238.0 + 748.0 * along, y));
        ui.simulate(iced_test::simulator::click());
        let mut messages = ui.into_messages();
        messages.any(|one| matches!(one, Message::PlayAt(_, at) if at == 131.0))
    });
    assert!(hit);
    // Leaving the page forgets which one was under the mouse.
    drop(app.update(Message::Point(Some(1))));
    drop(app.update(Message::Go(Page::Likes)));
    assert_eq!(app.pointed, None);
}

/// Where the player bar's waveform is among all widgets, with the kinds of those around it.
fn place_of_the_waveform(app: &App) -> Vec<(usize, iced::advanced::widget::tree::Tag)> {
    use iced::advanced::widget::Tree;
    use iced::advanced::widget::tree::{State, Tag};
    fn find(tree: &Tree, path: &mut Vec<(usize, Tag)>) -> bool {
        if let State::Some(state) = &tree.state
            && state.is::<crate::widgets::waveform::State>()
        {
            return true;
        }
        for (index, child) in tree.children.iter().enumerate() {
            path.push((index, child.tag));
            if find(child, path) {
                return true;
            }
            path.pop();
        }
        false
    }
    let mut path = Vec::new();
    assert!(find(&Tree::new(views::view(app).as_widget()), &mut path));
    path
}

#[tokio::test]
async fn nothing_that_opens_makes_the_waveform_start_over() {
    let mut app = demo_app();
    drop(app.update(Message::Play(List::Likes, 0)));
    app.now += std::time::Duration::from_secs(2);
    let place = place_of_the_waveform(&app);
    let halfway = std::time::Duration::from_millis(90);
    let mut same = |message: Message, name: &str| {
        app.now += std::time::Duration::from_secs(2);
        let late = app.now;
        drop(app.update(message));
        app.now = late;
        for step in 0..4 {
            assert_eq!(place_of_the_waveform(&app), place, "{name}, step {step}");
            app.now += halfway;
        }
    };
    same(Message::ToggleQueue, "queue opens");
    same(Message::ToggleQueue, "queue closes");
    same(Message::ToggleSidebar, "sidebar closes");
    same(Message::ToggleSidebar, "sidebar opens");
    let menu = Popup::Track(demo::likes()[1].clone(), None);
    same(Message::Popup(menu), "menu opens");
    same(Message::ClosePopup, "menu closes");
    let wave = iced::Rectangle::with_size(iced::Size::new(300.0, 22.0));
    let peek = crate::widgets::waveform::Peek { at: 9.0, wave };
    same(Message::Peek(Some(peek)), "time shows");
    same(Message::Peek(None), "time goes");
    let song = demo::likes()[3].clone();
    let at = iced::Point::new(500.0, 300.0);
    same(Message::Drag(song.clone(), None, at), "song is dragged");
    same(Message::Dropped, "song is dropped");
    same(Message::PlayNext(song), "note shows");
    same(Message::Go(Page::Settings), "page changes");
    same(Message::Next, "next song");
    same(Message::Toggle, "pause");
}
