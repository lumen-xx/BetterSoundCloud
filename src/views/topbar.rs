use iced::widget::{Id, button, column, container, mouse_area, row, space, stack, text_input};
use iced::{Alignment, Element, Fill};
use lucide_icons::Icon;

use crate::app::{App, List, Message, Page, Popup, SEARCH};
use crate::theme::{self, ACCENT, FAINT, MUTED, TEXT, icon, icon_button, label, sides};

pub fn view(app: &App) -> Element<'_, Message> {
    let back = icon_button(
        Icon::ChevronLeft,
        16.0,
        if app.back.is_empty() { FAINT } else { TEXT },
    )
    .on_press_maybe((!app.back.is_empty()).then_some(Message::Back));
    let forward = icon_button(
        Icon::ChevronRight,
        16.0,
        if app.forward.is_empty() { FAINT } else { TEXT },
    )
    .on_press_maybe((!app.forward.is_empty()).then_some(Message::Forward));

    let search = text_input("Search songs, artists or paste a link", &app.query)
        .id(Id::new(SEARCH))
        .on_input(Message::Query)
        .on_submit(Message::Search)
        .size(13)
        .padding(iced::Padding {
            top: 7.0,
            right: 46.0,
            bottom: 7.0,
            left: 32.0,
        })
        .style(theme::field);
    let hint = container(label(
        if cfg!(target_os = "macos") {
            "⌘K"
        } else {
            "Ctrl K"
        },
        10.0,
        MUTED,
    ))
    .padding(sides(2.0, 5.0))
    .style(|_| theme::filled(theme::white(0.08), 4.0));
    let search = stack![
        search,
        container(
            row![icon(Icon::Search, 14.0, MUTED), space::horizontal(), hint]
                .align_y(Alignment::Center)
        )
        .padding(sides(0.0, 10.0))
        .center_y(Fill),
    ]
    .width(340);

    let import = button(
        row![icon(Icon::Plus, 14.0, TEXT), label("Import…", 13.0, TEXT)]
            .spacing(7)
            .align_y(Alignment::Center),
    )
    .on_press(Message::Import)
    .padding(sides(6.5, 12.0))
    .style(|_, status| theme::framed(status));

    let play = row![
        button(
            row![
                icon(Icon::Play, 13.0, ACCENT),
                label("Play liked songs", 13.0, TEXT)
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .on_press(Message::PlayAll(List::Likes, false))
        .padding(sides(6.5, 12.0))
        .style(|_, status| {
            let mut style = theme::framed(status);
            style.border.radius = iced::border::left(8.0);
            style
        }),
        button(icon(Icon::ChevronDown, 13.0, MUTED))
            .on_press(Message::Popup(Popup::PlayMenu))
            .padding(sides(8.5, 9.0))
            .style(|_, status| {
                let mut style = theme::framed(status);
                style.border.radius = iced::border::right(8.0);
                style
            }),
    ];

    let bar = row![
        icon_button(Icon::Settings, 15.0, TEXT).on_press(Message::Go(Page::Settings)),
        back,
        forward,
        space::horizontal(),
        search,
        space::horizontal().width(14),
        icon_button(Icon::FolderOpen, 15.0, TEXT).on_press(Message::OpenFolder),
        import,
        space::horizontal().width(8),
        play,
    ]
    .spacing(4)
    .align_y(Alignment::Center);

    mouse_area(container(bar).center_y(52).padding(iced::Padding {
        right: 11.0,
        ..iced::Padding::ZERO
    }))
    .on_press(Message::DragWindow)
    .on_double_click(Message::ZoomWindow)
    .into()
}

pub fn play_menu<'a>() -> Element<'a, Message> {
    let item = |glyph, text, shuffle| {
        button(
            row![icon(glyph, 14.0, MUTED), label(text, 13.0, TEXT)]
                .spacing(9)
                .align_y(Alignment::Center),
        )
        .on_press(Message::PlayAll(List::Likes, shuffle))
        .padding(sides(8.0, 9.0))
        .width(Fill)
        .style(|_, status| theme::ghost(status, 6.0))
    };
    column![
        item(Icon::Play, "Newest first", false),
        item(Icon::Shuffle, "Shuffle", true)
    ]
    .into()
}
