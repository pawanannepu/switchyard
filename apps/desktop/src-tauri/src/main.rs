//! The switchyard desktop app binary. Everything lives in the library crate.

// Prevents an extra console window on Windows in release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[allow(
    clippy::disallowed_macros,
    reason = "the fatal error once it is logged (spec 0005)"
)]
fn main() {
    if let Err(err) = switchyard_lib::run() {
        eprintln!("switchyard: {err}");
        std::process::exit(1);
    }
}
