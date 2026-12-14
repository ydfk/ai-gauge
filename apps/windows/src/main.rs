#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod shell;
mod updater;

use std::sync::Arc;

use shell::WindowsDesktopBackend;
use updater::WindowsUpdater;

fn main() {
    if updater::run_replacement_helper() {
        return;
    }

    let window_backend = Arc::new(WindowsDesktopBackend);
    let updater_backend = Arc::new(WindowsUpdater);

    if let Err(error) =
        ai_gauge_ui_slint::run(env!("CARGO_PKG_VERSION"), window_backend, updater_backend)
    {
        eprintln!("application_error={error}");
    }
}
