use iced::widget::{button, column, container, mouse_area, row, space};
use iced::{Alignment, Element, Fill};
use lucide_icons::Icon;

use super::rows;
use crate::app::{App, Message, Page, Tab};
use crate::theme::{self, MUTED, TEXT, icon, label, sides};

pub fn view(app: &App) -> Element<'_, Message> {
    let playlists = app.playlists.ready().map(|all| all.len() as u64);
    let likes = app
        .user()
        .map(|user| user.public_favorites_count.max(app.liked.len() as u64));
    let library = matches!(app.page, Page::Library(Tab::Likes | Tab::Recent));
    let navigation = column![
        entry(
            Icon::Compass,
            "Discover",
            None,
            app.page == Page::Discover,
            Page::Discover
        ),
        entry(
            Icon::Library,
            "Library",
            likes,
            library,
            Page::Library(Tab::Likes)
        ),
        entry(
            Icon::ListMusic,
            "Playlists",
            playlists.filter(|count| *count > 0),
            matches!(app.page, Page::Playlist(_) | Page::Library(Tab::Playlists)),
            Page::Library(Tab::Playlists),
        ),
        entry(
            Icon::Download,
            "Downloads",
            Some(app.downloads.len() as u64).filter(|count| *count > 0),
            app.page == Page::Library(Tab::Downloads),
            Page::Library(Tab::Downloads),
        ),
        entry(
            Icon::User,
            "Profile",
            None,
            app.page == Page::Profile,
            Page::Profile
        ),
        entry(
            Icon::Settings,
            "Settings",
            None,
            app.page == Page::Settings,
            Page::Settings
        ),
    ]
    .spacing(2);

    column![
        // Room for the window buttons on macOS; the window can be moved by it.
        mouse_area(container(space()).width(Fill).height(Fill)).on_press(Message::DragWindow),
        navigation,
    ]
    .spacing(4)
    .padding(iced::Padding {
        top: 0.0,
        right: 10.0,
        bottom: 10.0,
        left: 10.0,
    })
    .width(232)
    .height(Fill)
    .into()
}

fn entry(
    glyph: Icon,
    name: &str,
    count: Option<u64>,
    selected: bool,
    page: Page,
) -> Element<'_, Message> {
    button(
        row![
            icon(glyph, 15.0, if selected { TEXT } else { MUTED }),
            label(name, 13.0, TEXT).font(theme::MEDIUM),
            space::horizontal(),
            count.map(|count| label(rows::short(count), 12.0, MUTED)),
        ]
        .spacing(9)
        .align_y(Alignment::Center),
    )
    .on_press(Message::Go(page))
    .padding(sides(8.0, 9.0))
    .width(Fill)
    .style(move |_, status| theme::row_button(status, selected))
    .into()
}
