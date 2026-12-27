#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod app;
mod art;
mod backend;
mod demo;
mod fuzzy;
mod keychain;
mod local;
mod lyrics;
mod media;
mod native;
mod player;
mod queue;
mod store;
mod theme;
mod tour;
#[cfg(test)]
mod ui_tests;
mod updater;
mod views;
mod widgets;

use std::path::PathBuf;

use iced::{Size, window};

use app::{App, Launch};

pub const WINDOW_SIZE: Size = Size::new(1240.0, 780.0);

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "warn,iced_wgpu=error,wgpu_hal=off".into()),
        )
        .init();
    updater::clean_up();

    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let tour = arguments
        .iter()
        .position(|argument| argument == "--shots")
        .and_then(|at| arguments.get(at + 1))
        .map(PathBuf::from);
    let demo = tour.is_some() || arguments.iter().any(|argument| argument == "--demo");

    #[cfg(target_os = "macos")]
    let platform_specific = window::settings::PlatformSpecific {
        title_hidden: true,
        titlebar_transparent: true,
        fullsize_content_view: true,
    };
    #[cfg(not(target_os = "macos"))]
    let platform_specific = window::settings::PlatformSpecific::default();

    iced::application(
        move || {
            App::new(&Launch {
                demo,
                tour: tour.clone(),
            })
        },
        App::update,
        views::view,
    )
    .title(App::title)
    .theme(|_: &App| theme::app())
    .style(|_, _| iced::theme::Style {
        background_color: match views::GLASS {
            true => iced::Color::TRANSPARENT,
            false => theme::WINDOW,
        },
        text_color: theme::TEXT,
    })
    .subscription(App::subscription)
    .font(lucide_icons::LUCIDE_FONT_BYTES)
    .default_font(theme::FONT)
    .antialiasing(true)
    .window(window::Settings {
        size: WINDOW_SIZE,
        min_size: Some(Size::new(900.0, 600.0)),
        // macOS takes it from the app bundle.
        icon: window::icon::from_file_data(include_bytes!("../assets/icon.png"), None).ok(),
        platform_specific,
        // On macOS closing only hides the window.
        exit_on_close_request: !cfg!(target_os = "macos"),
        transparent: views::GLASS,
        blur: views::GLASS,
        ..window::Settings::default()
    })
    .run()
}
