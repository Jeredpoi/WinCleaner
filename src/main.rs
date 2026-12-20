#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() -> eframe::Result {
    wincleaner::gui::run(wincleaner::config::Config::load())
}
