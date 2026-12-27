//! Starts the app. Everything else is in the library, so tests can use it.
#![windows_subsystem = "windows"]

fn main() {
    frontend::app::run();
}
