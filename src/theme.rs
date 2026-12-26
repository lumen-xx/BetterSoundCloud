//! Colours, text and the few widgets styles the app is made of.

use iced::font::Weight;
use iced::gradient::Linear;
use iced::widget::{
    Button, Container, Text, button, container, scrollable, slider, text, text_input,
};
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

pub const WINDOW: Color = Color::from_rgb8(0x18, 0x18, 0x1A);
pub const TEXT: Color = Color::from_rgb8(0xF1, 0xF1, 0xF3);
pub const MUTED: Color = Color::from_rgb8(0x9A, 0x9A, 0xA2);
pub const FAINT: Color = Color::from_rgb8(0x6C, 0x6C, 0x75);
pub const ACCENT: Color = Color::from_rgb8(0x2F, 0x8C, 0xF5);
pub const LIKED: Color = Color::from_rgb8(0xF2, 0x5F, 0x7A);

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
            danger: LIKED,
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

/// An icon without a frame, as in the top bar.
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

/// Framed, as "Import…" in the top bar.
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
        border: border(1.0, white(0.09), 8.0),
        ..button::Style::default()
    }
}

pub fn primary(status: button::Status) -> button::Style {
    let color = match status {
        button::Status::Hovered => blend(ACCENT, Color::WHITE, 0.12),
        button::Status::Pressed => blend(ACCENT, Color::BLACK, 0.12),
        button::Status::Disabled => with_alpha(ACCENT, 0.35),
        button::Status::Active => ACCENT,
    };
    button::Style {
        background: Some(color.into()),
        text_color: Color::WHITE,
        border: border(0.0, Color::TRANSPARENT, 8.0),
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

/// The main panel: nearly black, with a hint of violet above and blue below.
pub fn panel(_: &Theme) -> container::Style {
    let gradient = Linear::new(Radians(3.75))
        .add_stop(0.0, Color::from_rgb8(0x26, 0x1B, 0x2C))
        .add_stop(0.38, Color::from_rgb8(0x15, 0x15, 0x18))
        .add_stop(0.68, Color::from_rgb8(0x13, 0x13, 0x16))
        .add_stop(1.0, Color::from_rgb8(0x14, 0x1B, 0x26));
    container::Style {
        background: Some(Background::Gradient(gradient.into())),
        border: border(1.0, white(0.06), 10.0),
        ..container::Style::default()
    }
}

pub fn popup(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Color::from_rgb8(0x26, 0x26, 0x2A).into()),
        border: border(1.0, white(0.1), 10.0),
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
                with_alpha(ACCENT, 0.8)
            } else {
                white(0.09)
            },
            8.0,
        ),
        icon: MUTED,
        placeholder: MUTED,
        value: TEXT,
        selection: with_alpha(ACCENT, 0.45),
    }
}

pub fn track_slider(status: slider::Status, color: Color) -> slider::Style {
    let active = status != slider::Status::Active;
    slider::Style {
        rail: slider::Rail {
            backgrounds: (color.into(), white(0.14).into()),
            width: 4.0,
            border: border(0.0, Color::TRANSPARENT, 2.0),
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle {
                radius: if active { 6.0 } else { 4.0 },
            },
            background: Color::WHITE.into(),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        },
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
