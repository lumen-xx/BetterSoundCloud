//! The window: sidebar, top bar, page, player bar, and what floats above them.

pub mod now_playing;
mod pages;
mod player_bar;
pub mod queue;
mod rows;
mod sidebar;
mod song;
mod topbar;

use iced::widget::{
    column, container, image, mouse_area, opaque, row, scrollable, space, stack, text_input,
};
use iced::{Alignment, ContentFit, Element, Fill, Vector};
use lucide_icons::Icon;

use crate::api::model::{Playlist, Track};
use crate::app::{App, Message, Popup};
use crate::store::Palette;
use crate::theme::{self, MUTED, TEXT, label, scrolled, sides, strong};
use crate::widgets::backdrop::Scenery;
use crate::widgets::controls::presses;
use crate::widgets::drag::dragging;
use crate::widgets::motion::motion;
use crate::widgets::rail::{Reach, rail};

pub use pages::shelf_id;
pub use rows::time;

/// From one song in a list to the next.
pub const ROW: f32 = 57.0;
/// The scrollable every page lies in.
pub const PAGE: &str = "page";
/// Around the sheet the pages lie on.
const EDGE: f32 = 7.0;
/// The window shows what is behind it, blurred by the system.
pub const GLASS: bool = cfg!(target_os = "macos");

pub fn view(app: &App) -> Element<'_, Message> {
    theme::set_accent(page_accent(app));
    let open = queue::openness(app);
    let page = turning(app);
    let next = (open > 0.001).then(|| {
        let away = (1.0 - open) * queue::WIDTH;
        let sheet = |content| {
            let sheet = container(content).width(queue::WIDTH).height(Fill);
            sheet.padding(iced::Padding::ZERO.bottom(player_bar::HEIGHT))
        };
        // The surface grows from the edge, so its corner always fits the window's.
        let surface = container(space()).width(Fill).height(Fill).style(|_| {
            let mut style = theme::filled(theme::BAR, 0.0);
            style.border.radius = iced::border::top_right(11.0);
            style
        });
        let surface = motion(sheet(surface.into())).hidden(away);
        // The songs slide in at their full width; squeezing them would cut the names anew.
        let songs = motion(opaque(sheet(queue::view(app, false)))).offset(Vector::new(away, 0.0));
        container(stack![surface, songs]).align_right(Fill)
    });
    // The pages scroll through below the bar.
    let bar = container(opaque(player_bar::view(app))).align_bottom(Fill);
    let page = container(stack![page, layer(next), bar])
        .style(theme::panel)
        .clip(true);
    let main = row![
        sidebar::view(app),
        column![
            topbar::view(app),
            container(page).padding(iced::Padding {
                right: EDGE,
                bottom: EDGE,
                ..iced::Padding::ZERO
            }),
        ],
    ];
    // The playing cover shines through the glass around the page.
    let mut glass = stack![space().width(Fill).height(Fill)];
    if let Some(art) = app
        .current_art()
        .filter(|_| app.settings.palette != Palette::Chosen)
    {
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
    let pane = theme::blend(theme::WINDOW, backdrop_colors(app)[0], 0.3);
    let shown = app.open.interpolate(0.0, 1.0, app.now);
    let player = (shown > 0.001).then(|| {
        // Moved as a whole: laid out lower, it would be squeezed into the room that is left.
        let below = Vector::new(0.0, (1.0 - shown) * app.size.height);
        motion(opaque(now_playing::view(app))).offset(below)
    });
    // Over the big player, too, whose header is higher.
    let height = sidebar::CLOSED + (now_playing::TOP - sidebar::CLOSED) * shown;
    let buttons = cfg!(target_os = "macos").then(|| topbar::window_buttons(height));
    let popup = app.popup.as_ref().map(|popup| match popup {
        Popup::Track(track, within) => song_menu(app, track, within.as_ref()),
        _ => popup_view(app, popup),
    });
    let toast = app.toast.as_ref().map(|(text, since)| {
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
        container(toast)
            .center_x(Fill)
            .align_bottom(Fill)
            .padding(iced::Padding {
                bottom: 72.0,
                ..iced::Padding::ZERO
            })
    });
    let ghost = app.dragged.as_ref().map(|drag| queue::ghost(app, drag));
    let held = app.dragged.as_ref();
    let held = held.map(|_| dragging(Message::DragMoved, Message::Dropped));
    stack![
        glass,
        container(main).style(move |_| theme::filled(theme::with_alpha(pane, tint), 0.0)),
        layer(player_bar::peek(app)),
        layer(player),
        layer(buttons),
        layer(popup),
        layer(toast),
        presses(Message::Pressed),
        layer(ghost),
        layer(held),
    ]
    .into()
}

