//! The full-window player: drifting colours from the cover, a cover that moves with the
//! bass, a live spectrum, and lyrics or the queue.

use iced::widget::{
    Column, button, canvas, column, container, image, mouse_area, pin, row, space, stack,
};
use iced::{
    Alignment, Color, ContentFit, Element, Fill, Point, Radians, Rectangle, Renderer, Size, Theme,
    mouse,
};
use lucide_icons::Icon;

use super::{player_bar, rows};
use crate::app::{App, Message, Panel};
use crate::lyrics::{self, Line, Lyrics};
use crate::player::BARS;
use crate::theme::{self, ACCENT, MUTED, TEXT, icon, icon_button, label, scrolled, sides, strong};

const LYRIC_SIZE: f32 = 25.0;
const LYRIC_LINE: f32 = 33.0;
const LYRIC_GAP: f32 = 17.0;
const TOP: f32 = 54.0;

fn cover_edge(app: &App) -> f32 {
    let wide = if app.panel.is_some() { 0.34 } else { 0.46 };
    (app.size.width * wide)
        .min(app.size.height * 0.5)
        .clamp(200.0, 480.0)
}

fn panel_width(app: &App) -> f32 {
    (app.size.width * 0.44).clamp(320.0, 640.0)
}

pub fn view(app: &App) -> Element<'_, Message> {
    let art = app.current_art();
    let accent = art.map_or(ACCENT, |art| art.accent);
    let header = row![
        space::horizontal(),
        icon_button(Icon::MicVocal, 16.0, tone(app, Panel::Lyrics))
            .on_press(Message::ShowPanel(Panel::Lyrics)),
        icon_button(Icon::ListMusic, 16.0, tone(app, Panel::Queue))
            .on_press(Message::ShowPanel(Panel::Queue)),
        icon_button(Icon::ChevronDown, 18.0, TEXT).on_press(Message::ToggleNowPlaying),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let mut body = row![container(song(app, accent)).center(Fill)];
    if let Some(panel) = app.panel {
        let content = match panel {
            Panel::Lyrics => lyrics_view(app),
            Panel::Queue => queue_view(app),
        };
        body = body.push(container(content).width(panel_width(app)).height(Fill));
    }

    stack![
        backdrop(app),
        column![
            mouse_area(container(header).center_y(TOP).padding(sides(0.0, 16.0)))
                .on_press(Message::DragWindow)
                .on_double_click(Message::ZoomWindow),
            container(body.spacing(20)).padding(iced::Padding {
                right: 34.0,
                bottom: 26.0,
                left: 34.0,
                top: 0.0
            }),
        ],
    ]
    .into()
}

fn tone(app: &App, panel: Panel) -> Color {
    if app.panel == Some(panel) {
        TEXT
    } else {
        theme::white(0.45)
    }
}

fn backdrop(app: &App) -> Element<'_, Message> {
    let fade = app.art_fade.interpolate(0.0, 1.0, app.now);
    let beat = app.player.bass();
    let layer = |art: &crate::art::Art, opacity: f32, direction: f32| {
        image(art.blur.clone())
            .width(Fill)
            .height(Fill)
            .content_fit(ContentFit::Cover)
            .rotation(Radians(app.spin * direction))
            .scale(1.9 + beat * 0.12)
            .opacity(opacity)
    };
    let mut layers = stack![
        container(space())
            .width(Fill)
            .height(Fill)
            .style(|_| theme::filled(theme::WINDOW, 0.0))
    ];
    if let Some(art) = app.previous_art.as_ref().filter(|_| fade < 1.0) {
        layers = layers.push(layer(art, 1.0, 1.0));
    }
    if let Some(art) = app.current_art() {
        layers = layers
            .push(layer(art, fade, 1.0))
            .push(layer(art, fade * 0.45, -0.7));
    }
    container(
        layers.push(
            container(space())
                .width(Fill)
                .height(Fill)
                .style(|_| theme::filled(theme::black(0.52), 0.0)),
        ),
    )
    .clip(true)
    .into()
}

fn song(app: &App, accent: Color) -> Element<'_, Message> {
    let Some(track) = app.player.queue.current() else {
        return strong("Nothing playing", 20.0).into();
    };
    let edge = cover_edge(app);
    // Grows with the bass and settles smaller while paused.
    let resting = if app.player.is_paused() { 0.94 } else { 0.97 };
    let size = edge * (resting + app.player.bass().min(1.0) * 0.045);
    let picture: Element<'_, Message> = match app.current_art() {
        Some(art) => image(art.cover.clone())
            .width(size)
            .height(size)
            .content_fit(ContentFit::Cover)
            .border_radius(16.0)
            .into(),
        None => container(icon(Icon::Music, 60.0, theme::white(0.3)))
            .center(size)
            .style(|_| theme::filled(theme::white(0.07), 16.0))
            .into(),
    };
    let picture = container(picture).style(move |_| container::Style {
        border: theme::border(0.0, Color::TRANSPARENT, 16.0),
        shadow: iced::Shadow {
            color: theme::black(0.5),
            offset: iced::Vector::new(0.0, 14.0),
            blur_radius: 44.0,
        },
        ..container::Style::default()
    });
    let state = match app.player.buffering() {
        Some(progress) => format!("Loading {:.0}%", progress * 100.0),
        None => track.artist().to_owned(),
    };
    let link = (!track.permalink_url.is_empty()).then(|| {
        icon_button(Icon::ExternalLink, 15.0, theme::white(0.55))
            .on_press(Message::OpenLink(track.permalink_url.clone()))
    });
    column![
        container(picture).center(edge),
        row![
            column![
                container(
                    strong(track.title.as_str(), 23.0).wrapping(iced::widget::text::Wrapping::None)
                )
                .width(Fill)
                .clip(true),
                container(label(state, 15.0, theme::white(0.65)))
                    .width(Fill)
                    .clip(true),
            ]
            .spacing(5),
            link,
            rows::heart(app, track, 19.0),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        canvas(Spectrum {
            bars: app.player.bars,
            color: accent
        })
        .width(Fill)
        .height(38),
        player_bar::timeline(app, accent),
        player_bar::controls(app, 19.0),
        player_bar::volume(app),
    ]
    .spacing(13)
    .width(edge)
    .align_x(Alignment::Center)
    .into()
}

struct Spectrum {
    bars: [f32; BARS],
    color: Color,
}

impl<M> canvas::Program<M> for Spectrum {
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
        let step = bounds.width / BARS as f32;
        let width = step * 0.55;
        for (index, bar) in self.bars.iter().enumerate() {
            let height = (bar * bounds.height).max(width);
            let shape = canvas::Path::rounded_rectangle(
                Point::new(
                    index as f32 * step + (step - width) / 2.0,
                    (bounds.height - height) / 2.0,
                ),
                Size::new(width, height),
                (width / 2.0).into(),
            );
            frame.fill(&shape, theme::with_alpha(self.color, 0.35 + bar * 0.65));
        }
        vec![frame.into_geometry()]
    }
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
            (0.46 - distance * 0.055).max(0.1)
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
        .map(|(place, track)| rows::track_row(app, track, Message::Jump(place), None))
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
