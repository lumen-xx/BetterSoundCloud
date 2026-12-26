use iced::widget::{button, column, container, row, slider, space};
use iced::{Alignment, Element, Fill};
use lucide_icons::Icon;

use super::rows;
use crate::app::{App, Message, Panel};
use crate::player::Phase;
use crate::queue::Repeat;
use crate::theme::{self, ACCENT, FAINT, MUTED, TEXT, icon, icon_button, label, line, sides};

pub fn view(app: &App) -> Element<'_, Message> {
    let track = app.player.queue.current();
    let song: Element<'_, Message> = match track {
        Some(track) => {
            let artist = match app.player.buffering() {
                Some(progress) if progress < 1.0 => format!("Loading {:.0}%", progress * 100.0),
                Some(_) => "Starting…".into(),
                None if track.is_local() || track.permalink_url.is_empty() => {
                    track.artist().to_owned()
                }
                None => format!("{} on SoundCloud", track.artist()),
            };
            row![
                button(
                    row![
                        rows::cover(app, track.artwork(), 46.0, 6.0),
                        column![
                            line(track.title.as_str(), 13.5, TEXT),
                            line(artist, 12.0, MUTED)
                        ]
                        .spacing(3),
                    ]
                    .spacing(11)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::ToggleNowPlaying)
                .padding(5)
                .width(Fill)
                .style(|_, status| theme::ghost(status, 9.0)),
                rows::heart(app, track, 15.0),
            ]
            .spacing(2)
            .align_y(Alignment::Center)
            .into()
        }
        None => container(label("Nothing playing", 13.0, FAINT))
            .padding(sides(0.0, 8.0))
            .into(),
    };

    let muted = app.settings.volume == 0.0;
    let side = row![
        space::horizontal(),
        icon_button(Icon::MicVocal, 15.0, MUTED)
            .on_press_maybe(track.map(|_| Message::ShowPanel(Panel::Lyrics))),
        icon_button(Icon::ListMusic, 15.0, MUTED)
            .on_press_maybe(track.map(|_| Message::ShowPanel(Panel::Queue))),
        icon_button(
            if muted { Icon::VolumeX } else { Icon::Volume2 },
            15.0,
            MUTED
        )
        .on_press(Message::Mute),
        volume(app),
    ]
    .spacing(2)
    .align_y(Alignment::Center);

    container(
        row![
            container(song).width(Fill),
            column![controls(app, 15.0), timeline(app, ACCENT)]
                .spacing(3)
                .align_x(Alignment::Center)
                .width(420),
            container(side).width(Fill),
        ]
        .spacing(18)
        .align_y(Alignment::Center),
    )
    .padding(sides(9.0, 14.0))
    .width(Fill)
    .style(|_| {
        let mut style = theme::filled(theme::black(0.28), 0.0);
        style.border = iced::Border {
            radius: iced::border::bottom(10.0),
            ..iced::Border::default()
        };
        style
    })
    .into()
}

pub fn volume(app: &App) -> Element<'_, Message> {
    slider(0.0..=1.0, app.settings.volume, Message::Volume)
        .on_release(Message::VolumeEnd)
        .step(0.01)
        .width(92)
        .height(18)
        .style(|_, status| theme::track_slider(status, theme::white(0.75)))
        .into()
}

pub fn controls(app: &App, size: f32) -> Element<'_, Message> {
    let playing =
        matches!(app.player.phase, Phase::Playing | Phase::Loading) && !app.player.is_paused();
    let queue = &app.player.queue;
    let tone = |on: bool| if on { ACCENT } else { MUTED };
    let repeat = if queue.repeat == Repeat::One {
        Icon::Repeat1
    } else {
        Icon::Repeat
    };
    row![
        icon_button(Icon::Shuffle, size - 1.0, tone(queue.shuffle)).on_press(Message::Shuffle),
        icon_button(Icon::SkipBack, size + 1.0, TEXT).on_press(Message::Previous),
        button(
            container(icon(
                if playing { Icon::Pause } else { Icon::Play },
                size + 1.0,
                theme::WINDOW
            ))
            .center(Fill),
        )
        .on_press(Message::Toggle)
        .width(size * 2.25)
        .height(size * 2.25)
        .padding(0)
        .style(|_, status| theme::round(status)),
        icon_button(Icon::SkipForward, size + 1.0, TEXT).on_press(Message::Next),
        icon_button(repeat, size - 1.0, tone(queue.repeat != Repeat::Off))
            .on_press(Message::Repeat),
    ]
    .spacing(size * 0.6)
    .align_y(Alignment::Center)
    .into()
}

pub fn timeline(app: &App, color: iced::Color) -> Element<'_, Message> {
    let position = app.position();
    let duration = app.player.duration.max(0.1);
    row![
        container(label(rows::time(position), 11.0, MUTED)).align_right(40),
        slider(0.0..=duration, position.min(duration), Message::SeekDrag)
            .on_release(Message::SeekEnd)
            .step(0.1)
            .height(16)
            .style(move |_, status| theme::track_slider(status, color)),
        container(label(rows::time(app.player.duration), 11.0, MUTED)).width(40),
    ]
    .spacing(9)
    .align_y(Alignment::Center)
    .into()
}