/// Something that isn't always there. A stack forgets what is missing and moves the rest up, and
/// whatever changes its place starts over: its animations, its scrolling, its waveform. So the
/// place is always kept.
fn layer<'a>(content: Option<impl Into<Element<'a, Message>>>) -> Element<'a, Message> {
    match content {
        Some(content) => content.into(),
        None => space().width(Fill).height(Fill).into(),
    }
}

/// The song's menu, where the mouse was pressed; it opens to the other side near an edge.
fn song_menu<'a>(
    app: &'a App,
    track: &'a Track,
    within: Option<&'a Playlist>,
) -> Element<'a, Message> {
    const WIDTH: f32 = 224.0;
    const ROOM: f32 = 290.0;
    let (at, window) = (app.menu_at, app.size);
    let mut padding = iced::Padding::ZERO;
    let horizontal = if at.x + WIDTH + 8.0 > window.width {
        padding.right = (window.width - at.x).max(8.0);
        Alignment::End
    } else {
        padding.left = at.x;
        Alignment::Start
    };
    let vertical = if at.y + ROOM > window.height {
        padding.bottom = (window.height - at.y).max(8.0);
        Alignment::End
    } else {
        padding.top = at.y;
        Alignment::Start
    };
    let menu = container(rows::track_menu(app, track, within))
        .width(WIDTH)
        .max_height(ROOM - 8.0)
        .padding(5)
        .style(|theme| {
            let mut style = theme::popup(theme);
            style.border.radius = 10.0.into();
            style
        });
    let outside = mouse_area(space().width(Fill).height(Fill))
        .on_press(Message::ClosePopup)
        .on_right_press(Message::ClosePopup);
    stack![
        opaque(outside),
        container(opaque(menu))
            .width(Fill)
            .height(Fill)
            .align_x(horizontal)
            .align_y(vertical)
            .padding(padding),
    ]
    .into()
}

/// The big player keeps to the colours of the cover.
pub fn accent(app: &App) -> iced::Color {
    match app.open.value() {
        true => TEXT,
        false => page_accent(app),
    }
}

/// The colour of icons and buttons on the pages.
fn page_accent(app: &App) -> iced::Color {
    match app.settings.palette {
        Palette::Song => theme::accent_of(now_playing::tones(app)),
        Palette::Chosen | Palette::Mixed => theme::accent_color(app.settings.accent),
    }
}

pub fn backdrop_colors(app: &App) -> [iced::Color; 3] {
    match app.settings.palette {
        Palette::Song | Palette::Mixed => now_playing::tones(app),
        Palette::Chosen => theme::accent_tones(app.settings.accent),
    }
}

/// The page, fading in after a change.
fn turning(app: &App) -> Element<'_, Message> {
    let arrived = app.turn.interpolate(0.0, 1.0, app.now);
    let (backdrop, colors) = (app.settings.backdrop, backdrop_colors(app));
    let mut layers = stack![
        Scenery::page(backdrop, colors),
        // Beside the queue; the backdrop goes on below it.
        container(pages::view(app))
            .height(Fill)
            .padding(iced::Padding::ZERO.right(queue::WIDTH * queue::openness(app)))
    ];
    if arrived < 1.0 {
        let veil = (1.0 - arrived).powf(0.7);
        layers = layers.push(Scenery::veil(backdrop, colors, veil));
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
        // Has a menu of its own.
        Popup::Track(..) => space().into(),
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

pub fn padded<'a>(app: &App, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    const PAD: f32 = 30.0;
    let content = container(content).padding(iced::Padding {
        top: 28.0,
        bottom: PAD + player_bar::HEIGHT,
        left: PAD,
        right: PAD,
    });
    let hidden = scrollable::Scrollbar::new().width(0).scroller_width(0);
    let page = scrolled(content)
        .direction(scrollable::Direction::Vertical(hidden))
        .id(iced::widget::Id::new(PAGE))
        .on_scroll(|view| {
            Message::Scrolled(Reach {
                offset: view.absolute_offset().y,
                content: view.content_bounds().height,
                view: view.bounds().height,
            })
        });
    // The songs go on below the player bar, but the scrollbar has to end above it.
    let rail = container(rail(app.reach, Message::ScrollTo))
        .align_right(Fill)
        .padding(iced::Padding {
            top: 6.0,
            bottom: player_bar::HEIGHT + 4.0,
            ..iced::Padding::ZERO
        });
    stack![page, rail].into()
}

#[cfg(test)]
pub fn track_row_for_tests<'a>(
    app: &'a App,
    track: &'a crate::api::model::Track,
    play: Message,
    menu: Popup,
) -> Element<'a, Message> {
    rows::track_row(app, track, play, menu)
}
