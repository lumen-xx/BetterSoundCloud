//! The next songs: beside the pages, or in the big player. Songs can be dropped in and moved.

use iced::widget::{Id, button, column, container, hover, keyed, row, space, stack};
use iced::{Alignment, Element, Fill, Padding, Point, Rectangle, Size, Vector};
use lucide_icons::Icon;

use super::{now_playing, player_bar, rows, sidebar};
use crate::api::model::Track;
use crate::app::{App, Dragged, Message, Panel, Popup};
use crate::theme::{self, FAINT, MUTED, TEXT, icon_button, label, line, scrolled, sides, strong};
use crate::widgets::drag::draggable;
use crate::widgets::motion::motion;

pub const WIDTH: f32 = 272.0;
const HEAD: f32 = 50.0;
const ROW: f32 = 50.0;
const PAD: f32 = 10.0;
const COVER: f32 = 36.0;

/// The list beside the pages and the one in the big player scroll on their own.
pub fn id(big: bool) -> Id {
    Id::new(if big { "queue-big" } else { "queue" })
}

/// How far the queue beside the pages is open.
pub fn openness(app: &App) -> f32 {
    app.queue_side.interpolate(0.0, 1.0, app.now)
}

/// Where the list of songs is in the window, if it is open.
pub fn list_bounds(app: &App) -> Option<Rectangle> {
    let window = app.size;
    let (at, size) = if app.open.value() {
        if app.shown_panel() != Some(Panel::Queue) {
            return None;
        }
        now_playing::panel_bounds(app)
    } else {
        if !app.queue_side.value() {
            return None;
        }
        let edge = super::EDGE;
        let height = window.height - sidebar::CLOSED - player_bar::HEIGHT - edge;
        (
            Point::new(window.width - edge - WIDTH, sidebar::CLOSED),
            Size::new(WIDTH, height),
        )
    };
    Some(Rectangle::new(
        at + Vector::new(0.0, HEAD),
        Size::new(size.width, size.height - HEAD),
    ))
}

/// Before which of the next songs a dragged song would land.
pub fn target(app: &App) -> Option<usize> {
    let drag = app.dragged.as_ref()?;
    let list = list_bounds(app)?;
    let inside = drag.at.x >= list.x
        && drag.at.x <= list.x + list.width
        && drag.at.y >= list.y - HEAD
        && drag.at.y <= list.y + list.height;
    let row = (drag.at.y - list.y + app.queue_offset()) / ROW;
    inside.then(|| (row.round().max(0.0) as usize).min(app.player.queue.coming()))
}

/// Points a second the list scrolls while a song is held at its upper or lower edge.
pub fn pull(app: &App) -> f32 {
    const NEAR: f32 = 44.0;
    let (Some(drag), Some(list), Some(_)) = (&app.dragged, list_bounds(app), target(app)) else {
        return 0.0;
    };
    let above = (list.y + NEAR - drag.at.y).max(0.0);
    let below = (drag.at.y - (list.y + list.height - NEAR)).max(0.0);
    (below - above).clamp(-NEAR, NEAR) / NEAR * 620.0
}

/// The songs around the visible part of the list.
pub fn near(app: &App) -> std::ops::Range<usize> {
    let count = app.player.queue.coming();
    let shown = (app.size.height / ROW).ceil() as usize + 12;
    let first = (app.queue_offset().max(0.0) / ROW) as usize;
    let first = first.saturating_sub(6).min(count.saturating_sub(shown));
    first..(first + shown).min(count)
}

