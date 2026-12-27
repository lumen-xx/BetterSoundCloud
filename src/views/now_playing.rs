//! The full-window player: shapes that move to the music in the colours of the cover, the
//! song's waveform, and lyrics or the queue.

use iced::widget::{Column, button, column, container, image, mouse_area, opaque, pin, row, stack};
use iced::{Alignment, Color, ContentFit, Element, Fill, Point};
use lucide_icons::Icon;

use super::{player_bar, rows};
use crate::app::{App, Message, Panel, Popup};
use crate::lyrics::{self, Line, Lyrics};
use crate::store::Scene;
use crate::theme::{self, MUTED, TEXT, icon, icon_button, label, scrolled, sides, strong};
use crate::widgets::blobs::{Blobs, blobs};
use crate::widgets::controls::switch;

const LYRIC_SIZE: f32 = 25.0;
const LYRIC_LINE: f32 = 33.0;
const LYRIC_GAP: f32 = 17.0;
const TOP: f32 = 54.0;
const SIDE: f32 = 40.0;
const BOTTOM: f32 = 26.0;
const GAP: f32 = 16.0;
const WORDS: f32 = 56.0;
const WAVE: f32 = 78.0;
const BUTTONS: f32 = 44.0;
const VOLUME: f32 = 28.0;
/// Everything below the cover.
const BELOW: f32 = WORDS + WAVE + BUTTONS + VOLUME + GAP * 4.0;

fn cover_edge(app: &App) -> f32 {
    let wide = if app.panel.is_some() { 0.33 } else { 0.42 };
    (app.size.width * wide)
        .min(app.size.height - TOP - BOTTOM - BELOW - 12.0)
        .clamp(170.0, 460.0)
}

fn song_width(app: &App) -> f32 {
    cover_edge(app).max(330.0)
}

fn panel_width(app: &App) -> f32 {
    (app.size.width * 0.44).clamp(320.0, 640.0)
}

/// The middle of the cover, where some of the shapes start from.
fn cover_center(app: &App) -> Point {
    let panel = match app.panel {
        Some(_) => panel_width(app) + 20.0,
        None => 0.0,
    };
    let middle = TOP + (app.size.height - TOP - BOTTOM) / 2.0;
    Point::new(
        SIDE + (app.size.width - SIDE * 2.0 - panel) / 2.0,
        middle - (BELOW + cover_edge(app)) / 2.0 + cover_edge(app) / 2.0,
    )
}

/// The scene's name between two arrows; the name opens the whole choice.
fn scene_switcher(app: &App) -> Element<'_, Message> {
    let scene = app.settings.scene;
    let arrow = |glyph, by| {
        icon_button(glyph, 14.0, theme::white(0.7)).on_press(Message::Scene(scene.step(by)))
    };
    let name =
        button(container(label(format!("{scene:?}"), 12.5, TEXT).font(theme::MEDIUM)).center(Fill))
            .width(84)
            .height(28)
            .padding(0)
            .on_press(Message::ToggleScenes)
            .style(|_, status| theme::ghost(status, 100.0));
    container(
        row![
            arrow(Icon::ChevronLeft, -1),
            name,
            arrow(Icon::ChevronRight, 1),
        ]
        .align_y(Alignment::Center),
    )
    .padding(3)
    .style(|_| theme::filled(theme::black(0.34), 100.0))
    .into()
}

