//! Colours, text and the few widget styles the app is made of.

use std::sync::LazyLock;

use iced::font::Weight;
use iced::gradient::Linear;
use iced::widget::image::Handle;
use iced::widget::{Button, Container, Text, button, container, scrollable, text, text_input};
use iced::{
    Background, Border, Color, Element, Font, Length, Padding, Radians, Shadow, Theme, Vector,
};
use lucide_icons::Icon;

pub const FONT: Font = if cfg!(target_os = "macos") {
    Font::with_name("Helvetica Neue")
} else if cfg!(target_os = "windows") {
    Font::with_name("Segoe UI")
} else {
    Font::DEFAULT
};
pub const BOLD: Font = Font {
    weight: Weight::Bold,
    ..FONT
};
pub const MEDIUM: Font = Font {
    weight: Weight::Medium,
    ..FONT
};
const ICONS: Font = Font::with_name("lucide");

pub const WINDOW: Color = Color::from_rgb8(0x12, 0x11, 0x10);
/// The player bar: one flat colour, without grain.
pub const BAR: Color = Color::from_rgb8(0x24, 0x21, 0x1F);
pub const PAPER: Color = Color::from_rgb8(0x17, 0x15, 0x14);
pub const TEXT: Color = Color::from_rgb8(0xF5, 0xF2, 0xEE);
pub const MUTED: Color = Color::from_rgb8(0xA5, 0xA0, 0x9A);
pub const FAINT: Color = Color::from_rgb8(0x7A, 0x75, 0x70);
/// White stands out; what lies on it is nearly black.
pub const ACCENT: Color = TEXT;
pub const ON_ACCENT: Color = WINDOW;
/// For songs without a cover.
pub const TONES: [Color; 3] = [
    Color::from_rgb8(0x2A, 0x26, 0x23),
    Color::from_rgb8(0x6B, 0x64, 0x5E),
    Color::from_rgb8(0xC9, 0xC1, 0xB8),
];

/// Fine paper grain, laid under every page.
pub fn grain() -> Handle {
    const SIZE: (u32, u32) = (1024, 640);
    static GRAIN: LazyLock<Handle> = LazyLock::new(|| {
        let mut state = 0x9E37_79B9u32;
        let pixels = (0..SIZE.0 * SIZE.1)
            .flat_map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                let shade = if state & 1 == 0 { 255 } else { 0 };
                [shade, shade, shade, (state >> 8) as u8 % 9]
            })
            .collect::<Vec<u8>>();
        Handle::from_rgba(SIZE.0, SIZE.1, pixels)
    });
    GRAIN.clone()
}

pub fn white(alpha: f32) -> Color {
    Color::from_rgba(1.0, 1.0, 1.0, alpha)
}

pub fn black(alpha: f32) -> Color {
    Color::from_rgba(0.0, 0.0, 0.0, alpha)
}

pub fn with_alpha(color: Color, alpha: f32) -> Color {
    Color { a: alpha, ..color }
}

pub fn blend(from: Color, to: Color, t: f32) -> Color {
    Color::from_rgba(
        from.r + (to.r - from.r) * t,
        from.g + (to.g - from.g) * t,
        from.b + (to.b - from.b) * t,
        from.a + (to.a - from.a) * t,
    )
}

pub fn app() -> Theme {
    Theme::custom(
        "BetterSoundCloud",
        iced::theme::Palette {
            background: WINDOW,
            text: TEXT,
            primary: ACCENT,
            success: Color::from_rgb8(0x4C, 0xC3, 0x8A),
            warning: Color::from_rgb8(0xE5, 0xB4, 0x55),
            danger: Color::from_rgb8(0xE5, 0x48, 0x4D),
        },
    )
}

pub fn border(width: f32, color: Color, radius: f32) -> Border {
    Border {
        width,
        color,
        radius: radius.into(),
    }
}

// Text

pub fn label<'a>(content: impl text::IntoFragment<'a>, size: f32, color: Color) -> Text<'a> {
    text(content).size(size).color(color).font(FONT)
}

pub fn strong<'a>(content: impl text::IntoFragment<'a>, size: f32) -> Text<'a> {
    text(content).size(size).color(TEXT).font(BOLD)
}

/// One line that ends at its container's edge.
pub fn line<'a>(
    content: impl text::IntoFragment<'a>,
    size: f32,
    color: Color,
) -> Container<'a, crate::app::Message> {
    container(label(content, size, color).wrapping(text::Wrapping::None))
        .width(Length::Fill)
        .clip(true)
}

pub fn icon<'a>(icon: Icon, size: f32, color: Color) -> Text<'a> {
    text(char::from(icon))
        .font(ICONS)
        .size(size)
        .line_height(1.0)
        .color(color)
}

// Buttons

/// An icon without a frame.
pub fn icon_button<'a, M: Clone + 'a>(glyph: Icon, size: f32, color: Color) -> Button<'a, M> {
    button(container(icon(glyph, size, color)).center(Length::Fill))
        .width(size + 14.0)
        .height(size + 14.0)
        .padding(0)
        .style(|_, status| ghost(status, 8.0))
}

