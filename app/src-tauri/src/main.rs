#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod engine;
mod settings;
#[cfg(windows)]
mod shell;
#[cfg(windows)]
mod update;

#[cfg(windows)]
fn main() { shell::run() }

/// The app only makes sense on Windows; elsewhere just the tests of `settings` build.
#[cfg(not(windows))]
fn main() { let _ = (settings::Settings::load(), settings::earlier_mode(), settings::log as fn(&str)); }