pub fn view(app: &App, big: bool) -> Element<'_, Message> {
    let queue = &app.player.queue;
    let count = queue.coming();
    let close = (!big).then(|| icon_button(Icon::X, 15.0, MUTED).on_press(Message::ToggleQueue));
    let head = row![
        strong("Up next", 15.0),
        (count > 0).then(|| label(rows::short(count as u64), 12.0, MUTED)),
        space::horizontal(),
        close,
    ]
    .spacing(8)
    .height(HEAD)
    .padding(Padding {
        left: PAD + 8.0,
        right: PAD,
        ..Padding::ZERO
    })
    .align_y(Alignment::Center);

    let target = target(app);
    if count == 0 {
        let text = "Drag songs here to play them next";
        let tone = if target.is_some() { TEXT } else { FAINT };
        return column![head, container(label(text, 12.5, tone)).center(Fill)].into();
    }
    // Only the list in use knows how far it is scrolled.
    let near = if big == app.open.value() {
        near(app)
    } else {
        0..count.min(20)
    };
    let gap = |rows: usize| space().height(rows as f32 * ROW);
    let (above, below) = (gap(near.start), gap(count - near.end));
    let songs = queue
        .upcoming()
        .skip(near.start)
        .take(near.len())
        .map(|(place, track)| (place, song(app, track, place)));
    let list = column![above, keyed::Column::with_children(songs), below];
    let mark = target.filter(|_| big == app.open.value()).map(|target| {
        let line = container(space().width(Fill).height(2))
            .style(|_| theme::filled(super::accent(app), 1.0));
        motion(line).offset(Vector::new(
            0.0,
            (target as f32 * ROW - 1.0).clamp(0.0, count as f32 * ROW - 2.0),
        ))
    });
    let list = container(stack![list, mark]).padding(sides(0.0, PAD));
    column![
        head,
        scrolled(list)
            .id(id(big))
            .height(Fill)
            .on_scroll(move |view| Message::QueueScrolled(big, view.absolute_offset().y))
    ]
    .into()
}

fn song<'a>(app: &'a App, track: &'a Track, place: usize) -> Element<'a, Message> {
    let held = matches!(&app.dragged, Some(drag) if drag.from == Some(place));
    let (title, artist) = if held { (FAINT, FAINT) } else { (TEXT, MUTED) };
    let content = row![
        rows::cover(app, track.artwork(), COVER, 4.0),
        column![
            line(track.title.as_str(), 13.0, title),
            line(track.artist(), 11.5, artist)
        ]
        .spacing(2),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    let chosen = app.menu_is_for(track, true);
    let song = button(content)
        .on_press(Message::Jump(place))
        // A button puts its content at the top, so the room above it centres the song.
        .padding(Padding {
            left: 8.0,
            right: 34.0,
            ..Padding::from((ROW - COVER) / 2.0)
        })
        .width(Fill)
        .height(ROW)
        .style(move |_, status| theme::ghost(rows::kept(chosen, status), 8.0));
    let remove = container(icon_button(Icon::X, 13.0, MUTED).on_press(Message::Unqueue(place)))
        .align_right(Fill)
        .center_y(Fill)
        .padding(sides(0.0, 6.0));
    let menu = Popup::Track(track.clone(), None);
    let song = iced::widget::mouse_area(hover(song, remove)).on_right_press(Message::Popup(menu));
    let start = move |at| Message::Drag(track.clone(), Some(place), at);
    container(draggable(song, start, Message::Dropped))
        .height(ROW)
        .into()
}

/// The song in the hand.
pub fn ghost<'a>(app: &'a App, drag: &'a Dragged) -> Element<'a, Message> {
    let song = row![
        rows::cover(app, drag.track.artwork(), 32.0, 4.0),
        column![
            line(drag.track.title.as_str(), 12.5, TEXT),
            line(drag.track.artist(), 11.0, MUTED)
        ]
        .spacing(1),
    ]
    .spacing(9)
    .align_y(Alignment::Center);
    let card = container(song).width(210).padding(6).style(|theme| {
        let mut style = theme::popup(theme);
        style.border.radius = 9.0.into();
        style
    });
    motion(card)
        .offset(drag.at - Point::ORIGIN + Vector::new(10.0, 6.0))
        .into()
}
