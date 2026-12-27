use iced::widget::{button, column, container, hover, row, space, stack};
use iced::{Alignment, Color, Element, Fill, Size, Vector};
use lucide_icons::Icon;

use super::rows;
use crate::app::{App, Message};
use crate::player::Phase;
use crate::queue::Repeat;
use crate::theme::{self, FAINT, MUTED, TEXT, icon, icon_button, label, line, sides};
use crate::widgets::controls;
use crate::widgets::fitted::running;
use crate::widgets::frost::Frost;
use crate::widgets::motion::motion;
use crate::widgets::waveform::Waveform;

pub const HEIGHT: f32 = 46.0;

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
                let shine = container(space())
                    .width(edge)
                    .height(edge)
                    .style(move |_| theme::filled(theme::white(if lit { 0.14 } else { 0.0 }), 4.0));
                let (title, name) = if lit {
                    (Color::WHITE, TEXT)
                } else {
                    (theme::blend(MUTED, TEXT, 0.75), MUTED)
                };
                container(
                    row![
                        stack![rows::cover(app, track.artwork(), edge, 4.0), shine],
                        column![
                            running(track.title.clone(), 12.5, title, theme::FONT),
                            line(artist.clone(), 11.0, name)
                        ]
                        .spacing(1),
                    ]
                    .spacing(9)
                    .align_y(Alignment::Center),
                )
                .width(Fill)
            };
            let below = app.size.height - super::EDGE - HEIGHT;
            let chosen = app.menu_at.y > below && app.menu_is_for(track, false);
            row![
                // Lights up the cover and the text, without a background.
                rows::with_menu(
                    button(hover(song(chosen), song(true)))
                        .on_press(Message::ToggleNowPlaying)
                        .padding(4)
                        .width(Fill)
                        .style(|_, _| button::Style::default()),
                    track
                ),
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

    let queue = if app.queue_side.value() {
        super::accent(app)
    } else {
        MUTED
    };
    let side = row![
        icon_button(Icon::ListMusic, 14.0, queue).on_press(Message::ToggleQueue),
        volume(app, (app.size.width * 0.1).clamp(80.0, 130.0)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let content = container(
        row![
            controls(app, 12.5),
            container(song).width((app.size.width * 0.145).clamp(130.0, 190.0)),
            container(timeline(app)).width(Fill),
            side,
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .padding(sides(0.0, 10.0))
    .width(Fill)
    .center_y(HEIGHT);
    let glass = Frost::bar(theme::BAR, 0.84, iced::border::bottom(11.0));
    stack![glass, content].height(HEIGHT).into()
}

/// The time under the mouse, above the bar.
pub fn peek(app: &App) -> Option<Element<'_, Message>> {
    const SIZE: Size = Size::new(48.0, 25.0);
    let peek = app.peek.filter(|_| !app.open.value())?;
    let wave = peek.wave;
    let along = (peek.at / app.player.duration.max(0.001)).clamp(0.0, 1.0) as f32;
    let bar = wave.center_y() - HEIGHT / 2.0;
    let time = container(label(rows::time(peek.at), 11.5, TEXT).font(theme::MEDIUM))
        .center(Fill)
        .style(|_| {
            let mut style = theme::filled(Color::TRANSPARENT, 7.0);
            style.border = theme::border(1.0, theme::white(0.1), 7.0);
            style
        });
    let bubble = stack![Frost::bubble(theme::BAR, 0.55, 7.0.into()), time]
        .width(SIZE.width)
        .height(SIZE.height);
    let left = wave.x + wave.width * along - SIZE.width / 2.0;
    let bubble = motion(bubble).offset(Vector::new(left, bar - 7.0 - SIZE.height));
    Some(bubble.into())
}

pub fn volume(app: &App, width: f32) -> Element<'_, Message> {
    controls::slider(
        0.0..=1.0,
        app.settings.volume,
        0.01,
        false,
        theme::with_alpha(super::accent(app), 0.9),
        width,
        Message::Volume,
        Some(Message::VolumeEnd),
    )
}

pub fn controls(app: &App, size: f32) -> Element<'_, Message> {
    let playing =
        matches!(app.player.phase, Phase::Playing | Phase::Loading) && !app.player.is_paused();
    let queue = &app.player.queue;
    let tone = |on: bool| {
        if on {
            super::accent(app)
        } else {
            theme::white(0.6)
        }
    };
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
    let loaded = app.player.is_shown();
    let current = app.player.queue.current();
    Waveform {
        peaks: current
            .filter(|_| loaded)
            .and_then(|track| app.peaks(&track.urn))
            .cloned(),
        position: app.position(),
        duration: if loaded { app.player.duration } else { 0.0 },
        color,
        detailed,
        drag: Box::new(Message::SeekDrag),
        release: Message::SeekEnd,
        peek: (!detailed).then(|| Box::new(Message::Peek) as _),
    }
    .view(height)
}

fn timeline(app: &App) -> Element<'_, Message> {
    row![
        container(label(rows::time(app.position()), 11.0, MUTED)).align_right(34),
        waveform(app, theme::accent(), false, 22.0),
        container(label(rows::time(app.player.duration), 11.0, MUTED)).width(34),
    ]
    .spacing(7)
    .align_y(Alignment::Center)
    .into()
}
