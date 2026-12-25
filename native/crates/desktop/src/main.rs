#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
#[cfg(feature = "bench")]
mod dev;
mod features;
mod i18n;
mod platform;
mod presentation;

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    app::run()
}