pub fn ghost(status: button::Status, radius: f32) -> button::Style {
    let alpha = match status {
        button::Status::Hovered => 0.07,
        button::Status::Pressed => 0.12,
        _ => 0.0,
    };
    button::Style {
        background: Some(white(alpha).into()),
        text_color: if status == button::Status::Disabled {
            FAINT
        } else {
            TEXT
        },
        border: border(0.0, Color::TRANSPARENT, radius),
        ..button::Style::default()
    }
}

/// A quiet capsule, for everything next to the main button.
pub fn framed(status: button::Status) -> button::Style {
    let alpha = match status {
        button::Status::Hovered => 0.11,
        button::Status::Pressed => 0.15,
        button::Status::Disabled => 0.03,
        button::Status::Active => 0.07,
    };
    button::Style {
        background: Some(white(alpha).into()),
        text_color: if status == button::Status::Disabled {
            FAINT
        } else {
            TEXT
        },
        border: border(1.0, white(0.09), 100.0),
        ..button::Style::default()
    }
}

pub fn primary(status: button::Status) -> button::Style {
    let color = match status {
        button::Status::Hovered => Color::WHITE,
        button::Status::Pressed => blend(ACCENT, Color::BLACK, 0.18),
        button::Status::Disabled => with_alpha(ACCENT, 0.35),
        button::Status::Active => ACCENT,
    };
    button::Style {
        background: Some(color.into()),
        text_color: ON_ACCENT,
        border: border(0.0, Color::TRANSPARENT, 100.0),
        ..button::Style::default()
    }
}

/// The round play button.
pub fn round(status: button::Status) -> button::Style {
    let shade = match status {
        button::Status::Hovered => 1.0,
        button::Status::Pressed => 0.8,
        button::Status::Disabled => 0.4,
        button::Status::Active => 0.94,
    };
    button::Style {
        background: Some(Color::from_rgb(shade, shade, shade).into()),
        text_color: WINDOW,
        border: border(0.0, Color::TRANSPARENT, 100.0),
        ..button::Style::default()
    }
}

pub fn row_button(status: button::Status, selected: bool) -> button::Style {
    let mut style = ghost(status, 8.0);
    if selected {
        style.background = Some(white(0.1).into());
    }
    style
}

// Surfaces

pub fn filled(color: Color, radius: f32) -> container::Style {
    container::Style::default()
        .background(color)
        .border(border(0.0, Color::TRANSPARENT, radius))
}

/// The sheet every page lies on: warm, nearly black, a little lighter at the top.
pub fn panel(_: &Theme) -> container::Style {
    let gradient = Linear::new(Radians(std::f32::consts::PI))
        .add_stop(0.0, Color::from_rgb8(0x20, 0x1B, 0x18))
        .add_stop(0.45, PAPER)
        .add_stop(1.0, Color::from_rgb8(0x14, 0x13, 0x12));
    container::Style {
        background: Some(Background::Gradient(gradient.into())),
        border: border(1.0, white(0.07), 12.0),
        shadow: Shadow {
            color: black(0.35),
            offset: Vector::new(0.0, 2.0),
            blur_radius: 14.0,
        },
        ..container::Style::default()
    }
}

/// A light square, standing in for a cover.
pub fn badge(radius: f32) -> container::Style {
    let gradient = Linear::new(Radians(2.6))
        .add_stop(0.0, Color::from_rgb8(0xFB, 0xF9, 0xF6))
        .add_stop(1.0, Color::from_rgb8(0xCF, 0xC9, 0xC2));
    container::Style {
        background: Some(Background::Gradient(gradient.into())),
        border: border(0.0, Color::TRANSPARENT, radius),
        ..container::Style::default()
    }
}

pub fn popup(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Color::from_rgb8(0x28, 0x25, 0x23).into()),
        border: border(1.0, white(0.1), 14.0),
        shadow: Shadow {
            color: black(0.45),
            offset: Vector::new(0.0, 8.0),
            blur_radius: 24.0,
        },
        ..container::Style::default()
    }
}

pub fn card(_: &Theme) -> container::Style {
    container::Style {
        background: Some(white(0.035).into()),
        border: border(1.0, white(0.06), 12.0),
        ..container::Style::default()
    }
}

// Inputs

pub fn field(_: &Theme, status: text_input::Status) -> text_input::Style {
    let focused = matches!(status, text_input::Status::Focused { .. });
    text_input::Style {
        background: white(0.06).into(),
        border: border(
            1.0,
            if focused {
                with_alpha(ACCENT, 0.45)
            } else {
                white(0.09)
            },
            8.0,
        ),
        icon: MUTED,
        placeholder: MUTED,
        value: TEXT,
        selection: with_alpha(ACCENT, 0.25),
    }
}

pub fn scrolled<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> scrollable::Scrollable<'a, M> {
    scrollable(content)
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new()
                .width(6)
                .scroller_width(6)
                .margin(3),
        ))
        .style(|theme, status| {
            let mut style = scrollable::default(theme, status);
            style.vertical_rail.background = None;
            style.vertical_rail.scroller.border.radius = 3.0.into();
            style.vertical_rail.scroller.background = match status {
                scrollable::Status::Active { .. } => white(0.08),
                _ => white(0.2),
            }
            .into();
            style
        })
        .width(Length::Fill)
        .height(Length::Fill)
}

pub fn sides(vertical: f32, horizontal: f32) -> Padding {
    Padding::from([vertical, horizontal])
}
