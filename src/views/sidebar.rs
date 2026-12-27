use iced::widget::{button, column, container, mouse_area, row, space};
use iced::{Alignment, Element, Fill, Padding};
use lucide_icons::Icon;

use super::rows;
use crate::app::{App, Message, Page};
use crate::theme::{self, MUTED, icon, label};

const OPEN: f32 = 208.0;
/// The top bar is as high as the closed sidebar is wide.
pub const CLOSED: f32 = 52.0;
/// Every entry is this high, and a square while the sidebar is closed.
const ENTRY: f32 = 36.0;
const EDGE: f32 = (CLOSED - ENTRY) / 2.0;

pub fn openness(app: &App) -> f32 {
    app.side.interpolate(0.0, 1.0, app.now)
}

pub fn view(app: &App) -> Element<'_, Message> {
    let open = openness(app);
    let playlists = app.playlists.ready().map(|all| all.len() as u64);
    let likes = app
        .user()
        .map(|user| user.public_favorites_count.max(app.liked.len() as u64));
    let entry = |glyph, name, count: Option<u64>, page: Page| {
        let selected = match (&app.page, &page) {
            (Page::Playlist(_), Page::Playlists) | (Page::Recent, Page::Library) => true,
            (current, page) => current == page,
        };
        let count = count.filter(|count| *count > 0);
        entry(open, glyph, name, count, selected, page)
    };
    let top = column![
        entry(Icon::Heart, "Likes", likes, Page::Likes),
        entry(Icon::Compass, "Discover", None, Page::Discover),
        entry(Icon::Library, "Library", None, Page::Library),
        entry(Icon::ListMusic, "Playlists", playlists, Page::Playlists),
    ]
    .spacing(3);
    let bottom = column![
        entry(
            Icon::Download,
            "Downloads",
            Some(app.downloads.len() as u64),
            Page::Downloads
        ),
        entry(Icon::User, "Profile", None, Page::Profile),
        entry(Icon::Settings, "Settings", None, Page::Settings),
    ]
    .spacing(3);

    let glyph = if app.settings.sidebar {
        Icon::PanelLeftClose
    } else {
        Icon::PanelLeftOpen
    };
    let collapse = button(container(icon(glyph, 17.0, MUTED)).center(Fill))
        .on_press(Message::ToggleSidebar)
        .padding(0)
        .width(ENTRY)
        .height(ENTRY)
        .style(|_, status| theme::row_button(status, false));
    // Next to the window buttons while open, below them while closed.
    let header = container(collapse)
        .align_right(Fill)
        .align_bottom(CLOSED + (ENTRY + 3.0) * (1.0 - open))
        .padding(Padding::ZERO.bottom(3.0 + (EDGE - 3.0) * open));

    container(
        column![
            mouse_area(header).on_press(Message::DragWindow),
            top,
            mouse_area(container(space()).width(Fill).height(Fill)).on_press(Message::DragWindow),
            bottom,
        ]
        .padding(Padding::from([0.0, EDGE]).bottom(EDGE + 4.0)),
    )
    .width(CLOSED + (OPEN - CLOSED) * open)
    .height(Fill)
    .clip(true)
    .into()
}

fn entry(
    open: f32,
    glyph: Icon,
    name: &str,
    count: Option<u64>,
    selected: bool,
    page: Page,
) -> Element<'_, Message> {
    let fade = |color| theme::with_alpha(color, open * open);
    let text = |content: String, size, color| {
        label(content, size, color).wrapping(iced::widget::text::Wrapping::None)
    };
    let content = row![
        // Only the icon tells which page is open.
        icon(
            glyph,
            17.0,
            if selected {
                theme::accent()
            } else {
                theme::white(0.42)
            }
        ),
        text(name.to_owned(), 13.5, fade(theme::white(0.8))).font(theme::MEDIUM),
        space::horizontal(),
        count
            .filter(|_| open > 0.4)
            .map(|count| text(rows::short(count), 12.0, fade(MUTED))),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    button(container(content).width(Fill).center_y(Fill).clip(true))
        .on_press(Message::Go(page))
        .padding(Padding {
            right: 10.0 * open,
            // Centres the icon in the square.
            left: (ENTRY - 17.0) / 2.0,
            ..Padding::ZERO
        })
        .width(Fill)
        .height(ENTRY)
        .style(move |_, status| theme::row_button(status, false))
        .into()
}
