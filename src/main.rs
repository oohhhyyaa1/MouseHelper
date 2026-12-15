// MouseHelper tray app: tiny, always running, no window of its own.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod tray;

#[cfg(windows)]
fn main() {
    tray::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("MouseHelper only runs on Windows.");
}
