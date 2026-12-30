#![deny(unsafe_code)]

mod android_host;
mod app;
mod core;
mod desktop_login;
mod i18n;
mod scenes;
mod store;
mod ui;
mod view;

use rune::AppSpec;

/// Shared Rune app entry point used by Android (`rune::android_main!`).
pub fn start() {
    rune::App::new(AppSpec::<app::State> {
        size: (440.0, 780.0),
        min_size: Some((360.0, 520.0)),
        fonts: scenes::FONTS,
        families: ("Geist", "JetBrains Mono"),
        scenes: scenes::scenes(),
        setup: Some(app::setup),
        poll: Some(app::poll),
        ..AppSpec::new("Tobira", (440.0, 780.0), app::State::default, view::view)
    })
    .run();
}

rune::android_main!(start);
