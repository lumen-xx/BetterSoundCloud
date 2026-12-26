#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod app;
mod art;
mod backend;
mod demo;
mod local;
mod lyrics;
mod media;
mod player;
mod queue;
mod store;
mod theme;
mod tour;
#[cfg(test)]
mod ui_tests;
mod updater;
mod views;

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
    .subscription(App::subscription)
    .font(lucide_icons::LUCIDE_FONT_BYTES)
    .default_font(theme::FONT)
    .antialiasing(true)
    .window(window::Settings {
        size: WINDOW_SIZE,
        min_size: Some(Size::new(900.0, 600.0)),
        platform_specific,
        ..window::Settings::default()
    })
    .run()
}