fn scene_menu(app: &App) -> Element<'_, Message> {
    let choice = |scene: Scene| {
        let chosen = app.settings.scene == scene;
        button(
            container(
                label(
                    format!("{scene:?}"),
                    13.0,
                    if chosen {
                        theme::ON_ACCENT
                    } else {
                        theme::white(0.8)
                    },
                )
                .font(theme::MEDIUM),
            )
            .center(Fill),
        )
        .width(Fill)
        .height(34)
        .padding(0)
        .on_press(Message::Scene(scene))
        .style(move |_, status| {
            let mut style = theme::ghost(status, 9.0);
            if chosen {
                style.background = Some(TEXT.into());
            }
            style
        })
        .into()
    };
    let rows = Scene::ALL.chunks(3).map(|scenes| {
        row(scenes.iter().map(|scene| choice(*scene)))
            .spacing(6)
            .into()
    });
    let menu = container(
        column![
            Column::with_children(rows).spacing(6),
            row![
                label("Next one with every song", 13.0, TEXT).width(Fill),
                switch(app.settings.scene_per_song, Message::ScenePerSong),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(14),
    )
    .padding(12)
    .width(324)
    .style(theme::popup);
    stack![
        mouse_area(container(iced::widget::space()).width(Fill).height(Fill))
            .on_press(Message::ToggleScenes),
        container(opaque(menu))
            .center_x(Fill)
            .padding(iced::Padding::ZERO.top(TOP - 2.0)),
    ]
    .into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let tools = container(
        row![
            icon_button(Icon::MicVocal, 15.0, tone(app, Panel::Lyrics))
                .on_press(Message::ShowPanel(Panel::Lyrics)),
            icon_button(Icon::ListMusic, 15.0, tone(app, Panel::Queue))
                .on_press(Message::ShowPanel(Panel::Queue)),
            icon_button(Icon::ChevronDown, 17.0, TEXT).on_press(Message::ToggleNowPlaying),
        ]
        .spacing(2)
        .align_y(Alignment::Center),
    )
    .padding(sides(2.0, 5.0))
    .style(|_| theme::filled(theme::black(0.28), 100.0));
    let header = stack![
        container(scene_switcher(app)).center(Fill),
        container(tools).align_right(Fill).center_y(Fill),
    ];

    let mut body = row![container(song(app)).center(Fill)];
    if let Some(panel) = app.panel {
        let content = match panel {
            Panel::Lyrics => lyrics_view(app),
            Panel::Queue => container(queue_view(app))
                .padding(20)
                .height(Fill)
                .style(|_| theme::filled(theme::black(0.34), 16.0))
                .into(),
        };
        body = body.push(container(content).width(panel_width(app)).height(Fill));
    }

    stack![
        backdrop(app),
        column![
            mouse_area(container(header).height(TOP).padding(sides(0.0, 16.0)))
                .on_press(Message::DragWindow)
                .on_double_click(Message::ZoomWindow),
            container(body.spacing(20)).padding(iced::Padding {
                right: SIDE,
                bottom: BOTTOM,
                left: SIDE,
                top: 0.0
            }),
        ],
        app.scene_menu.then(|| scene_menu(app)),
    ]
    .into()
}

fn tone(app: &App, panel: Panel) -> Color {
    if app.panel == Some(panel) {
        TEXT
    } else {
        theme::white(0.5)
    }
}

/// The colours of the cover, blending from the last song's.
pub fn tones(app: &App) -> [Color; 3] {
    let before = app
        .previous_art
        .as_ref()
        .map_or(theme::TONES, |art| art.tones);
    // Keeps the last colours until the new cover is there.
    let now = app.current_art().map_or(before, |art| art.tones);
    let fade = app.art_fade.interpolate(0.0, 1.0, app.now);
    [0, 1, 2].map(|tone| theme::blend(before[tone], now[tone], fade))
}

fn backdrop(app: &App) -> Element<'_, Message> {
    let colors = tones(app);
    let base = theme::blend(colors[0], Color::BLACK, 0.5);
    let shade = if app.panel.is_some() { 0.4 } else { 0.16 };
    stack![
        // Also what shows when there is no graphics card for the shapes.
        container(iced::widget::space())
            .width(Fill)
            .height(Fill)
            .style(move |_| theme::filled(base, 0.0)),
        blobs(Blobs {
            from: app.scene_from,
            to: app.settings.scene,
            blend: app.scene_fade.interpolate(0.0, 1.0, app.now),
            flow: app.flow,
            center: cover_center(app),
            radius: cover_edge(app) / 2.0,
            colors,
            bars: app.player.bars,
            bass: app.player.bass(),
        }),
        container(iced::widget::space())
            .width(Fill)
            .height(Fill)
            .style(move |_| theme::filled(theme::black(shade), 0.0)),
    ]
    .into()
}

fn song(app: &App) -> Element<'_, Message> {
    let Some(track) = app.player.queue.current() else {
        return strong("Nothing playing", 20.0).into();
    };
    let edge = cover_edge(app);
    // Grows with the bass and settles smaller while paused.
    let resting = if app.player.is_paused() { 0.93 } else { 0.965 };
    let size = edge * (resting + app.player.bass().min(1.0) * 0.035);
    let picture: Element<'_, Message> = match app.current_art() {
        Some(art) => image(art.cover.clone())
            .width(size)
            .height(size)
            .content_fit(ContentFit::Cover)
            .border_radius(14.0)
            .into(),
        None => container(icon(Icon::Music, 60.0, theme::white(0.4)))
            .center(size)
            .style(|_| theme::filled(theme::black(0.3), 14.0))
            .into(),
    };
    let picture = container(picture).style(move |_| container::Style {
        border: theme::border(0.0, Color::TRANSPARENT, 14.0),
        shadow: iced::Shadow {
            color: theme::black(0.45),
            offset: iced::Vector::new(0.0, 14.0),
            blur_radius: 44.0,
        },
        ..container::Style::default()
    });
    let picture = button(container(picture).center(edge))
        .on_press(Message::ToggleNowPlaying)
        .padding(0)
        .style(|_, _| button::Style::default());
    let picture = rows::with_menu(picture, track);
    let state = match app.player.buffering() {
        Some(progress) => format!("Loading {:.0}%", progress * 100.0),
        None => track.artist().to_owned(),
    };
    let clock = |seconds, color| label(rows::time(seconds), 12.0, color).font(theme::MEDIUM);
    // As on SoundCloud: the time played above the length, right of the wave.
    let times = column![
        clock(app.position(), TEXT),
        clock(app.player.duration, theme::white(0.6)),
    ]
    .spacing(5)
    .width(42)
    .align_x(Alignment::End);
    let below = column![
        row![
            column![
                container(
                    strong(track.title.as_str(), 24.0).wrapping(iced::widget::text::Wrapping::None)
                )
                .width(Fill)
                .clip(true),
                container(label(state, 15.0, theme::white(0.72)))
                    .width(Fill)
                    .clip(true),
            ]
            .spacing(5),
            rows::heart(app, track, 19.0),
        ]
        .spacing(6)
        .height(WORDS)
        .align_y(Alignment::Center),
        row![
            container(player_bar::waveform(app, TEXT, true, WAVE)).width(Fill),
            times
        ]
        .spacing(8)
        .height(WAVE)
        .align_y(Alignment::Center),
        container(player_bar::controls(app, 19.0))
            .center_x(Fill)
            .center_y(BUTTONS),
        container(player_bar::volume(app, 130.0))
            .center_x(Fill)
            .center_y(VOLUME),
    ]
    .spacing(GAP)
    .width(song_width(app));
    column![picture, below]
        .spacing(GAP)
        .align_x(Alignment::Center)
        .into()
}

