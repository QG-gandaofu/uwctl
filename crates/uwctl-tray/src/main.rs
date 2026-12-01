//! `uwctl-tray`: a tray icon with a small popup panel for the EC that
//! `uwctl` controls: the operating mode, Fan Boost, temperatures and fans.
//! Started at logon it also applies the mode, which a boot without the OEM
//! console needs (see `docs/VALIDATION.md`, section 9).

// A window program: no console in release builds. Debug builds keep one,
// so that `cargo run` shows something.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod app;

#[cfg(not(windows))]
fn main() -> ! {
    eprintln!("uwctl-tray: the tray panel exists for Windows only so far; on Linux use `uwctl`");
    std::process::exit(1);
}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    app::run()
}
