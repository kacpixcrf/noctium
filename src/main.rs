#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod about;
mod app;
mod controllers;
mod i18n;
mod infra;
mod state;
mod updater;

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    app::run()
}
