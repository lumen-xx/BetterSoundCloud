use iced::widget::{Id, button, container, mouse_area, row, space, stack, text_input};
use iced::{Alignment, Element, Fill};
use lucide_icons::Icon;

use super::sidebar;
use crate::app::{App, Message, SEARCH};
use crate::theme::{self, FAINT, MUTED, TEXT, icon, icon_button, label, sides};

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
        .style(|theme, status| {
            let mut style = theme::field(theme, status);
            style.border.radius = 100.0.into();
            style
        });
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
        .padding(sides(0.0, 11.0))
        .center_y(Fill),
    ]
    .width(340);

    let bar = row![
        back,
        forward,
        space::horizontal(),
        search,
        space::horizontal(),
        // As wide as the two buttons, so the search field stays centred.
        container(icon_button(Icon::RefreshCw, 14.0, MUTED).on_press(Message::Reload))
            .align_right(64),
    ]
    .spacing(4)
    .align_y(Alignment::Center);

    mouse_area(
        container(bar)
            .center_y(sidebar::CLOSED)
            .padding(iced::Padding {
                right: 11.0,
                // The window buttons on macOS reach further than the closed sidebar.
                left: if cfg!(target_os = "macos") {
                    40.0 * (1.0 - sidebar::openness(app))
                } else {
                    0.0
                },
                ..iced::Padding::ZERO
            }),
    )
    .on_press(Message::DragWindow)
    .on_double_click(Message::ZoomWindow)
    .into()
}

/// Close, minimise and full screen, for macOS: in line with the header and the sidebar's icons.
/// Other systems have a title bar of their own.
pub fn window_buttons(height: f32) -> Element<'static, Message> {
    const EDGE: f32 = 24.0;
    let action = |glyph, size, message| {
        button(container(icon(glyph, size, MUTED)).center(Fill))
            .on_press(message)
            .width(EDGE)
            .height(EDGE)
            .padding(0)
            .style(|_, status| theme::ghost(status, 7.0))
    };
    let buttons = row![
        action(Icon::X, 15.0, Message::HideApp),
        action(Icon::Minus, 15.0, Message::Minimize),
        action(Icon::Maximize2, 11.5, Message::FullScreen),
    ];
    container(buttons)
        .center_y(height)
        .padding(iced::Padding::ZERO.left(sidebar::CLOSED / 2.0 - EDGE / 2.0))
        .into()
}