// Lyrics

/// Row heights are computed rather than measured, so the scroll target is always known.
fn row_height(line: &Line, width: f32) -> f32 {
    let per_line = (width / (LYRIC_SIZE * 0.56)).floor().max(8.0);
    let mut rows = 1.0;
    let mut used = 0.0;
    for word in line.text.split_whitespace() {
        let length = word.chars().count() as f32 + 1.0;
        if used > 0.0 && used + length > per_line + 1.0 {
            rows += 1.0;
            used = 0.0;
        }
        used += length;
    }
    rows * LYRIC_LINE + LYRIC_GAP
}

/// How far the lyrics have to move up for the current line to sit at a third of the height.
pub fn lyric_offset(app: &App, lines: &[Line]) -> f32 {
    let width = panel_width(app);
    let current = lyrics::current(lines, app.position() + 0.15).unwrap_or(0);
    let above: f32 = lines[..current.min(lines.len())]
        .iter()
        .map(|line| row_height(line, width))
        .sum();
    above - (app.size.height - TOP) * 0.36
}

fn lyrics_view(app: &App) -> Element<'_, Message> {
    let message = |text: &'static str| {
        container(label(text, 15.0, theme::white(0.5)))
            .center(Fill)
            .into()
    };
    match &app.lyrics {
        Lyrics::Synced(lines) => synced(app, lines),
        Lyrics::Plain(text) => scrolled(
            container(label(text.as_str(), 17.0, theme::white(0.85)).line_height(1.7))
                .padding(sides(30.0, 10.0)),
        )
        .into(),
        Lyrics::Loading => message("Looking for lyrics…"),
        Lyrics::Missing => message("No lyrics found for this track"),
        Lyrics::Failed => message("Lyrics can't be loaded right now"),
        Lyrics::Off => message("Lyrics are off in Settings"),
    }
}

fn synced<'a>(app: &'a App, lines: &'a [Line]) -> Element<'a, Message> {
    let width = panel_width(app);
    let current = lyrics::current(lines, app.position() + 0.15);
    let rows = lines.iter().enumerate().map(|(index, line)| {
        let distance = current.map_or(index as f32 + 1.0, |current| {
            (index as f32 - current as f32).abs()
        });
        let alpha = if distance == 0.0 {
            1.0
        } else {
            (0.6 - distance * 0.055).max(0.22)
        };
        let words = if line.text.is_empty() {
            "♪"
        } else {
            line.text.as_str()
        };
        button(
            label(words, LYRIC_SIZE, theme::white(alpha))
                .font(theme::BOLD)
                .line_height(iced::Pixels(LYRIC_LINE)),
        )
        .on_press(Message::SeekTo(line.at))
        .padding(0)
        .width(width)
        .height(row_height(line, width))
        .style(|_, _| button::Style::default())
        .into()
    });
    container(pin(Column::with_children(rows)).y(-app.scroll))
        .height(Fill)
        .clip(true)
        .into()
}

fn queue_view(app: &App) -> Element<'_, Message> {
    let queue = &app.player.queue;
    let rows: Vec<_> = queue
        .upcoming()
        .take(100)
        .map(|(place, track)| {
            rows::track_row(
                app,
                track,
                Message::Jump(place),
                Popup::Track(track.clone(), None),
            )
        })
        .collect();
    let empty = rows.is_empty().then(|| {
        label(
            "Nothing queued. Similar tracks follow when the queue ends.",
            13.0,
            MUTED,
        )
    });
    column![
        strong("Up next", 18.0),
        empty,
        scrolled(
            Column::with_children(rows)
                .spacing(1)
                .padding(iced::Padding {
                    right: 14.0,
                    ..iced::Padding::ZERO
                })
        )
    ]
    .spacing(14)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lines_get_taller_rows() {
        let line = |text: &str| Line {
            at: 0.0,
            text: text.into(),
        };
        let short = row_height(&line("hey"), 400.0);
        assert_eq!(short, row_height(&line(""), 400.0));
        assert!(
            row_height(
                &line("a line that is clearly much longer than the panel is wide"),
                400.0
            ) > short
        );
    }
}
