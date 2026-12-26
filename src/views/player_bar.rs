use iced::widget::{button, column, container, hover, row, space, stack};
use iced::{Alignment, Color, Element, Fill};
use lucide_icons::Icon;

use super::rows;
use crate::app::{App, Message, Panel};
use crate::player::Phase;
use crate::queue::Repeat;
use crate::theme::{self, ACCENT, FAINT, MUTED, TEXT, icon, icon_button, label, line, sides};
use crate::widgets::controls;
use crate::widgets::waveform::Waveform;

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
            let song = |lit: bool| {
                let edge = 32.0;
                let shine = container(space()).width(edge).height(edge).style(move |_| {
                    let mut style = theme::filled(theme::white(if lit { 0.14 } else { 0.0 }), 4.0);
                    if lit {
                        style.border = theme::border(1.5, ACCENT, 4.0);
                    }
                    style
                });
                let (title, name) = if lit {
                    (Color::WHITE, TEXT)
                } else {
                    (theme::blend(MUTED, TEXT, 0.75), MUTED)
                };
                container(
                    row![
                        stack![rows::cover(app, track.artwork(), edge, 4.0), shine],
                        column![
                            line(track.title.as_str(), 12.5, title),
                            line(artist.clone(), 11.0, name)
                        ]
                        .spacing(1),
                    ]
                    .spacing(9)
                    .align_y(Alignment::Center),
                )
                .width(Fill)
                .style(|_| theme::filled(theme::BAR, 0.0))
            };
            row![
                // Lights up the cover and the text, without a background.
                button(hover(song(false), song(true)))
                    .on_press(Message::ToggleNowPlaying)
                    .padding(4)
                    .width(Fill)
                    .style(|_, _| button::Style::default()),
                rows::heart(app, track, 13.0),
            ]
            .spacing(2)
            .align_y(Alignment::Center)
            .into()
        }
        None => container(label("Nothing playing", 13.0, FAINT))
            .padding(sides(0.0, 8.0))
            .into(),
    };

    let side = row![
        icon_button(Icon::MicVocal, 14.0, MUTED)
            .on_press_maybe(track.map(|_| Message::ShowPanel(Panel::Lyrics))),
        icon_button(Icon::ListMusic, 14.0, MUTED)
            .on_press_maybe(track.map(|_| Message::ShowPanel(Panel::Queue))),
        volume(app, 70.0),
    ]
    .spacing(0)
    .align_y(Alignment::Center);

    container(
        row![
            controls(app, 12.5),
            container(song).width(iced::FillPortion(2)),
            container(timeline(app)).width(iced::FillPortion(3)),
            side,
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .padding(sides(0.0, 10.0))
    .width(Fill)
    .center_y(46)
    .style(|_| {
        let mut style = theme::filled(theme::BAR, 0.0);
        style.border.radius = iced::border::bottom(11.0);
        style
    })
    .into()
}

pub fn volume(app: &App, width: f32) -> Element<'_, Message> {
    let glyph = match app.settings.volume {
        0.0 => Icon::VolumeX,
        volume if volume < 0.5 => Icon::Volume1,
        _ => Icon::Volume2,
    };
    row![
        icon_button(glyph, 15.0, MUTED).on_press(Message::Mute),
        controls::slider(
            0.0..=1.0,
            app.settings.volume,
            0.01,
            false,
            theme::white(0.85),
            width,
            Message::Volume,
            Some(Message::VolumeEnd),
        ),
    ]
    .spacing(3)
    .align_y(Alignment::Center)
    .into()
}

pub fn controls(app: &App, size: f32) -> Element<'_, Message> {
    let playing =
        matches!(app.player.phase, Phase::Playing | Phase::Loading) && !app.player.is_paused();
    let queue = &app.player.queue;
    let tone = |on: bool| if on { ACCENT } else { theme::white(0.6) };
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

/// The song itself as the seek bar.
pub fn waveform(app: &App, color: Color, detailed: bool, height: f32) -> Element<'_, Message> {
    let loaded = app.player.phase != Phase::Idle;
    Waveform {
        peaks: app.peaks().filter(|_| loaded).cloned(),
        position: app.position(),
        duration: if loaded { app.player.duration } else { 0.0 },
        color,
        detailed,
        drag: Box::new(Message::SeekDrag),
        release: Message::SeekEnd,
    }
    .view(height)
}

fn timeline(app: &App) -> Element<'_, Message> {
    row![
        container(label(rows::time(app.position()), 11.0, MUTED)).align_right(34),
        waveform(app, ACCENT, false, 22.0),
        container(label(rows::time(app.player.duration), 11.0, MUTED)).width(34),
    ]
    .spacing(7)
    .align_y(Alignment::Center)
    .into()
}
