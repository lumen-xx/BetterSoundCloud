//! The window: sidebar, top bar, page, player bar, and what floats above them.

pub mod now_playing;
mod pages;
mod player_bar;
mod rows;
mod sidebar;
mod topbar;

use iced::widget::{column, container, mouse_area, opaque, pin, row, space, stack, text_input};
use iced::{Alignment, Element, Fill};
use lucide_icons::Icon;

use crate::app::{App, Message, Popup};
use crate::theme::{self, MUTED, TEXT, label, scrolled, sides, strong};

pub fn view(app: &App) -> Element<'_, Message> {
    let page = container(column![pages::view(app), player_bar::view(app)])
        .style(theme::panel)
        .clip(true);
    let main = row![
        sidebar::view(app),
        column![
            topbar::view(app),
            container(page).padding(iced::Padding {
                right: 7.0,
                bottom: 7.0,
                ..iced::Padding::ZERO
            }),
        ],
    ];
    let mut layers = stack![container(main).style(|_| theme::filled(theme::WINDOW, 0.0))];

    let shown = app.open.interpolate(0.0, 1.0, app.now);
    if shown > 0.001 {
        layers =
            layers.push(pin(opaque(now_playing::view(app))).y((1.0 - shown) * app.size.height));
    }
    if let Some(popup) = &app.popup {
        layers = layers.push(popup_view(app, popup));
    }
    if let Some((text, since)) = &app.toast {
        let age = app.now.saturating_duration_since(*since).as_secs_f32();
        let alpha = (age * 6.0).min((5.0 - age) * 3.0).clamp(0.0, 1.0);
        let toast = container(label(text.as_str(), 13.0, theme::with_alpha(TEXT, alpha)))
            .padding(sides(10.0, 16.0))
            .max_width(520)
            .style(move |theme| {
                let mut style = theme::popup(theme);
                style.background =
                    Some(theme::with_alpha(iced::Color::from_rgb8(0x2C, 0x2C, 0x31), alpha).into());
                style.border.color = theme::white(0.1 * alpha);
                style.shadow.color = theme::black(0.4 * alpha);
                style
            });
        layers = layers.push(container(toast).center_x(Fill).align_bottom(Fill).padding(
            iced::Padding {
                bottom: 104.0,
                ..iced::Padding::ZERO
            },
        ));
    }
    layers.into()
}

fn popup_view<'a>(app: &'a App, popup: &'a Popup) -> Element<'a, Message> {
    let backdrop = |alpha: f32| {
        mouse_area(
            container(space())
                .width(Fill)
                .height(Fill)
                .style(move |_| theme::filled(theme::black(alpha), 0.0)),
        )
        .on_press(Message::ClosePopup)
    };
    if let Popup::PlayMenu = popup {
        let menu = container(topbar::play_menu())
            .padding(6)
            .width(200)
            .style(theme::popup);
        return stack![
            opaque(backdrop(0.0)),
            container(opaque(menu))
                .align_right(Fill)
                .padding(iced::Padding {
                    top: 48.0,
                    right: 11.0,
                    ..iced::Padding::ZERO
                }),
        ]
        .into();
    }
    let body: Element<'_, Message> = match popup {
        Popup::PlayMenu => space().into(),
        Popup::Track(track, within) => rows::track_menu(app, track, within.as_ref()),
        Popup::Rename(_, title) => column![
            strong("Rename playlist", 16.0),
            text_input("Name", title)
                .on_input(Message::RenameText)
                .on_submit(Message::RenameSave)
                .padding(10)
                .size(14)
                .style(theme::field),
            row![
                space::horizontal(),
                rows::plain_button("Cancel", Message::ClosePopup),
                rows::main_button("Save", Message::RenameSave),
            ]
            .spacing(8),
        ]
        .spacing(14)
        .into(),
    };
    stack![
        opaque(backdrop(0.5)),
        container(opaque(
            container(body)
                .padding(18)
                .width(360)
                .max_height(520)
                .style(theme::popup)
        ))
        .center(Fill),
    ]
    .into()
}

/// A centred message for empty, loading and failed pages.
pub fn notice<'a>(glyph: Icon, title: &'a str, detail: &'a str) -> Element<'a, Message> {
    container(
        column![
            theme::icon(glyph, 30.0, theme::FAINT),
            strong(title, 16.0),
            label(detail, 13.0, MUTED).center()
        ]
        .spacing(10)
        .max_width(380)
        .align_x(Alignment::Center),
    )
    .center_x(Fill)
    .padding(sides(70.0, 20.0))
    .into()
}

pub fn padded<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    scrolled(container(content).padding(iced::Padding {
        top: 26.0,
        right: 28.0,
        bottom: 26.0,
        left: 28.0,
    }))
    .into()
}

#[cfg(test)]
pub fn track_row_for_tests<'a>(
    app: &'a App,
    track: &'a crate::api::model::Track,
    play: Message,
    menu: Popup,
) -> Element<'a, Message> {
    rows::track_row(app, track, play, Some(menu))
}
