//! The window: sidebar, top bar, page, player bar, and what floats above them.

pub mod now_playing;
mod pages;
mod player_bar;
mod rows;
mod sidebar;
mod topbar;

use iced::widget::{
    column, container, image, mouse_area, opaque, pin, row, space, stack, text_input,
};
use iced::{Alignment, ContentFit, Element, Fill, Vector};
use lucide_icons::Icon;

use crate::app::{App, Message, Popup};
use crate::theme::{self, MUTED, TEXT, label, scrolled, sides, strong};
use crate::widgets::motion::motion;

pub use pages::shelf_id;
pub use rows::time;

/// The scrollable every page lies in.
pub const PAGE: &str = "page";
/// The window shows what is behind it, blurred by the system.
pub const GLASS: bool = cfg!(target_os = "macos");

pub fn view(app: &App) -> Element<'_, Message> {
    let page = container(stack![
        image(theme::grain())
            .width(Fill)
            .height(Fill)
            .content_fit(ContentFit::Cover)
            .filter_method(image::FilterMethod::Nearest),
        column![turning(app), player_bar::view(app)],
    ])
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
    // The playing cover shines through the glass around the page.
    let mut glass = stack![space().width(Fill).height(Fill)];
    if let Some(art) = app.current_art() {
        let fade = app.art_fade.interpolate(0.0, 1.0, app.now);
        glass = glass.push(
            image(art.blur.clone())
                .width(Fill)
                .height(Fill)
                .content_fit(ContentFit::Cover)
                .opacity(0.3 * fade),
        );
    }
    let tint = if GLASS { 0.7 } else { 0.35 };
    let mut layers = stack![
        glass,
        container(main).style(move |_| theme::filled(theme::with_alpha(theme::WINDOW, tint), 0.0))
    ];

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
                    Some(theme::with_alpha(iced::Color::from_rgb8(0x30, 0x2C, 0x29), alpha).into());
                style.border.color = theme::white(0.1 * alpha);
                style.shadow.color = theme::black(0.4 * alpha);
                style
            });
        layers = layers.push(container(toast).center_x(Fill).align_bottom(Fill).padding(
            iced::Padding {
                bottom: 72.0,
                ..iced::Padding::ZERO
            },
        ));
    }
    layers.into()
}

/// The page, fading in after a change.
fn turning(app: &App) -> Element<'_, Message> {
    let arrived = app.turn.interpolate(0.0, 1.0, app.now);
    let mut layers = stack![container(pages::view(app)).height(Fill)];
    if arrived < 1.0 {
        let veil = theme::with_alpha(theme::PAPER, (1.0 - arrived).powf(0.7));
        layers = layers.push(
            container(space())
                .width(Fill)
                .height(Fill)
                .style(move |_| theme::filled(veil, 0.0)),
        );
    }
    layers.height(Fill).into()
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
    let body: Element<'_, Message> = match popup {
        Popup::Track(track, within) => rows::track_menu(app, track, within.as_ref()),
        Popup::Profile(name) => column![
            strong("Edit profile", 16.0),
            label("Display name", 12.0, MUTED),
            text_input("Name", name)
                .on_input(Message::ProfileName)
                .on_submit(Message::ProfileSave)
                .padding(10)
                .size(14)
                .style(theme::field),
            rows::plain_button("Choose a new picture…", Message::ChoosePicture),
            row![
                space::horizontal(),
                rows::plain_button("Cancel", Message::ClosePopup),
                rows::main_button("Save", Message::ProfileSave),
            ]
            .spacing(8),
        ]
        .spacing(12)
        .into(),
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
    let shown = app.pop.interpolate(0.0, 1.0, app.now);
    let card = opaque(
        container(body)
            .padding(18)
            .width(360)
            .max_height(520)
            .style(theme::popup),
    );
    stack![
        opaque(backdrop(0.55 * shown)),
        container(motion(card).offset(Vector::new(0.0, (1.0 - shown) * 26.0))).center(Fill),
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
        top: 28.0,
        right: 30.0,
        bottom: 30.0,
        left: 30.0,
    }))
    .id(iced::widget::Id::new(PAGE))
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
