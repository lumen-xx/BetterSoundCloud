use iced::widget::{Column, button, column, container, mouse_area, row, space};
use iced::{Alignment, Color, Element, Fill};
use lucide_icons::Icon;

use super::rows;
use crate::app::{App, Message, Page, Tab};
use crate::theme::{self, FAINT, MUTED, TEXT, icon, label, line, scrolled, sides};

const SELECTED: Color = Color::from_rgb8(0x1C, 0x2C, 0x45);

pub fn view(app: &App) -> Element<'_, Message> {
    let playlists = app.playlists.ready().map(Vec::as_slice).unwrap_or_default();
    let list = playlists.iter().map(|playlist| {
        let page = Page::Playlist(playlist.urn.clone());
        let selected = app.page == page;
        button(
            row![
                rows::cover(app, playlist.artwork_url.as_deref(), 36.0, 5.0),
                column![
                    line(playlist.title.as_str(), 13.0, TEXT),
                    label(rows::count(playlist.track_count, "track"), 11.0, MUTED),
                ]
                .spacing(2),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .on_press(Message::Go(page))
        .padding(sides(6.0, 8.0))
        .width(Fill)
        .style(move |_, status| {
            let mut style = theme::ghost(status, 7.0);
            if selected {
                style.background = Some(SELECTED.into());
            }
            style
        })
        .into()
    });
    let heading = (!playlists.is_empty())
        .then(|| container(label("Playlists", 11.0, FAINT)).padding(sides(4.0, 8.0)));

    let likes = app
        .user()
        .map(|user| user.public_favorites_count.max(app.liked.len() as u64));
    let library = matches!(app.page, Page::Library(tab) if tab != Tab::Downloads);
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
    ]
    .spacing(2);

    column![
        // Room for the window buttons on macOS; the window can be moved by it.
        mouse_area(container(space()).width(Fill).height(46)).on_press(Message::DragWindow),
        heading,
        scrolled(Column::with_children(list).spacing(1)),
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
