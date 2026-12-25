#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod engine;
mod settings;
#[cfg(windows)]
mod shell;
#[cfg(windows)]
mod update;

#[cfg(windows)]
fn main() {
    // reqwest needs a provider before its first download; ring is what the updater plug-in uses too
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    shell::run()
}

/// The app only makes sense on Windows; elsewhere just the tests of `settings` build.
#[cfg(not(windows))]
fn main() { let _ = (settings::Settings::load(), settings::earlier_mode(), settings::log as fn(&str)); }
